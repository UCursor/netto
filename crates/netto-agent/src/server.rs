use crate::bridge::{ActStep, NettoBridge};
use crate::mcp::handle_mcp_request;
use anyhow::Result;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};

pub async fn run_http_server(bridge: Arc<NettoBridge>, port: u16) -> Result<()> {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/status", get(api_status))
        .route("/api/tabs", get(api_tabs))
        .route("/api/tabs/open", post(api_open_tab))
        .route("/api/tabs/switch", post(api_switch_tab))
        .route("/api/tabs/close", post(api_close_tab))
        .route("/api/navigate", post(api_navigate))
        .route("/api/snapshot", post(api_snapshot))
        .route("/api/read-code", post(api_read_code))
        .route("/api/act", post(api_act))
        .route("/api/eval", post(api_eval))
        .route("/api/download", post(api_download))
        .route("/api/screenshot", post(api_screenshot))
        .route("/api/release", post(api_release))
        .route("/api/takeover", post(api_takeover))
        .route("/mcp", post(api_mcp))
        .route("/ws/events", get(ws_events))
        .layer(cors)
        .with_state(bridge);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("netto-bridge listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "netto-bridge", "version": env!("CARGO_PKG_VERSION") }))
}

async fn api_status(State(bridge): State<Arc<NettoBridge>>) -> Json<Value> {
    Json(bridge.status().await)
}

async fn api_tabs(State(bridge): State<Arc<NettoBridge>>) -> impl IntoResponse {
    match bridge.list_tabs().await {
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<OpenTabReq>,
) -> impl IntoResponse {
    match bridge.open_tab(&req.url, req.activate, &req.agent_name).await {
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<TabIdReq>,
) -> impl IntoResponse {
    match bridge.switch_tab(&req.tab_id).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_close_tab(
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<TabIdReq>,
) -> impl IntoResponse {
    match bridge.close_tab(&req.tab_id).await {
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<NavigateReq>,
) -> impl IntoResponse {
    match bridge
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<SnapshotReq>,
) -> impl IntoResponse {
    match bridge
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<ReadCodeReq>,
) -> impl IntoResponse {
    match bridge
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

async fn api_act(
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<ActReq>,
) -> impl IntoResponse {
    match bridge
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

async fn api_eval(
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<EvalReq>,
) -> impl IntoResponse {
    match bridge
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<DownloadReq>,
) -> impl IntoResponse {
    match bridge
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<ScreenshotReq>,
) -> impl IntoResponse {
    match bridge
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<ReleaseReq>,
) -> impl IntoResponse {
    match bridge.release_control(req.tab_id.as_deref()).await {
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
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<TakeoverReq>,
) -> Json<Value> {
    bridge
        .trigger_takeover(req.reason.as_deref().unwrap_or("user_takeover"))
        .await;
    Json(json!({ "ok": true, "takenOver": true }))
}

async fn api_mcp(
    State(bridge): State<Arc<NettoBridge>>,
    Json(req): Json<Value>,
) -> impl IntoResponse {
    match handle_mcp_request(&bridge, req).await {
        Some(resp) => (StatusCode::OK, Json(resp)),
        None => (StatusCode::ACCEPTED, Json(json!({ "ok": true }))),
    }
}

async fn ws_events(
    ws: WebSocketUpgrade,
    State(bridge): State<Arc<NettoBridge>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, bridge))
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
