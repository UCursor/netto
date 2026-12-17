use crate::cdp::{CdpPool, CdpSession, CdpTarget, TakeoverCallback};
use crate::overlay::{
    AGENT_OVERLAY_BOOTSTRAP_JS, PAGE_CODE_MARKDOWN_JS, PAGE_MARKDOWN_JS, SNAPSHOT_JS,
};
use crate::safety::{self, HelpCategory, HelpRequest, PAGE_SAFETY_SCAN_JS};
use anyhow::{Result, anyhow};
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
    taken_over: Arc<AtomicBool>,
    pending_help: RwLock<Option<HelpRequest>>,
    active_agent: RwLock<Option<String>>,
    events_tx: broadcast::Sender<AgentEvent>,
}

impl NettoBridge {
    pub fn new(cdp_port: u16) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(128);
        Arc::new(Self {
            cdp: CdpPool::new(cdp_port),
            taken_over: Arc::new(AtomicBool::new(false)),
            pending_help: RwLock::new(None),
            active_agent: RwLock::new(None),
            events_tx,
        })
    }

    pub fn cdp_port(&self) -> u16 {
        self.cdp.port()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.events_tx.subscribe()
    }

    fn emit(
        &self,
        kind: &str,
        agent: &str,
        action: &str,
        tab_id: Option<String>,
        url: Option<String>,
    ) {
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

    fn takeover_callback(&self) -> TakeoverCallback {
        let flag = Arc::clone(&self.taken_over);
        let tx = self.events_tx.clone();
        Arc::new(move |payload: String| {
            flag.store(true, Ordering::SeqCst);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let _ = tx.send(AgentEvent {
                kind: "takeover".to_string(),
                agent: "User".to_string(),
                action: payload,
                tab_id: None,
                url: None,
                timestamp_ms: now,
            });
        })
    }

    fn ensure_not_taken_over(&self) -> Result<()> {
        if self.taken_over.load(Ordering::SeqCst) {
            return Err(anyhow!(
                "USER_TAKEOVER: User took control of Netto browser. Call resume_control before acting again."
            ));
        }
        Ok(())
    }

    pub async fn trigger_takeover(&self, reason: &str) {
        self.taken_over.store(true, Ordering::SeqCst);
        *self.pending_help.write().await = None;
        *self.active_agent.write().await = None;
        self.emit("takeover", "User", reason, None, None);
    }

    pub async fn trigger_needs_help(&self, req: HelpRequest, session: Option<&CdpSession>) {
        self.taken_over.store(true, Ordering::SeqCst);
        *self.pending_help.write().await = Some(req.clone());
        *self.active_agent.write().await = None;
        if let Some(sess) = session {
            let _ = sess.eval_json(AGENT_OVERLAY_BOOTSTRAP_JS).await;
            if let Ok(reason_json) = serde_json::to_string(&req.reason) {
                let call = format!(
                    "window.__nettoAgent && window.__nettoAgent.needsHelp({reason_json})"
                );
                let _ = sess.eval_json(&call).await;
            }
        }
        self.emit(
            "needs_help",
            "Netto Safety",
            &req.message,
            None,
            Some(req.url),
        );
    }

    pub async fn resume_control(&self) -> Value {
        self.taken_over.store(false, Ordering::SeqCst);
        *self.pending_help.write().await = None;
        self.emit("resume", "User", "Resumed agent control", None, None);
        json!({ "ok": true, "takenOver": false })
    }

    pub async fn status(&self) -> Value {
        let tabs = self.list_tabs().await.unwrap_or_default();
        let active_agent = self.active_agent.read().await.clone();
        let pending_help = self.pending_help.read().await.clone();
        json!({
            "ok": true,
            "takenOver": self.taken_over.load(Ordering::SeqCst),
            "pendingHelp": pending_help,
            "activeAgent": active_agent,
            "tabCount": tabs.len(),
            "tabs": tabs
        })
    }

    /// Lists open Netto browser page tabs via Chromium CDP.
    pub async fn list_tabs(&self) -> Result<Vec<BrowserTab>> {
        let targets = self.cdp.list_targets().await?;
        let controlled = self.active_agent.read().await.is_some();
        Ok(targets
            .into_iter()
            .enumerate()
            .map(|(i, t)| BrowserTab {
                id: t.id,
                title: t.title,
                url: t.url,
                active: i == 0,
                agent_controlled: controlled && i == 0,
            })
            .collect())
    }

    pub async fn open_tab(&self, url: &str, activate: bool, agent: &str) -> Result<Value> {
        self.ensure_not_taken_over()?;
        if let Some(req) = safety::check_url_restriction(url) {
            self.trigger_needs_help(req.clone(), None).await;
            return Err(anyhow!("NEEDS_USER_HELP: {}", req.message));
        }
        *self.active_agent.write().await = Some(agent.to_string());
        self.emit(
            "action",
            agent,
            &format!("Open tab {url}"),
            None,
            Some(url.to_string()),
        );

        let target = self.cdp.create_tab(url).await?;
        if activate {
            let _ = self.cdp.activate_tab(&target.id).await;
        }
        Ok(json!({
            "ok": true,
            "tabId": target.id,
            "url": target.url,
            "title": target.title
        }))
    }

    pub async fn switch_tab(&self, tab_id: &str) -> Result<Value> {
        self.ensure_not_taken_over()?;
        self.cdp.activate_tab(tab_id).await?;
        self.emit("action", "Netto Agent", "Switch tab", Some(tab_id.to_string()), None);
        Ok(json!({ "ok": true, "tabId": tab_id }))
    }

    pub async fn close_tab(&self, tab_id: &str) -> Result<Value> {
        self.ensure_not_taken_over()?;
        self.cdp.close_tab(tab_id).await?;
        self.emit("action", "Netto Agent", "Close tab", Some(tab_id.to_string()), None);
        Ok(json!({ "ok": true, "tabId": tab_id }))
    }

    pub async fn navigate(&self, url: &str, tab_id: Option<&str>, agent: &str) -> Result<Value> {
        self.ensure_not_taken_over()?;
        if let Some(req) = safety::check_url_restriction(url) {
            self.trigger_needs_help(req.clone(), None).await;
            return Err(anyhow!("NEEDS_USER_HELP: {}", req.message));
        }
        *self.active_agent.write().await = Some(agent.to_string());
        self.emit(
            "action",
            agent,
            &format!("Navigate {url}"),
            tab_id.map(str::to_string),
            Some(url.to_string()),
        );

        let (target, session) = self.resolve_session(tab_id).await?;
        let res = session.send("Page.navigate", json!({ "url": url })).await?;
        Ok(json!({ "ok": true, "targetId": target.id, "url": url, "cdp": res }))
    }

    pub async fn download(&self, url: &str, filename: Option<&str>, agent: &str) -> Result<Value> {
        self.ensure_not_taken_over()?;
        if let Some(req) = safety::check_url_restriction(url) {
            self.trigger_needs_help(req.clone(), None).await;
            return Err(anyhow!("NEEDS_USER_HELP: {}", req.message));
        }
        *self.active_agent.write().await = Some(agent.to_string());
        self.emit(
            "action",
            agent,
            &format!("Download {url}"),
            None,
            Some(url.to_string()),
        );

        let (target, session) = self.resolve_session(None).await?;
        let url_json = serde_json::to_string(url)?;
        let name_json = serde_json::to_string(&filename)?;
        let expr = format!(
            r##"(() => {{
  const a = document.createElement('a');
  a.href = {url_json};
  a.download = {name_json} || '';
  a.rel = 'noopener';
  a.style.display = 'none';
  document.body.appendChild(a);
  a.click();
  a.remove();
  return {{ ok: true, url: {url_json}, filename: {name_json} }};
}})()"##
        );
        let res = session.eval_json(&expr).await?;
        Ok(json!({ "ok": true, "targetId": target.id, "download": res }))
    }

    async fn resolve_session(&self, tab_id: Option<&str>) -> Result<(CdpTarget, Arc<CdpSession>)> {
        let targets = self.cdp.list_targets().await?;
        if targets.is_empty() {
            return Err(anyhow!("No web page tabs open in Netto"));
        }

        let target = if let Some(id) = tab_id {
            targets.iter().find(|t| t.id == id).cloned()
        } else {
            targets.first().cloned()
        }
        .ok_or_else(|| anyhow!("Could not match CDP target for tab {:?}", tab_id))?;

        let cb = Some(self.takeover_callback());
        let sess = match self.cdp.session_for_target(&target, cb.clone()).await {
            Ok(s) => s,
            Err(_) => {
                self.cdp.invalidate(&target.id).await;
                self.cdp.session_for_target(&target, cb).await?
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
        self.ensure_not_taken_over()?;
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
        self.ensure_not_taken_over()?;
        let (target, session) = self.resolve_session(tab_id).await?;
        *self.active_agent.write().await = Some(agent.to_string());
        let _ = self.ensure_overlay(&session, agent, "Reading page DOM").await;
        self.emit(
            "action",
            agent,
            "Snapshot DOM",
            Some(target.id.clone()),
            Some(target.url.clone()),
        );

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
        let _ = self
            .ensure_overlay(&session, agent, "Inspecting page source")
            .await;
        self.emit(
            "action",
            agent,
            "Read page code",
            Some(target.id.clone()),
            Some(target.url.clone()),
        );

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
  const fullHtml = clone.outerHTML || '';
  return {{
    url: location.href,
    selector: sel || 'html',
    length: fullHtml.length,
    truncated: fullHtml.length > limit,
    html: fullHtml.slice(0, limit)
  }};
}})()"##
        );

        let result = session.eval_json(&expr).await?;
        Ok(json!({ "targetId": target.id, "code": result }))
    }

    async fn scan_session_safety(&self, session: &CdpSession, url: &str) -> Option<HelpRequest> {
        if let Some(req) = safety::check_url_restriction(url) {
            return Some(req);
        }
        let scan = session.eval_json(PAGE_SAFETY_SCAN_JS).await.ok()?;
        if scan.get("blocked").and_then(|v| v.as_bool()) != Some(true) {
            return None;
        }
        let cat = match scan.get("category").and_then(|v| v.as_str()) {
            Some("captcha") => HelpCategory::Captcha,
            Some("payment") => HelpCategory::Payment,
            _ => HelpCategory::SignIn,
        };
        let reason = scan
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("User action required")
            .to_string();
        Some(HelpRequest {
            category: cat,
            reason: reason.clone(),
            url: url.to_string(),
            message: format!("{reason} Click Resume when ready."),
        })
    }

    /// Read-only page extraction returning organized Markdown (and optional code report)
    /// wrapped in untrusted-data boundaries. Does not trigger agent cursor or takeover locks.
    pub async fn page_markdown(
        &self,
        tab_id: Option<&str>,
        max_chars: usize,
        include_code: bool,
        _agent: &str,
    ) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        let md_expr = format!("({PAGE_MARKDOWN_JS})({max_chars})");
        let md_val = session.eval_json(&md_expr).await?;
        let title = md_val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(&target.title)
            .to_string();
        let url = md_val
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or(&target.url)
            .to_string();
        let raw_md = md_val
            .get("markdown")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let wrapped_md = safety::wrap_untrusted_content("page_markdown", raw_md);

        let wrapped_code = if include_code {
            let code_expr = format!("({PAGE_CODE_MARKDOWN_JS})({max_chars})");
            let code_val = session.eval_json(&code_expr).await?;
            let raw_code = code_val
                .get("markdown")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Some(safety::wrap_untrusted_content("page_code_markdown", raw_code))
        } else {
            None
        };

        let safety_notice = self.scan_session_safety(&session, &url).await;

        Ok(json!({
            "ok": true,
            "targetId": target.id,
            "title": title,
            "url": url,
            "markdown": wrapped_md,
            "codeMarkdown": wrapped_code,
            "safety": safety_notice
        }))
    }

    pub async fn act(&self, tab_id: Option<&str>, steps: Vec<ActStep>, agent: &str) -> Result<Value> {
        self.ensure_not_taken_over()?;
        let (target, session) = self.resolve_session(tab_id).await?;
        if let Some(req) = self.scan_session_safety(&session, &target.url).await {
            self.trigger_needs_help(req.clone(), Some(&session)).await;
            return Err(anyhow!("NEEDS_USER_HELP: {}", req.message));
        }
        *self.active_agent.write().await = Some(agent.to_string());
        self.ensure_overlay(&session, agent, "Executing browser steps")
            .await?;

        let mut results = Vec::with_capacity(steps.len());

        for (idx, step) in steps.iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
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

            self.emit(
                "action",
                agent,
                &action_label,
                Some(target.id.clone()),
                Some(target.url.clone()),
            );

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
        self.ensure_not_taken_over()?;
        let (target, session) = self.resolve_session(tab_id).await?;
        let _ = self
            .ensure_overlay(&session, agent, "Running fast page script")
            .await;
        self.check_takeover(&session).await?;
        self.emit(
            "action",
            agent,
            "Eval JS",
            Some(target.id.clone()),
            Some(target.url.clone()),
        );
        let value = session.eval_json(expression).await?;
        Ok(json!({ "ok": true, "targetId": target.id, "value": value }))
    }

    pub async fn screenshot(
        &self,
        tab_id: Option<&str>,
        full_page: bool,
        agent: &str,
    ) -> Result<Value> {
        let (target, session) = self.resolve_session(tab_id).await?;
        self.emit(
            "action",
            agent,
            "Capture screenshot",
            Some(target.id.clone()),
            Some(target.url.clone()),
        );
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
        self.emit(
            "release",
            "Netto Agent",
            "Released control",
            tab_id.map(str::to_string),
            None,
        );
        if let Ok((_, session)) = self.resolve_session(tab_id).await {
            let _ = session
                .eval_json("window.__nettoAgent && window.__nettoAgent.release()")
                .await;
        }
        Ok(json!({ "ok": true }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn takeover_blocks_subsequent_calls_until_explicit_resume() {
        let bridge = NettoBridge::new(1);
        bridge.trigger_takeover("escape_pressed").await;

        for res in [
            bridge.open_tab("https://example.com", true, "Agent").await,
            bridge.navigate("https://example.com", None, "Agent").await,
            bridge.snapshot(None, 1000, 10, "Agent").await,
            bridge.act(None, vec![], "Agent").await,
            bridge.eval_js(None, "1+1", "Agent").await,
        ] {
            let err = res.unwrap_err().to_string();
            assert!(err.contains("USER_TAKEOVER"), "unexpected error: {err}");
        }

        let resumed = bridge.resume_control().await;
        assert_eq!(resumed["takenOver"], json!(false));
        assert!(bridge.ensure_not_taken_over().is_ok());
    }

    #[tokio::test]
    async fn google_and_signin_urls_trigger_needs_help_and_lock_bridge() {
        let bridge = NettoBridge::new(1);

        let err = bridge
            .open_tab("https://drive.google.com/drive/my-drive", true, "Agent")
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("NEEDS_USER_HELP"), "unexpected error: {err}");

        let status = bridge.status().await;
        assert_eq!(status["takenOver"], json!(true));
        assert_eq!(status["pendingHelp"]["category"], json!("google_service"));

        bridge.resume_control().await;
        let err2 = bridge
            .navigate("https://accounts.google.com/signin", None, "Agent")
            .await
            .unwrap_err()
            .to_string();
        assert!(err2.contains("NEEDS_USER_HELP"), "unexpected error: {err2}");
    }
}
