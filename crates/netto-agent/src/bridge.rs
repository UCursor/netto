use crate::cdp::{CdpPool, CdpSession, CdpTarget};
use crate::overlay::{AGENT_OVERLAY_BOOTSTRAP_JS, SNAPSHOT_JS};
use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::{RwLock, broadcast};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserTab {
    pub id: String,
    pub title: String,
    pub url: String,
    pub active: bool,
    #[serde(default)]
    pub agent_controlled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    pub kind: String,
    pub agent: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActStep {
    pub action: String,
    #[serde(rename = "ref")]
    pub element_ref: Option<String>,
    pub selector: Option<String>,
    pub value: Option<String>,
    pub key: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub delta_y: Option<f64>,
    pub ms: Option<u64>,
    pub submit: Option<bool>,
}

pub struct NettoBridge {
    pub cdp: CdpPool,
    ipc_base: String,
    http: reqwest::Client,
    taken_over: AtomicBool,
    active_agent: RwLock<Option<String>>,
    events_tx: broadcast::Sender<AgentEvent>,
}

impl NettoBridge {
    pub fn new(cdp_port: u16, ipc_port: u16) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(128);
        Arc::new(Self {
            cdp: CdpPool::new(cdp_port),
            ipc_base: format!("http://127.0.0.1:{ipc_port}"),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .expect("http client"),
            taken_over: AtomicBool::new(false),
            active_agent: RwLock::new(None),
            events_tx,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.events_tx.subscribe()
    }

    fn emit(&self, kind: &str, agent: &str, action: &str, tab_id: Option<String>, url: Option<String>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let _ = self.events_tx.send(AgentEvent {
            kind: kind.to_string(),
            agent: agent.to_string(),
            action: action.to_string(),
            tab_id,
            url,
            timestamp_ms: now,
        });
    }

    pub async fn trigger_takeover(&self, reason: &str) {
        self.taken_over.store(true, Ordering::SeqCst);
        *self.active_agent.write().await = None;
        self.emit("takeover", "User", reason, None, None);
        let _ = self
            .http
            .post(format!("{}/control", self.ipc_base))
            .json(&json!({ "active": false, "status": "User took over" }))
            .send()
            .await;
    }

    pub fn reset_takeover(&self) {
        self.taken_over.store(false, Ordering::SeqCst);
    }

    pub async fn status(&self) -> Value {
        let tabs = self.list_tabs().await.unwrap_or_default();
        let active_agent = self.active_agent.read().await.clone();
        json!({
            "ok": true,
            "takenOver": self.taken_over.load(Ordering::SeqCst),
            "activeAgent": active_agent,
            "tabCount": tabs.len(),
            "tabs": tabs
        })
    }

    async fn notify_browser_control(&self, active: bool, agent: &str, status: &str, tab_id: Option<&str>) {
        let _ = self
            .http
            .post(format!("{}/control", self.ipc_base))
            .json(&json!({
                "active": active,
                "agent": agent,
                "status": status,
                "tabId": tab_id
            }))
            .send()
            .await;
    }

    /// Lists browser tabs via Netto main-process IPC, falling back to CDP targets if IPC is offline.
    pub async fn list_tabs(&self) -> Result<Vec<BrowserTab>> {
        if let Ok(resp) = self.http.get(format!("{}/tabs", self.ipc_base)).send().await {
            if resp.status().is_success() {
                if let Ok(tabs) = resp.json::<Vec<BrowserTab>>().await {
                    return Ok(tabs);
                }
            }
        }
        let targets = self.cdp.list_targets().await?;
        Ok(targets
            .into_iter()
            .enumerate()
            .map(|(i, t)| BrowserTab {
                id: t.id,
                title: t.title,
                url: t.url,
                active: i == 0,
                agent_controlled: false,
            })
            .collect())
    }

    pub async fn open_tab(&self, url: &str, activate: bool, agent: &str) -> Result<Value> {
        self.reset_takeover();
        *self.active_agent.write().await = Some(agent.to_string());
        self.notify_browser_control(true, agent, &format!("Opening {url}"), None)
            .await;
        self.emit("action", agent, &format!("Open tab {url}"), None, Some(url.to_string()));

        let resp = self
            .http
            .post(format!("{}/tabs/open", self.ipc_base))
            .json(&json!({ "url": url, "activate": activate }))
            .send()
            .await
            .context("Netto browser IPC unreachable (is Netto running?)")?;

        if !resp.status().is_success() {
            return Err(anyhow!("open_tab failed: {}", resp.text().await.unwrap_or_default()));
        }
        let data: Value = resp.json().await?;
        Ok(data)
    }

    pub async fn switch_tab(&self, tab_id: &str) -> Result<Value> {
        let resp = self
            .http
            .post(format!("{}/tabs/switch", self.ipc_base))
            .json(&json!({ "tabId": tab_id }))
            .send()
            .await
            .context("Netto browser IPC unreachable")?;
        if !resp.status().is_success() {
            return Err(anyhow!("switch_tab failed: {}", resp.text().await.unwrap_or_default()));
        }
        Ok(resp.json().await?)
    }

    pub async fn close_tab(&self, tab_id: &str) -> Result<Value> {
        let resp = self
            .http
            .post(format!("{}/tabs/close", self.ipc_base))
            .json(&json!({ "tabId": tab_id }))
            .send()
            .await
            .context("Netto browser IPC unreachable")?;
        if !resp.status().is_success() {
            return Err(anyhow!("close_tab failed: {}", resp.text().await.unwrap_or_default()));
        }
        Ok(resp.json().await?)
    }

    pub async fn navigate(&self, url: &str, tab_id: Option<&str>, agent: &str) -> Result<Value> {
        self.reset_takeover();
        *self.active_agent.write().await = Some(agent.to_string());
        self.notify_browser_control(true, agent, &format!("Navigating to {url}"), tab_id)
            .await;
        self.emit("action", agent, &format!("Navigate {url}"), tab_id.map(str::to_string), Some(url.to_string()));

        if let Ok(resp) = self
            .http
            .post(format!("{}/tabs/navigate", self.ipc_base))
            .json(&json!({ "url": url, "tabId": tab_id }))
            .send()
            .await
        {
            if resp.status().is_success() {
                let data: Value = resp.json().await?;
                return Ok(data);
            }
        }

        let (target, session) = self.resolve_session(tab_id).await?;
        let res = session.send("Page.navigate", json!({ "url": url })).await?;
        Ok(json!({ "ok": true, "targetId": target.id, "url": url, "cdp": res }))
    }

    pub async fn download(&self, url: &str, filename: Option<&str>, agent: &str) -> Result<Value> {
        self.notify_browser_control(true, agent, &format!("Downloading {url}"), None)
            .await;
        self.emit("action", agent, &format!("Download {url}"), None, Some(url.to_string()));

        let resp = self
            .http
            .post(format!("{}/download", self.ipc_base))
            .json(&json!({ "url": url, "filename": filename }))
            .send()
            .await
            .context("Netto browser IPC unreachable")?;
        if !resp.status().is_success() {
            return Err(anyhow!("download failed: {}", resp.text().await.unwrap_or_default()));
        }
        Ok(resp.json().await?)
    }

    async fn resolve_session(&self, tab_id: Option<&str>) -> Result<(CdpTarget, Arc<CdpSession>)> {
        let targets = self.cdp.list_targets().await?;
        if targets.is_empty() {
            return Err(anyhow!("No web page tabs open in Netto"));
        }

        // If Netto IPC knows which tab URL is active or matches tab_id, match it cleanly to CDP target.
        let mut desired_url: Option<String> = None;
        if let Ok(tabs) = self.list_tabs().await {
            if let Some(id) = tab_id {
                if let Some(found) = tabs.iter().find(|t| t.id == id) {
                    desired_url = Some(found.url.clone());
                }
            } else if let Some(active) = tabs.iter().find(|t| t.active) {
                desired_url = Some(active.url.clone());
            }
        }

        let target = if let Some(id) = tab_id {
            targets
                .iter()
                .find(|t| t.id == id)
                .or_else(|| {
                    desired_url
                        .as_deref()
                        .and_then(|u| targets.iter().find(|t| t.url == u))
                })
                .cloned()
        } else if let Some(ref u) = desired_url {
            targets
                .iter()
                .find(|t| &t.url == u)
                .or_else(|| targets.first())
                .cloned()
        } else {
            targets.first().cloned()
        }
        .ok_or_else(|| anyhow!("Could not match CDP target for tab {:?}", tab_id))?;

        let sess = match self.cdp.session_for_target(&target).await {
            Ok(s) => s,
            Err(_) => {
                self.cdp.invalidate(&target.id).await;
                self.cdp.session_for_target(&target).await?
            }
        };

        Ok((target, sess))
    }

    async fn ensure_overlay(&self, session: &CdpSession, agent: &str, status: &str) -> Result<()> {
        session.eval_json(AGENT_OVERLAY_BOOTSTRAP_JS).await?;
        let call = format!(
            "window.__nettoAgent && window.__nettoAgent.activate({}, {})",
            serde_json::to_string(agent)?,
            serde_json::to_string(status)?
        );
        session.eval_json(&call).await?;
        Ok(())
    }

    async fn check_takeover(&self, session: &CdpSession) -> Result<()> {
        if self.taken_over.load(Ordering::SeqCst) {
            return Err(anyhow!("USER_TAKEOVER: User took control of Netto browser"));
        }
        let page_taken = session
            .eval_json("Boolean(window.__nettoAgent && window.__nettoAgent.isTakenOver())")
            .await
            .unwrap_or(Value::Bool(false));
        if page_taken.as_bool() == Some(true) {
            self.taken_over.store(true, Ordering::SeqCst);
            return Err(anyhow!("USER_TAKEOVER: User pressed Esc or clicked Take Over"));
        }
        Ok(())
    }

    pub async fn snapshot(
        &self,
        tab_id: Option<&str>,
        max_text_chars: usize,
        max_elements: usize,
        agent: &str,
    ) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        self.reset_takeover();
        *self.active_agent.write().await = Some(agent.to_string());
        let _ = self.ensure_overlay(&session, agent, "Reading page DOM").await;
        self.notify_browser_control(true, agent, "Reading page DOM", tab_id)
            .await;
        self.emit("action", agent, "Snapshot DOM", Some(target.id.clone()), Some(target.url.clone()));

        let expr = format!("({SNAPSHOT_JS})({max_text_chars}, {max_elements})");
        let snap = session.eval_json(&expr).await?;
        Ok(json!({
            "targetId": target.id,
            "snapshot": snap
        }))
    }

    pub async fn read_code(
        &self,
        tab_id: Option<&str>,
        selector: Option<&str>,
        mode: &str,
        max_chars: usize,
        agent: &str,
    ) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        let _ = self.ensure_overlay(&session, agent, "Inspecting page source").await;
        self.emit("action", agent, "Read page code", Some(target.id.clone()), Some(target.url.clone()));

        let sel_json = serde_json::to_string(&selector)?;
        let mode_json = serde_json::to_string(mode)?;
        let expr = format!(
            r##"(() => {{
  const sel = {sel_json};
  const mode = {mode_json};
  const limit = {max_chars};
  const root = sel ? document.querySelector(sel) : document.documentElement;
  if (!root) return {{ error: 'Selector not found: ' + sel }};

  if (mode === 'styles') {{
    const sheets = [];
    for (const s of Array.from(document.styleSheets)) {{
      try {{
        const rules = Array.from(s.cssRules || []).slice(0, 80).map(r => r.cssText).join('\n');
        sheets.push({{ href: s.href || 'inline', rules: rules.slice(0, 4000) }});
      }} catch (_) {{
        sheets.push({{ href: s.href || 'cross-origin', rules: '[cross-origin stylesheet]' }});
      }}
    }}
    return {{ url: location.href, stylesheets: sheets }};
  }}

  if (mode === 'meta') {{
    const metas = Array.from(document.querySelectorAll('meta')).map(m => ({{
      name: m.getAttribute('name') || m.getAttribute('property') || m.getAttribute('http-equiv') || '',
      content: (m.getAttribute('content') || '').slice(0, 300)
    }})).filter(m => m.name || m.content);
    const jsonLd = Array.from(document.querySelectorAll('script[type="application/ld+json"]'))
      .map(s => (s.textContent || '').slice(0, 3000));
    const scripts = Array.from(document.querySelectorAll('script[src]')).map(s => s.src);
    return {{ title: document.title, url: location.href, metas, jsonLd, scripts }};
  }}

  const clone = root.cloneNode(true);
  clone.querySelectorAll('#netto-agent-overlay-host, script, noscript, svg path').forEach(n => n.remove());
  const html = (clone.outerHTML || '').slice(0, limit);
  return {{
    url: location.href,
    selector: sel || 'html',
    length: (clone.outerHTML || '').length,
    truncated: (clone.outerHTML || '').length > limit,
    html
  }};
}})()"##
        );

        let result = session.eval_json(&expr).await?;
        Ok(json!({ "targetId": target.id, "code": result }))
    }

    pub async fn act(&self, tab_id: Option<&str>, steps: Vec<ActStep>, agent: &str) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        self.reset_takeover();
        *self.active_agent.write().await = Some(agent.to_string());
        self.ensure_overlay(&session, agent, "Executing browser steps")
            .await?;

        let mut results = Vec::with_capacity(steps.len());

        for (idx, step) in steps.iter().enumerate() {
            self.check_takeover(&session).await?;

            let action_label = match step.action.as_str() {
                "click" => format!(
                    "Clicking {}",
                    step.element_ref
                        .as_deref()
                        .or(step.selector.as_deref())
                        .unwrap_or("target")
                ),
                "fill" | "type" => format!(
                    "Filling {}",
                    step.element_ref
                        .as_deref()
                        .or(step.selector.as_deref())
                        .unwrap_or("input")
                ),
                "press" => format!("Pressing {}", step.key.as_deref().unwrap_or("key")),
                "scroll" => "Scrolling page".to_string(),
                "wait_for" => format!("Waiting for {}", step.selector.as_deref().unwrap_or("delay")),
                other => format!("Action: {other}"),
            };

            self.notify_browser_control(true, agent, &action_label, tab_id)
                .await;
            self.emit("action", agent, &action_label, Some(target.id.clone()), Some(target.url.clone()));

            let step_json = serde_json::to_string(&json!({
                "action": step.action,
                "ref": step.element_ref,
                "selector": step.selector,
                "value": step.value,
                "key": step.key,
                "x": step.x,
                "y": step.y,
                "deltaY": step.delta_y,
                "ms": step.ms,
                "submit": step.submit.unwrap_or(false),
                "label": action_label
            }))?;

            let expr = format!(
                r##"(async () => {{
  const s = {step_json};
  const overlay = window.__nettoAgent;
  if (overlay) overlay.setStatus(s.label);

  const findEl = () => {{
    if (s.ref) return document.querySelector(`[data-netto-ref="${{CSS.escape(s.ref)}}"]`);
    if (s.selector) return document.querySelector(s.selector);
    return null;
  }};

  const moveCursorToEl = async (el) => {{
    el.scrollIntoView({{ block: 'center', inline: 'nearest', behavior: 'instant' }});
    const r = el.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    if (overlay) overlay.moveTo(cx, cy, r);
    await new Promise(res => setTimeout(res, 95));
    return {{ cx, cy, r }};
  }};

  if (s.action === 'wait_for') {{
    const timeout = s.ms || 5000;
    if (!s.selector) {{
      await new Promise(res => setTimeout(res, Math.min(timeout, 10000)));
      return {{ ok: true, waitedMs: timeout }};
    }}
    const start = Date.now();
    while (Date.now() - start < timeout) {{
      if (document.querySelector(s.selector)) return {{ ok: true, found: s.selector }};
      await new Promise(res => setTimeout(res, 100));
    }}
    return {{ ok: false, error: 'Timed out waiting for ' + s.selector }};
  }}

  if (s.action === 'scroll') {{
    window.scrollBy({{ top: s.deltaY ?? 600, behavior: 'smooth' }});
    await new Promise(res => setTimeout(res, 160));
    return {{ ok: true, scrollY: Math.round(window.scrollY) }};
  }}

  if (s.action === 'press') {{
    const target = findEl() || document.activeElement || document.body;
    const key = s.key || 'Enter';
    target.dispatchEvent(new KeyboardEvent('keydown', {{ key, bubbles: true, cancelable: true }}));
    target.dispatchEvent(new KeyboardEvent('keyup', {{ key, bubbles: true, cancelable: true }}));
    if (key === 'Enter' && target.form) {{
      target.form.requestSubmit ? target.form.requestSubmit() : target.form.submit();
    }}
    return {{ ok: true, key }};
  }}

  if (s.action === 'click' && s.x != null && s.y != null && !s.ref && !s.selector) {{
    if (overlay) {{
      overlay.moveTo(s.x, s.y, null);
      await new Promise(res => setTimeout(res, 95));
      overlay.clickEffect(s.x, s.y);
    }}
    const el = document.elementFromPoint(s.x, s.y);
    if (!el) return {{ ok: false, error: 'No element at coordinates' }};
    el.click();
    return {{ ok: true, tag: el.tagName.toLowerCase(), x: s.x, y: s.y }};
  }}

  const el = findEl();
  if (!el) return {{ ok: false, error: 'Element not found (' + (s.ref || s.selector || 'missing') + ')' }};

  const pos = await moveCursorToEl(el);

  if (s.action === 'hover') {{
    el.dispatchEvent(new MouseEvent('mouseover', {{ bubbles: true, clientX: pos.cx, clientY: pos.cy }}));
    el.dispatchEvent(new MouseEvent('mouseenter', {{ bubbles: true, clientX: pos.cx, clientY: pos.cy }}));
    return {{ ok: true, hovered: el.tagName.toLowerCase() }};
  }}

  if (s.action === 'click') {{
    if (overlay) overlay.clickEffect(pos.cx, pos.cy);
    el.focus?.();
    el.dispatchEvent(new MouseEvent('mousedown', {{ bubbles: true, cancelable: true, clientX: pos.cx, clientY: pos.cy }}));
    el.dispatchEvent(new MouseEvent('mouseup', {{ bubbles: true, cancelable: true, clientX: pos.cx, clientY: pos.cy }}));
    el.click();
    return {{ ok: true, clicked: el.tagName.toLowerCase(), text: (el.innerText || '').trim().slice(0, 80) }};
  }}

  if (s.action === 'fill' || s.action === 'type') {{
    if (overlay) overlay.clickEffect(pos.cx, pos.cy);
    el.focus();
    const val = s.value ?? '';
    if (el.isContentEditable) {{
      el.textContent = val;
      el.dispatchEvent(new InputEvent('input', {{ bubbles: true, data: val }}));
    }} else {{
      const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
      if (setter) setter.call(el, val);
      else el.value = val;
      el.dispatchEvent(new Event('input', {{ bubbles: true }}));
      el.dispatchEvent(new Event('change', {{ bubbles: true }}));
    }}
    if (s.submit) {{
      el.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', bubbles: true, cancelable: true }}));
      if (el.form) el.form.requestSubmit ? el.form.requestSubmit() : el.form.submit();
    }}
    return {{ ok: true, filled: el.tagName.toLowerCase(), length: val.length }};
  }}

  if (s.action === 'select') {{
    el.focus();
    el.value = s.value ?? '';
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
    return {{ ok: true, selected: el.value }};
  }}

  return {{ ok: false, error: 'Unknown action: ' + s.action }};
}})()"##
            );

            let out = session.eval_json(&expr).await?;
            results.push(json!({ "step": idx, "action": step.action, "result": out }));
        }

        Ok(json!({
            "ok": true,
            "targetId": target.id,
            "stepsExecuted": results.len(),
            "results": results
        }))
    }

    pub async fn eval_js(&self, tab_id: Option<&str>, expression: &str, agent: &str) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        let _ = self.ensure_overlay(&session, agent, "Running fast page script").await;
        self.check_takeover(&session).await?;
        self.emit("action", agent, "Eval JS", Some(target.id.clone()), Some(target.url.clone()));
        let value = session.eval_json(expression).await?;
        Ok(json!({ "ok": true, "targetId": target.id, "value": value }))
    }

    pub async fn screenshot(&self, tab_id: Option<&str>, full_page: bool, agent: &str) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        self.emit("action", agent, "Capture screenshot", Some(target.id.clone()), Some(target.url.clone()));
        let res = session
            .send(
                "Page.captureScreenshot",
                json!({
                    "format": "jpeg",
                    "quality": 82,
                    "captureBeyondViewport": full_page
                }),
            )
            .await?;
        let data_b64 = res
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow!("CDP screenshot returned no image data"))?;
        Ok(json!({
            "ok": true,
            "targetId": target.id,
            "url": target.url,
            "mimeType": "image/jpeg",
            "dataBase64": data_b64
        }))
    }

    pub async fn release_control(&self, tab_id: Option<&str>) -> Result<Value> {
        *self.active_agent.write().await = None;
        self.notify_browser_control(false, "", "Idle", tab_id).await;
        self.emit("release", "Netto Agent", "Released control", tab_id.map(str::to_string), None);
        if let Ok((_, session)) = self.resolve_session(tab_id).await {
            let _ = session
                .eval_json("window.__nettoAgent && window.__nettoAgent.release()")
                .await;
        }
        Ok(json!({ "ok": true }))
    }
}
