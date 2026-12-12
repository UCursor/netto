use anyhow::{Result, anyhow};
use axum::body::{Body, to_bytes};
use axum::extract::ws::{Message as AxumWsMsg, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as TungWsMsg;

const NETTO_LOGO_PNG: &[u8] = include_bytes!("../../../assets/netto-logo.png");
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

const NETTO_OLED_DEBRAND_HEAD: &str = r##"
<style id="netto-panel-oled">
  :root,
  html,
  html.dark,
  body {
    --background: #000000 !important;
    --foreground: #f3f4f8 !important;
    --card: #08080c !important;
    --card-foreground: #f3f4f8 !important;
    --popover: #08080c !important;
    --popover-foreground: #f3f4f8 !important;
    --sidebar: #000000 !important;
    --sidebar-foreground: #f3f4f8 !important;
    --sidebar-accent: #11121a !important;
    --sidebar-border: #1f212e !important;
    --secondary: #11121a !important;
    --muted: #11121a !important;
    --muted-foreground: #949bb3 !important;
    --accent: #171924 !important;
    --border: #1f212e !important;
    --input: #11121a !important;
    --ring: #7087ff !important;
    --primary: #3b4fe4 !important;
    --primary-foreground: #ffffff !important;
    background-color: #000000 !important;
    color-scheme: dark !important;
  }
  a[href*="t3.codes"],
  a[href*="pingdotgg/t3code"] {
    display: none !important;
  }
</style>
<script id="netto-panel-bootstrap">
(() => {
  try {
    localStorage.setItem('t3code:theme-appearance-mode', 'dark');
    localStorage.setItem('t3code:theme-follow-system', 'false');
    document.documentElement.classList.add('dark');
    document.documentElement.style.backgroundColor = '#000000';
  } catch (_) {}

  const rebrandTitle = () => {
    if (document.title && /t3\s*code/i.test(document.title)) {
      document.title = document.title.replace(/t3\s*code/gi, 'Netto');
    }
  };
  rebrandTitle();

  const scrubTextNodes = (root) => {
    if (!root) return;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode())) {
      if (node.nodeValue && /\bT3\s+Code\b/i.test(node.nodeValue)) {
        const parentTag = node.parentElement ? node.parentElement.tagName : '';
        if (parentTag !== 'CODE' && parentTag !== 'PRE' && parentTag !== 'TEXTAREA') {
          node.nodeValue = node.nodeValue.replace(/\bT3\s+Code\b/gi, 'Netto');
        }
      }
    }
  };

  window.addEventListener('DOMContentLoaded', () => {
    rebrandTitle();
    scrubTextNodes(document.body);
    const obs = new MutationObserver(() => {
      rebrandTitle();
      scrubTextNodes(document.body);
    });
    obs.observe(document.documentElement, { childList: true, subtree: true });
  });

  // Receive browser context / code snippets from Netto's Side Panel strip
  window.addEventListener('message', (event) => {
    const data = event.data;
    if (!data || data.type !== 'netto:paste-context' || typeof data.text !== 'string') return;
    const editor =
      document.querySelector('[contenteditable="true"][role="textbox"]') ||
      document.querySelector('.ProseMirror[contenteditable="true"]') ||
      document.querySelector('textarea');
    if (editor) {
      editor.focus();
      if (editor.tagName === 'TEXTAREA') {
        const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')?.set;
        const next = editor.value ? `${editor.value}\n\n${data.text}` : data.text;
        if (setter) setter.call(editor, next);
        else editor.value = next;
        editor.dispatchEvent(new Event('input', { bubbles: true }));
      } else {
        const dt = new DataTransfer();
        dt.setData('text/plain', data.text);
        const pasteEvt = new ClipboardEvent('paste', {
          clipboardData: dt,
          bubbles: true,
          cancelable: true,
        });
        if (!editor.dispatchEvent(pasteEvt)) return;
        document.execCommand('insertText', false, data.text);
      }
      event.source?.postMessage({ type: 'netto:paste-ack', ok: true }, '*');
    } else {
      event.source?.postMessage({ type: 'netto:paste-ack', ok: false }, '*');
    }
  });
})();
</script>
"##;

#[derive(Clone)]
pub struct PanelProxyState {
    t3_port: u16,
    http: reqwest::Client,
    pair_token: Arc<RwLock<Option<String>>>,
    session_cookie: Arc<RwLock<Option<String>>>,
}

impl PanelProxyState {
    pub fn new(t3_port: u16, pair_token: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("panel proxy http client");
        Self {
            t3_port,
            http,
            pair_token: Arc::new(RwLock::new(pair_token.filter(|t| !t.trim().is_empty()))),
            session_cookie: Arc::new(RwLock::new(None)),
        }
    }

    fn upstream_http_base(&self) -> String {
        format!("http://127.0.0.1:{}", self.t3_port)
    }

    fn upstream_ws_base(&self) -> String {
        format!("ws://127.0.0.1:{}", self.t3_port)
    }

    /// Exchanges a T3 one-time pairing credential for a loopback session cookie once.
    pub async fn ensure_session_cookie(&self) {
        if self.session_cookie.read().await.is_some() {
            return;
        }
        let maybe_token = self.pair_token.read().await.clone();
        let Some(token) = maybe_token else {
            return;
        };

        let url = format!("{}/api/auth/browser-session", self.upstream_http_base());
        if let Ok(resp) = self
            .http
            .post(&url)
            .json(&json!({ "credential": token }))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Some(cookie) = extract_cookie_header(resp.headers()) {
                    *self.session_cookie.write().await = Some(cookie);
                    *self.pair_token.write().await = None;
                    tracing::info!("netto-agent paired cleanly with local panel backend");
                }
            }
        }
    }

    async fn capture_cookies(&self, headers: &HeaderMap) {
        if let Some(cookie) = extract_cookie_header(headers) {
            *self.session_cookie.write().await = Some(cookie);
        }
    }
}

pub fn extract_cookie_header(headers: &HeaderMap) -> Option<String> {
    let pairs: Vec<String> = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|raw| raw.split(';').next())
        .map(|kv| kv.trim().to_string())
        .filter(|kv| kv.contains('='))
        .collect();
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

pub fn is_allowed_panel_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    origin.starts_with("chrome-extension://")
        || origin.starts_with("netto://")
        || origin.starts_with("http://127.0.0.1:")
        || origin.starts_with("http://localhost:")
}

pub fn rewrite_panel_html(raw: &str) -> String {
    let mut html = raw
        .replace("<title>T3 Code</title>", "<title>Netto</title>")
        .replace("alt=\"T3 Code\"", "alt=\"Netto\"")
        .replace("aria-label=\"T3 Code splash screen\"", "aria-label=\"Netto splash screen\"");

    if let Some(pos) = html.find("</head>") {
        html.insert_str(pos, NETTO_OLED_DEBRAND_HEAD);
    } else {
        html.push_str(NETTO_OLED_DEBRAND_HEAD);
    }
    html
}

fn is_hop_by_hop(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            | "content-length"
            | "accept-encoding"
    )
}

fn rewrite_response_csp(value: &str) -> String {
    if value.to_ascii_lowercase().contains("frame-ancestors") {
        let mut parts: Vec<String> = value
            .split(';')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .map(|p| {
                if p.to_ascii_lowercase().starts_with("frame-ancestors") {
                    "frame-ancestors chrome-extension://* http://127.0.0.1:*".to_string()
                } else {
                    p.to_string()
                }
            })
            .collect();
        if !parts.iter().any(|p| p.starts_with("frame-ancestors")) {
            parts.push("frame-ancestors chrome-extension://* http://127.0.0.1:*".to_string());
        }
        parts.join("; ")
    } else {
        format!("{value}; frame-ancestors chrome-extension://* http://127.0.0.1:*")
    }
}

pub fn build_panel_router(state: PanelProxyState) -> Router {
    Router::new()
        .fallback(any(proxy_handler))
        .with_state(state)
}

pub async fn run_panel_proxy(
    panel_port: u16,
    t3_port: u16,
    pair_token: Option<String>,
) -> Result<()> {
    let state = PanelProxyState::new(t3_port, pair_token);
    state.ensure_session_cookie().await;

    let app = build_panel_router(state);
    let addr = SocketAddr::from(([127, 0, 0, 1], panel_port));
    tracing::info!(
        "netto-agent OLED panel proxy listening on http://{addr} -> http://127.0.0.1:{t3_port}"
    );
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn proxy_handler(State(state): State<PanelProxyState>, req: Request) -> Response {
    if !is_allowed_panel_origin(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            "Forbidden: untrusted origin for Netto panel proxy",
        )
            .into_response();
    }

    let path = req.uri().path();
    if path == "/favicon.ico" || path == "/apple-touch-icon.png" || path == "/netto-logo.png" {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "image/png")],
            NETTO_LOGO_PNG,
        )
            .into_response();
    }

    state.ensure_session_cookie().await;

    let is_ws = req
        .headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));

    if is_ws {
        let (mut parts, _body) = req.into_parts();
        if let Ok(ws_upgrade) = WebSocketUpgrade::from_request_parts(&mut parts, &state).await {
            let uri = parts.uri.clone();
            let incoming_cookie = parts
                .headers
                .get(header::COOKIE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let protocols = parts
                .headers
                .get(header::SEC_WEBSOCKET_PROTOCOL)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);

            let mut upgrade = ws_upgrade;
            if let Some(ref proto) = protocols {
                let list: Vec<String> = proto.split(',').map(|s| s.trim().to_string()).collect();
                upgrade = upgrade.protocols(list);
            }
            return upgrade.on_upgrade(move |client_ws| {
                proxy_ws(client_ws, state, uri, incoming_cookie, protocols)
            });
        }
        return (StatusCode::BAD_REQUEST, "Invalid WebSocket upgrade").into_response();
    }

    proxy_http(state, req).await
}

async fn proxy_ws(
    mut client_ws: WebSocket,
    state: PanelProxyState,
    uri: Uri,
    incoming_cookie: Option<String>,
    protocols: Option<String>,
) {
    let path_and_query = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/");
    let upstream_url = format!("{}{}", state.upstream_ws_base(), path_and_query);
    let Ok(mut req) = upstream_url.into_client_request() else {
        return;
    };

    let stored_cookie = state.session_cookie.read().await.clone();
    let cookie = stored_cookie.or(incoming_cookie);
    if let Some(c) = cookie {
        if let Ok(val) = HeaderValue::from_str(&c) {
            req.headers_mut().insert(header::COOKIE, val);
        }
    }
    if let Ok(orig) = HeaderValue::from_str(&state.upstream_http_base()) {
        req.headers_mut().insert(header::ORIGIN, orig);
    }
    if let Some(p) = protocols {
        if let Ok(val) = HeaderValue::from_str(&p) {
            req.headers_mut().insert(header::SEC_WEBSOCKET_PROTOCOL, val);
        }
    }

    let Ok((upstream_ws, _)) = tokio_tungstenite::connect_async(req).await else {
        return;
    };
    let (mut up_tx, mut up_rx) = upstream_ws.split();

    loop {
        tokio::select! {
            client_msg = client_ws.recv() => {
                match client_msg {
                    Some(Ok(AxumWsMsg::Text(t))) => {
                        if up_tx.send(TungWsMsg::Text(t.to_string().into())).await.is_err() { break; }
                    }
                    Some(Ok(AxumWsMsg::Binary(b))) => {
                        if up_tx.send(TungWsMsg::Binary(b.to_vec().into())).await.is_err() { break; }
                    }
                    Some(Ok(AxumWsMsg::Ping(p))) => {
                        if up_tx.send(TungWsMsg::Ping(p.to_vec().into())).await.is_err() { break; }
                    }
                    Some(Ok(AxumWsMsg::Pong(p))) => {
                        if up_tx.send(TungWsMsg::Pong(p.to_vec().into())).await.is_err() { break; }
                    }
                    Some(Ok(AxumWsMsg::Close(_))) | None => break,
                    Some(Err(_)) => break,
                }
            }
            up_msg = up_rx.next() => {
                match up_msg {
                    Some(Ok(TungWsMsg::Text(t))) => {
                        if client_ws.send(AxumWsMsg::Text(t.to_string().into())).await.is_err() { break; }
                    }
                    Some(Ok(TungWsMsg::Binary(b))) => {
                        if client_ws.send(AxumWsMsg::Binary(b.to_vec().into())).await.is_err() { break; }
                    }
                    Some(Ok(TungWsMsg::Ping(p))) => {
                        if client_ws.send(AxumWsMsg::Ping(p.to_vec().into())).await.is_err() { break; }
                    }
                    Some(Ok(TungWsMsg::Pong(p))) => {
                        if client_ws.send(AxumWsMsg::Pong(p.to_vec().into())).await.is_err() { break; }
                    }
                    Some(Ok(TungWsMsg::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn proxy_http(state: PanelProxyState, req: Request) -> Response {
    let method = req.method().clone();
    let uri = req.uri().clone();
    let req_headers = req.headers().clone();
    let body_bytes = match to_bytes(req.into_body(), MAX_BODY_BYTES).await {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("Invalid request body: {e}")).into_response(),
    };

    let path_and_query = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/");
    let upstream_url = format!("{}{}", state.upstream_http_base(), path_and_query);

    let reqwest_method = match reqwest::Method::from_bytes(method.as_str().as_bytes()) {
        Ok(m) => m,
        Err(_) => return (StatusCode::METHOD_NOT_ALLOWED, "Unsupported method").into_response(),
    };

    let mut builder = state.http.request(reqwest_method, &upstream_url);
    for (name, val) in &req_headers {
        if is_hop_by_hop(name) || name == header::ORIGIN || name == header::COOKIE {
            continue;
        }
        builder = builder.header(name, val);
    }

    if req_headers.contains_key(header::ORIGIN) {
        builder = builder.header(header::ORIGIN, state.upstream_http_base());
    }

    let stored_cookie = state.session_cookie.read().await.clone();
    let client_cookie = req_headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(cookie) = stored_cookie.or(client_cookie) {
        builder = builder.header(header::COOKIE, cookie);
    }

    if method != Method::GET && method != Method::HEAD && !body_bytes.is_empty() {
        builder = builder.body(body_bytes);
    }

    let upstream_resp = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("Netto panel backend offline on 127.0.0.1:{} ({e})", state.t3_port),
            )
                .into_response();
        }
    };

    state.capture_cookies(upstream_resp.headers()).await;

    let status = StatusCode::from_u16(upstream_resp.status().as_u16())
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let content_type = upstream_resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let is_html = content_type.to_ascii_lowercase().contains("text/html");

    let mut out_headers = HeaderMap::new();
    let mut saw_csp = false;
    for (name, val) in upstream_resp.headers() {
        if is_hop_by_hop(name) || name == header::CONTENT_ENCODING || name.as_str() == "x-frame-options" {
            continue;
        }
        if name == header::CONTENT_SECURITY_POLICY {
            saw_csp = true;
            if let Ok(s) = val.to_str() {
                if let Ok(rewritten) = HeaderValue::from_str(&rewrite_response_csp(s)) {
                    out_headers.insert(header::CONTENT_SECURITY_POLICY, rewritten);
                }
            }
            continue;
        }
        out_headers.append(name.clone(), val.clone());
    }

    if is_html && !saw_csp {
        out_headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("frame-ancestors chrome-extension://* http://127.0.0.1:*"),
        );
    }

    let raw_bytes = match upstream_resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, anyhow!("Upstream read failed: {e}").to_string())
                .into_response();
        }
    };

    let final_body = if is_html {
        let html = String::from_utf8_lossy(&raw_bytes);
        Body::from(rewrite_panel_html(&html))
    } else {
        Body::from(raw_bytes)
    };

    let mut response = Response::new(final_body);
    *response.status_mut() = status;
    *response.headers_mut() = out_headers;
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[test]
    fn rewrites_html_with_oled_theme_and_netto_branding() {
        let input = "<html><head><title>T3 Code</title></head><body><img alt=\"T3 Code\" /></body></html>";
        let out = rewrite_panel_html(input);
        assert!(out.contains("<title>Netto</title>"));
        assert!(out.contains("alt=\"Netto\""));
        assert!(out.contains("id=\"netto-panel-oled\""));
        assert!(out.contains("netto:paste-context"));
    }

    #[test]
    fn rewrites_frame_ancestors_for_side_panel() {
        let csp = rewrite_response_csp("frame-ancestors 'none'");
        assert!(csp.contains("chrome-extension://*"));
        assert!(!csp.contains("'none'"));
    }

    #[test]
    fn extracts_session_cookie_pair() {
        let mut h = HeaderMap::new();
        h.append(
            header::SET_COOKIE,
            HeaderValue::from_static("t3_session=abc123; HttpOnly; Path=/; SameSite=Lax"),
        );
        assert_eq!(extract_cookie_header(&h).as_deref(), Some("t3_session=abc123"));
    }

    #[tokio::test]
    async fn blocks_untrusted_web_origins_and_serves_netto_logo() {
        let app = build_panel_router(PanelProxyState::new(1, None));

        let blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::ORIGIN, "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked.status(), StatusCode::FORBIDDEN);

        let logo = app
            .oneshot(
                Request::builder()
                    .uri("/favicon.ico")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(logo.status(), StatusCode::OK);
        assert_eq!(
            logo.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
    }
}
