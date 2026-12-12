use anyhow::{Context, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Mutex, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpTarget {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(rename = "type", default)]
    pub target_type: String,
    #[serde(default)]
    pub web_socket_debugger_url: Option<String>,
}

/// Persistent multiplexed CDP WebSocket session to a single Chromium target.
pub struct CdpSession {
    tx: tokio::sync::mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    next_id: AtomicU64,
}

impl CdpSession {
    pub async fn connect(ws_url: &str) -> Result<Self> {
        let (ws_stream, _) = connect_async(ws_url)
            .await
            .with_context(|| format!("Failed to connect CDP WebSocket: {ws_url}"))?;

        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(Message::Text(msg.into())).await.is_err() {
                    break;
                }
            }
        });

        let pending_reader = Arc::clone(&pending);
        tokio::spawn(async move {
            while let Some(frame) = read.next().await {
                match frame {
                    Ok(Message::Text(txt)) => {
                        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                            if let Some(id) = val.get("id").and_then(|v| v.as_u64()) {
                                let waiter = pending_reader.lock().await.remove(&id);
                                if let Some(tx_resp) = waiter {
                                    if let Some(err) = val.get("error") {
                                        let _ = tx_resp.send(Err(anyhow!("CDP error: {err}")));
                                    } else {
                                        let _ = tx_resp.send(Ok(
                                            val.get("result").cloned().unwrap_or(Value::Null),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    Ok(Message::Close(_)) | Err(_) => break,
                    _ => {}
                }
            }
            let mut map = pending_reader.lock().await;
            for (_, waiter) in map.drain() {
                let _ = waiter.send(Err(anyhow!("CDP connection closed")));
            }
        });

        Ok(Self {
            tx,
            pending,
            next_id: AtomicU64::new(1),
        })
    }

    pub async fn send(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (resp_tx, resp_rx) = oneshot::channel();
        self.pending.lock().await.insert(id, resp_tx);

        let payload = json!({
            "id": id,
            "method": method,
            "params": params
        });

        self.tx
            .send(payload.to_string())
            .map_err(|_| anyhow!("CDP send channel closed"))?;

        tokio::time::timeout(std::time::Duration::from_secs(20), resp_rx)
            .await
            .map_err(|_| anyhow!("CDP call timed out: {method}"))??
    }

    pub async fn eval_json(&self, expression: &str) -> Result<Value> {
        let res = self
            .send(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": true,
                    "userGesture": true
                }),
            )
            .await?;

        if let Some(exc) = res.get("exceptionDetails") {
            return Err(anyhow!("JS exception: {exc}"));
        }

        Ok(res
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }
}

/// Manages discovery and cached persistent CDP connections to Netto's Chromium targets.
pub struct CdpPool {
    cdp_port: u16,
    http: reqwest::Client,
    sessions: Mutex<HashMap<String, Arc<CdpSession>>>,
}

impl CdpPool {
    pub fn new(cdp_port: u16) -> Self {
        Self {
            cdp_port,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .expect("reqwest client"),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub async fn list_targets(&self) -> Result<Vec<CdpTarget>> {
        let url = format!("http://127.0.0.1:{}/json/list", self.cdp_port);
        let targets: Vec<CdpTarget> = self
            .http
            .get(&url)
            .send()
            .await
            .with_context(|| format!("Cannot reach Netto CDP on port {}", self.cdp_port))?
            .json()
            .await?;

        Ok(targets
            .into_iter()
            .filter(|t| {
                t.target_type == "page"
                    && !t.url.starts_with("devtools://")
                    && !t.url.starts_with("chrome-extension://")
            })
            .collect())
    }

    pub async fn session_for_target(&self, target: &CdpTarget) -> Result<Arc<CdpSession>> {
        let ws_url = target
            .web_socket_debugger_url
            .as_deref()
            .ok_or_else(|| anyhow!("Target {} has no webSocketDebuggerUrl", target.id))?;

        {
            let guard = self.sessions.lock().await;
            if let Some(existing) = guard.get(&target.id) {
                return Ok(Arc::clone(existing));
            }
        }

        let sess = Arc::new(CdpSession::connect(ws_url).await?);
        let _ = sess.send("Runtime.enable", json!({})).await;
        let _ = sess.send("Page.enable", json!({})).await;

        self.sessions
            .lock()
            .await
            .insert(target.id.clone(), Arc::clone(&sess));
        Ok(sess)
    }

    pub async fn invalidate(&self, target_id: &str) {
        self.sessions.lock().await.remove(target_id);
    }
}
