use anyhow::{Context, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Mutex, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub const TAKEOVER_BINDING_NAME: &str = "__nettoTakeover";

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

pub type TakeoverCallback = Arc<dyn Fn(String) + Send + Sync>;

/// Persistent multiplexed CDP WebSocket session to a single Chromium target.
pub struct CdpSession {
    tx: tokio::sync::mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    next_id: AtomicU64,
}

impl CdpSession {
    pub async fn connect(ws_url: &str, on_takeover: Option<TakeoverCallback>) -> Result<Self> {
        let (ws_stream, _) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            connect_async(ws_url),
        )
        .await
        .map_err(|_| anyhow!("Timed out connecting CDP WebSocket: {ws_url}"))?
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
                            } else if val.get("method").and_then(|v| v.as_str())
                                == Some("Runtime.bindingCalled")
                                && val.pointer("/params/name").and_then(|v| v.as_str())
                                    == Some(TAKEOVER_BINDING_NAME)
                            {
                                if let Some(cb) = &on_takeover {
                                    let payload = val
                                        .pointer("/params/payload")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("user_takeover")
                                        .to_string();
                                    cb(payload);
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

    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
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

        if self.tx.send(payload.to_string()).is_err() {
            self.pending.lock().await.remove(&id);
            return Err(anyhow!("CDP send channel closed"));
        }

        match tokio::time::timeout(std::time::Duration::from_secs(20), resp_rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(anyhow!("CDP connection closed before reply: {method}")),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(anyhow!("CDP call timed out: {method}"))
            }
        }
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

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            other => {
                use std::fmt::Write;
                let _ = write!(out, "%{other:02X}");
            }
        }
    }
    out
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
                .no_proxy()
                .connect_timeout(std::time::Duration::from_millis(600))
                .timeout(std::time::Duration::from_secs(2))
                .build()
                .expect("reqwest client"),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn port(&self) -> u16 {
        self.cdp_port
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

        let pages: Vec<CdpTarget> = targets
            .into_iter()
            .filter(|t| {
                t.target_type == "page"
                    && !t.url.starts_with("devtools://")
                    && !t.url.starts_with("chrome-extension://")
            })
            .collect();

        let live_ids: HashSet<&str> = pages.iter().map(|t| t.id.as_str()).collect();
        self.sessions
            .lock()
            .await
            .retain(|id, sess| live_ids.contains(id.as_str()) && !sess.is_closed());

        Ok(pages)
    }

    pub async fn create_tab(&self, url: &str) -> Result<CdpTarget> {
        let endpoint = format!(
            "http://127.0.0.1:{}/json/new?{}",
            self.cdp_port,
            percent_encode_query(url)
        );
        let resp = self
            .http
            .put(&endpoint)
            .send()
            .await
            .with_context(|| format!("Cannot reach Netto CDP on port {}", self.cdp_port))?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "CDP /json/new failed ({}): {}",
                resp.status(),
                resp.text().await.unwrap_or_default()
            ));
        }
        Ok(resp.json().await?)
    }

    pub async fn activate_tab(&self, tab_id: &str) -> Result<()> {
        let endpoint = format!(
            "http://127.0.0.1:{}/json/activate/{}",
            self.cdp_port,
            percent_encode_query(tab_id)
        );
        let resp = self
            .http
            .get(&endpoint)
            .send()
            .await
            .with_context(|| format!("Cannot reach Netto CDP on port {}", self.cdp_port))?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "CDP /json/activate failed ({}): {}",
                resp.status(),
                resp.text().await.unwrap_or_default()
            ));
        }
        Ok(())
    }

    pub async fn close_tab(&self, tab_id: &str) -> Result<()> {
        let endpoint = format!(
            "http://127.0.0.1:{}/json/close/{}",
            self.cdp_port,
            percent_encode_query(tab_id)
        );
        let resp = self
            .http
            .get(&endpoint)
            .send()
            .await
            .with_context(|| format!("Cannot reach Netto CDP on port {}", self.cdp_port))?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "CDP /json/close failed ({}): {}",
                resp.status(),
                resp.text().await.unwrap_or_default()
            ));
        }
        self.invalidate(tab_id).await;
        Ok(())
    }

    pub async fn session_for_target(
        &self,
        target: &CdpTarget,
        on_takeover: Option<TakeoverCallback>,
    ) -> Result<Arc<CdpSession>> {
        let ws_url = target
            .web_socket_debugger_url
            .as_deref()
            .ok_or_else(|| anyhow!("Target {} has no webSocketDebuggerUrl", target.id))?;

        {
            let mut guard = self.sessions.lock().await;
            if let Some(existing) = guard.get(&target.id) {
                if !existing.is_closed() {
                    return Ok(Arc::clone(existing));
                }
                guard.remove(&target.id);
            }
        }

        let sess = Arc::new(CdpSession::connect(ws_url, on_takeover).await?);
        let _ = sess.send("Runtime.enable", json!({})).await;
        let _ = sess
            .send("Runtime.addBinding", json!({ "name": TAKEOVER_BINDING_NAME }))
            .await;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn closed_session_is_detected_and_send_cleans_pending() {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        drop(rx);
        let sess = CdpSession {
            tx,
            pending: Arc::new(Mutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
        };
        assert!(sess.is_closed());
        let err = sess.send("Runtime.enable", json!({})).await.unwrap_err();
        assert!(err.to_string().contains("closed"));
        assert!(sess.pending.lock().await.is_empty());
    }
}
