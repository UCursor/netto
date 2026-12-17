use crate::acp::{AcpChatRequest, AcpManager, AcpStreamEvent};
use crate::bridge::{ActStep, NettoBridge};
use crate::mcp::handle_mcp_request;
use anyhow::Result;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tower_http::cors::{AllowOrigin, CorsLayer};

#[derive(Clone)]
struct AppState {
    bridge: Arc<NettoBridge>,
    acp: Arc<AcpManager>,
    auth_token: Arc<str>,
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn build_cors_layer() -> CorsLayer {
    let extra_origins: Vec<String> = std::env::var("NETTO_ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            let Ok(s) = origin.to_str() else {
                return false;
            };
            is_trusted_browser_origin(s)
                || extra_origins.iter().any(|allowed| allowed == s)
        }))
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}

fn is_trusted_browser_origin(origin: &str) -> bool {
    origin.starts_with("chrome-extension://")
        || origin.starts_with("netto://")
        || origin == "chrome://assistant"
        || origin == "chrome://setup"
        || origin == "chrome://welcome"
}

async fn require_auth(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if req.uri().path() == "/health" {
        return next.run(req).await;
    }

    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok());

    // Never allow arbitrary web pages to talk to the local browser agent.
    if let Some(o) = origin {
        if !is_trusted_browser_origin(o) {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "ok": false, "error": "Unauthorized origin" })),
            )
                .into_response();
        }
        // Trusted Netto browser UI / extension connects directly without a manual token.
        return next.run(req).await;
    }

    // No Origin header (local CLI / MCP / native client): allow directly when no token is configured.
    if state.auth_token.is_empty() {
        return next.run(req).await;
    }

    let bearer_ok = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|tok| constant_time_eq(tok.as_bytes(), state.auth_token.as_bytes()));

    let ws_query_ok = req.uri().path() == "/ws/events"
        && req.uri().query().is_some_and(|q| {
            q.split('&')
                .filter_map(|pair| pair.split_once('='))
                .any(|(k, v)| k == "token" && constant_time_eq(v.as_bytes(), state.auth_token.as_bytes()))
        });

    if bearer_ok || ws_query_ok {
        return next.run(req).await;
    }

    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "ok": false, "error": "Unauthorized: valid Bearer token required" })),
    )
        .into_response()
}

pub fn build_router_with_acp(
    bridge: Arc<NettoBridge>,
    acp: Arc<AcpManager>,
    auth_token: String,
) -> Router {
    let state = AppState {
        bridge,
        acp,
        auth_token: Arc::from(auth_token),
    };

    Router::new()
        .route("/health", get(health))
        .route("/api/status", get(api_status))
        .route("/api/acp/providers", get(api_acp_providers))
        .route("/api/acp/chat", post(api_acp_chat))
        .route("/api/acp/cancel", post(api_acp_cancel))
        .route("/api/acp/reset", post(api_acp_reset))
        .route("/api/tabs", get(api_tabs))
        .route("/api/tabs/open", post(api_open_tab))
        .route("/api/tabs/switch", post(api_switch_tab))
        .route("/api/tabs/close", post(api_close_tab))
        .route("/api/navigate", post(api_navigate))
        .route("/api/snapshot", post(api_snapshot))
        .route("/api/page-markdown", post(api_page_markdown))
        .route("/api/read-code", post(api_read_code))
        .route("/api/act", post(api_act))
        .route("/api/eval", post(api_eval))
        .route("/api/download", post(api_download))
        .route("/api/screenshot", post(api_screenshot))
        .route("/api/release", post(api_release))
        .route("/api/takeover", post(api_takeover))
        .route("/api/resume", post(api_resume))
        .route("/mcp", post(api_mcp))
        .route("/ws/events", get(ws_events))
        .layer(middleware::from_fn_with_state(state.clone(), require_auth))
        .layer(build_cors_layer())
        .with_state(state)
}

#[cfg(test)]
pub fn build_router(bridge: Arc<NettoBridge>, auth_token: String) -> Router {
    let acp = AcpManager::new(bridge.cdp_port());
    build_router_with_acp(bridge, acp, auth_token)
}

pub async fn run_http_server(
    bridge: Arc<NettoBridge>,
    port: u16,
    auth_token: String,
) -> Result<()> {
    let acp = AcpManager::new(bridge.cdp_port());
    // Warm up T3-compatible ACP providers (Antigravity, OpenCode, Codex, Claude) in the background
    let acp_warm = Arc::clone(&acp);
    tokio::spawn(async move {
        let providers = acp_warm.list_providers(true).await;
        let ready: Vec<&str> = providers
            .iter()
            .filter(|p| p.ready)
            .map(|p| p.id.as_str())
            .collect();
        tracing::info!("ACP providers ready: {:?}", ready);
    });

    let app = build_router_with_acp(bridge, acp, auth_token.clone());

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    if auth_token.is_empty() {
        tracing::info!("netto-agent listening on http://{addr} (local auto-connect + ACP enabled)");
    } else {
        tracing::info!("netto-agent listening on http://{addr} (local auto-connect + ACP + Bearer token enabled)");
    }
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[derive(Deserialize, Default)]
struct ProvidersQuery {
    #[serde(default)]
    refresh: Option<u8>,
}

async fn api_acp_providers(
    State(state): State<AppState>,
    Query(q): Query<ProvidersQuery>,
) -> Json<Value> {
    let refresh = q.refresh.unwrap_or(0) > 0;
    let providers = state.acp.list_providers(refresh).await;
    Json(json!({
        "ok": true,
        "providers": providers
    }))
}

async fn api_acp_chat(
    State(state): State<AppState>,
    Json(req): Json<AcpChatRequest>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.acp.start_chat_stream(req);
    let stream = stream::unfold(rx, |mut rx| async move {
        let ev = rx.recv().await?;
        let ev_name = match &ev {
            AcpStreamEvent::Status { .. } => "status",
            AcpStreamEvent::Thought { .. } => "thought",
            AcpStreamEvent::Delta { .. } => "delta",
            AcpStreamEvent::Tool { .. } => "tool",
            AcpStreamEvent::Usage { .. } => "usage",
            AcpStreamEvent::Done { .. } => "done",
            AcpStreamEvent::Error { .. } => "error",
        };
        let data = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".to_string());
        Some((Ok(Event::default().event(ev_name).data(data)), rx))
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(10))
            .text("ping"),
    )
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ConvReq {
    #[serde(default = "default_conv")]
    conversation_id: String,
}

fn default_conv() -> String {
    "default".to_string()
}

async fn api_acp_cancel(State(state): State<AppState>, Json(req): Json<ConvReq>) -> Json<Value> {
    state.acp.cancel_conversation(&req.conversation_id).await;
    Json(json!({ "ok": true }))
}

async fn api_acp_reset(State(state): State<AppState>, Json(req): Json<ConvReq>) -> Json<Value> {
    state.acp.reset_conversation(&req.conversation_id).await;
    Json(json!({ "ok": true }))
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "netto-agent", "version": env!("CARGO_PKG_VERSION") }))
}

async fn api_status(State(state): State<AppState>) -> Json<Value> {
    Json(state.bridge.status().await)
}

async fn api_tabs(State(state): State<AppState>) -> impl IntoResponse {
    match state.bridge.list_tabs().await {
        Ok(tabs) => (StatusCode::OK, Json(json!({ "ok": true, "tabs": tabs }))),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenTabReq {
    url: String,
    #[serde(default = "default_true")]
    activate: bool,
    #[serde(default = "default_agent")]
    agent_name: String,
}

fn default_true() -> bool {
    true
}
fn default_agent() -> String {
    "Netto Agent".to_string()
}

async fn api_open_tab(
    State(state): State<AppState>,
    Json(req): Json<OpenTabReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .open_tab(&req.url, req.activate, &req.agent_name)
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TabIdReq {
    tab_id: String,
}

async fn api_switch_tab(
    State(state): State<AppState>,
    Json(req): Json<TabIdReq>,
) -> impl IntoResponse {
    match state.bridge.switch_tab(&req.tab_id).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_close_tab(
    State(state): State<AppState>,
    Json(req): Json<TabIdReq>,
) -> impl IntoResponse {
    match state.bridge.close_tab(&req.tab_id).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NavigateReq {
    url: String,
    tab_id: Option<String>,
    #[serde(default = "default_agent")]
    agent_name: String,
}

async fn api_navigate(
    State(state): State<AppState>,
    Json(req): Json<NavigateReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .navigate(&req.url, req.tab_id.as_deref(), &req.agent_name)
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotReq {
    tab_id: Option<String>,
    #[serde(default = "default_max_text")]
    max_text_chars: usize,
    #[serde(default = "default_max_el")]
    max_elements: usize,
    #[serde(default = "default_agent")]
    agent_name: String,
}
fn default_max_text() -> usize {
    6000
}
fn default_max_el() -> usize {
    140
}

async fn api_snapshot(
    State(state): State<AppState>,
    Json(req): Json<SnapshotReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .snapshot(
            req.tab_id.as_deref(),
            req.max_text_chars,
            req.max_elements,
            &req.agent_name,
        )
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageMarkdownReq {
    tab_id: Option<String>,
    #[serde(default = "default_max_md_chars")]
    max_chars: usize,
    #[serde(default)]
    include_code: bool,
    #[serde(default = "default_agent")]
    agent_name: String,
}
fn default_max_md_chars() -> usize {
    9000
}

async fn api_page_markdown(
    State(state): State<AppState>,
    Json(req): Json<PageMarkdownReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .page_markdown(
            req.tab_id.as_deref(),
            req.max_chars,
            req.include_code,
            &req.agent_name,
        )
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadCodeReq {
    tab_id: Option<String>,
    selector: Option<String>,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default = "default_max_code")]
    max_chars: usize,
    #[serde(default = "default_agent")]
    agent_name: String,
}
fn default_mode() -> String {
    "html".to_string()
}
fn default_max_code() -> usize {
    12000
}

async fn api_read_code(
    State(state): State<AppState>,
    Json(req): Json<ReadCodeReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .read_code(
            req.tab_id.as_deref(),
            req.selector.as_deref(),
            &req.mode,
            req.max_chars,
            &req.agent_name,
        )
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActReq {
    tab_id: Option<String>,
    steps: Vec<ActStep>,
    #[serde(default = "default_agent")]
    agent_name: String,
}

async fn api_act(State(state): State<AppState>, Json(req): Json<ActReq>) -> impl IntoResponse {
    match state
        .bridge
        .act(req.tab_id.as_deref(), req.steps, &req.agent_name)
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EvalReq {
    tab_id: Option<String>,
    expression: String,
    #[serde(default = "default_agent")]
    agent_name: String,
}

async fn api_eval(State(state): State<AppState>, Json(req): Json<EvalReq>) -> impl IntoResponse {
    match state
        .bridge
        .eval_js(req.tab_id.as_deref(), &req.expression, &req.agent_name)
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DownloadReq {
    url: String,
    filename: Option<String>,
    #[serde(default = "default_agent")]
    agent_name: String,
}

async fn api_download(
    State(state): State<AppState>,
    Json(req): Json<DownloadReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .download(&req.url, req.filename.as_deref(), &req.agent_name)
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScreenshotReq {
    tab_id: Option<String>,
    #[serde(default)]
    full_page: bool,
    #[serde(default = "default_agent")]
    agent_name: String,
}

async fn api_screenshot(
    State(state): State<AppState>,
    Json(req): Json<ScreenshotReq>,
) -> impl IntoResponse {
    match state
        .bridge
        .screenshot(req.tab_id.as_deref(), req.full_page, &req.agent_name)
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ReleaseReq {
    tab_id: Option<String>,
}

async fn api_release(
    State(state): State<AppState>,
    Json(req): Json<ReleaseReq>,
) -> impl IntoResponse {
    match state.bridge.release_control(req.tab_id.as_deref()).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize, Default)]
struct TakeoverReq {
    #[serde(default)]
    reason: Option<String>,
}

async fn api_takeover(
    State(state): State<AppState>,
    Json(req): Json<TakeoverReq>,
) -> Json<Value> {
    state
        .bridge
        .trigger_takeover(req.reason.as_deref().unwrap_or("user_takeover"))
        .await;
    Json(json!({ "ok": true, "takenOver": true }))
}

async fn api_resume(State(state): State<AppState>) -> Json<Value> {
    Json(state.bridge.resume_control().await)
}

async fn api_mcp(State(state): State<AppState>, Json(req): Json<Value>) -> impl IntoResponse {
    match handle_mcp_request(&state.bridge, req).await {
        Some(resp) => (StatusCode::OK, Json(resp)),
        None => (StatusCode::ACCEPTED, Json(json!({ "ok": true }))),
    }
}

#[derive(Deserialize, Default)]
struct WsQuery {
    #[allow(dead_code)]
    token: Option<String>,
}

async fn ws_events(
    ws: WebSocketUpgrade,
    Query(_q): Query<WsQuery>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state.bridge))
}

async fn handle_ws(mut socket: WebSocket, bridge: Arc<NettoBridge>) {
    let mut rx = bridge.subscribe();
    let initial = bridge.status().await;
    let _ = socket
        .send(Message::Text(
            json!({ "type": "status", "data": initial }).to_string().into(),
        ))
        .await;

    while let Ok(evt) = rx.recv().await {
        if let Ok(payload) = serde_json::to_string(&json!({ "type": "event", "data": evt })) {
            if socket.send(Message::Text(payload.into())).await.is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    #[tokio::test]
    async fn api_requires_bearer_token_and_blocks_arbitrary_origin() {
        let app = build_router(NettoBridge::new(1), "secret-token".to_string());

        let health_resp = app
            .clone()
            .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(health_resp.status(), StatusCode::OK);

        let no_auth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .header("origin", "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_auth.status(), StatusCode::UNAUTHORIZED);
        assert!(no_auth.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none());

        let with_auth = app
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .header(header::AUTHORIZATION, "Bearer secret-token")
                    .header("origin", "chrome-extension://abcdefghijklmnop")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(with_auth.status(), StatusCode::OK);
        assert_eq!(
            with_auth
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("chrome-extension://abcdefghijklmnop")
        );
    }
}
