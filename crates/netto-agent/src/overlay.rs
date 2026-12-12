/// Self-contained Shadow DOM Virtual Agent Cursor + Active Control HUD injected
/// into pages controlled by Netto agents. Completely isolated from page styles.
pub const AGENT_OVERLAY_BOOTSTRAP_JS: &str = r##"(() => {
  if (window.__nettoAgent && window.__nettoAgent.__version === 1) {
    return true;
  }

  const HOST_ID = 'netto-agent-overlay-host';
  let host = document.getElementById(HOST_ID);
  if (host) host.remove();

  host = document.createElement('div');
  host.id = HOST_ID;
  host.style.cssText = 'position:fixed;inset:0;z-index:2147483647;pointer-events:none;contain:layout style;';
  (document.documentElement || document.body).appendChild(host);

  const shadow = host.attachShadow({ mode: 'open' });
  shadow.innerHTML = `
    <style>
      :host { all: initial; }
      .frame {
        position: fixed;
        inset: 0;
        pointer-events: none;
        border: 2px solid rgba(79, 99, 255, 0.85);
        box-shadow: inset 0 0 24px rgba(59, 79, 228, 0.28), inset 0 0 2px rgba(124, 141, 255, 0.9);
        opacity: 0;
        transition: opacity 180ms ease;
        box-sizing: border-box;
      }
      .frame.active { opacity: 1; }
      .hud {
        position: fixed;
        top: 12px;
        left: 50%;
        transform: translateX(-50%) translateY(-10px);
        display: inline-flex;
        align-items: center;
        gap: 10px;
        padding: 6px 10px 6px 12px;
        border-radius: 999px;
        background: rgba(8, 8, 12, 0.92);
        border: 1px solid rgba(79, 99, 255, 0.55);
        box-shadow: 0 10px 30px rgba(0, 0, 0, 0.65), 0 0 0 1px rgba(255, 255, 255, 0.04) inset;
        backdrop-filter: blur(12px);
        color: #F4F5F8;
        font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
        font-size: 12px;
        line-height: 1;
        letter-spacing: -0.01em;
        opacity: 0;
        pointer-events: none;
        transition: opacity 180ms ease, transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
      }
      .hud.active {
        opacity: 1;
        transform: translateX(-50%) translateY(0);
        pointer-events: auto;
      }
      .dot {
        width: 8px;
        height: 8px;
        border-radius: 999px;
        background: #5B70FF;
        box-shadow: 0 0 10px #4F63FF;
        animation: nettoPulse 1.4s ease-in-out infinite;
        flex-shrink: 0;
      }
      @keyframes nettoPulse {
        0%, 100% { transform: scale(1); opacity: 1; }
        50% { transform: scale(1.25); opacity: 0.65; }
      }
      .label {
        font-weight: 600;
        color: #E8ECFF;
        white-space: nowrap;
      }
      .sep {
        color: rgba(255, 255, 255, 0.25);
      }
      .status {
        color: #A7B0C5;
        max-width: 340px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .takeover {
        margin-left: 4px;
        padding: 4px 10px;
        border-radius: 999px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.07);
        color: #FFFFFF;
        font-size: 11px;
        font-weight: 600;
        cursor: pointer;
        transition: background 120ms ease, border-color 120ms ease;
      }
      .takeover:hover {
        background: rgba(239, 68, 68, 0.22);
        border-color: rgba(239, 68, 68, 0.65);
      }
      .target-box {
        position: fixed;
        border: 1.5px solid #5B70FF;
        background: rgba(79, 99, 255, 0.11);
        border-radius: 6px;
        pointer-events: none;
        opacity: 0;
        transition: all 140ms cubic-bezier(0.22, 1, 0.36, 1);
        box-sizing: border-box;
      }
      .target-box.active { opacity: 1; }
      .cursor {
        position: fixed;
        top: 0;
        left: 0;
        transform: translate3d(-120px, -120px, 0);
        opacity: 0;
        pointer-events: none;
        transition: transform 190ms cubic-bezier(0.22, 1, 0.36, 1), opacity 160ms ease;
        will-change: transform;
      }
      .cursor.active { opacity: 1; }
      .cursor-svg {
        display: block;
        width: 24px;
        height: 24px;
        filter: drop-shadow(0 3px 8px rgba(0, 0, 0, 0.65));
      }
      .cursor-badge {
        position: absolute;
        left: 16px;
        top: 16px;
        padding: 2px 7px;
        border-radius: 6px;
        background: #3B4FE4;
        border: 1px solid rgba(255, 255, 255, 0.22);
        color: #FFFFFF;
        font-family: ui-sans-serif, system-ui, -apple-system, sans-serif;
        font-size: 10px;
        font-weight: 700;
        letter-spacing: 0.01em;
        white-space: nowrap;
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.45);
      }
      .ripple {
        position: fixed;
        width: 16px;
        height: 16px;
        margin-left: -8px;
        margin-top: -8px;
        border-radius: 999px;
        border: 2px solid #7C8DFF;
        background: rgba(79, 99, 255, 0.25);
        pointer-events: none;
        animation: nettoRipple 420ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
      }
      @keyframes nettoRipple {
        0% { transform: scale(0.4); opacity: 1; }
        100% { transform: scale(2.8); opacity: 0; }
      }
    </style>
    <div class="frame" id="frame"></div>
    <div class="target-box" id="targetBox"></div>
    <div class="hud" id="hud">
      <span class="dot"></span>
      <span class="label" id="agentLabel">Netto Agent</span>
      <span class="sep">·</span>
      <span class="status" id="statusText">Controlling tab</span>
      <button class="takeover" id="takeoverBtn" type="button">Take Over</button>
    </div>
    <div class="cursor" id="cursor">
      <svg class="cursor-svg" viewBox="0 0 24 24" fill="none">
        <path d="M4.2 2.8L20.4 10.6C21.3 11 21.1 12.4 20.1 12.6L13.3 14.1L10.3 20.4C9.8 21.3 8.5 21.1 8.3 20.1L3.3 3.9C3.1 3.1 3.5 2.5 4.2 2.8Z"
              fill="#3B4FE4" stroke="#FFFFFF" stroke-width="1.6" stroke-linejoin="round"/>
      </svg>
      <span class="cursor-badge" id="cursorBadge">Netto</span>
    </div>
  `;

  const frame = shadow.getElementById('frame');
  const hud = shadow.getElementById('hud');
  const targetBox = shadow.getElementById('targetBox');
  const cursor = shadow.getElementById('cursor');
  const agentLabel = shadow.getElementById('agentLabel');
  const statusText = shadow.getElementById('statusText');
  const cursorBadge = shadow.getElementById('cursorBadge');
  const takeoverBtn = shadow.getElementById('takeoverBtn');

  let takenOver = false;
  let active = false;
  let hideBoxTimer = null;

  function triggerTakeover() {
    if (!active) return;
    takenOver = true;
    active = false;
    frame.classList.remove('active');
    hud.classList.remove('active');
    cursor.classList.remove('active');
    targetBox.classList.remove('active');
    try {
      fetch('http://127.0.0.1:47910/api/takeover', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url: location.href, reason: 'user_takeover' }),
        keepalive: true
      }).catch(() => {});
    } catch (_) {}
  }

  takeoverBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    triggerTakeover();
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && active) {
      triggerTakeover();
    }
  }, true);

  window.__nettoAgent = {
    __version: 1,
    activate(name, status) {
      takenOver = false;
      active = true;
      if (name) {
        agentLabel.textContent = name;
        cursorBadge.textContent = name.replace(/\s+Agent$/i, '') || 'Netto';
      }
      if (status) statusText.textContent = status;
      frame.classList.add('active');
      hud.classList.add('active');
      cursor.classList.add('active');
    },
    setStatus(status) {
      if (status) statusText.textContent = status;
    },
    moveTo(x, y, rect) {
      if (!active) return;
      cursor.classList.add('active');
      cursor.style.transform = `translate3d(${Math.round(x)}px, ${Math.round(y)}px, 0)`;
      if (rect && rect.width > 0 && rect.height > 0) {
        targetBox.style.left = `${Math.max(0, rect.left - 3)}px`;
        targetBox.style.top = `${Math.max(0, rect.top - 3)}px`;
        targetBox.style.width = `${rect.width + 6}px`;
        targetBox.style.height = `${rect.height + 6}px`;
        targetBox.classList.add('active');
        clearTimeout(hideBoxTimer);
        hideBoxTimer = setTimeout(() => targetBox.classList.remove('active'), 1100);
      }
    },
    clickEffect(x, y) {
      if (!active) return;
      const r = document.createElement('div');
      r.className = 'ripple';
      r.style.left = `${Math.round(x)}px`;
      r.style.top = `${Math.round(y)}px`;
      shadow.appendChild(r);
      setTimeout(() => r.remove(), 450);
    },
    release() {
      active = false;
      frame.classList.remove('active');
      hud.classList.remove('active');
      cursor.classList.remove('active');
      targetBox.classList.remove('active');
    },
    isTakenOver() {
      return takenOver;
    },
    clearTakeover() {
      takenOver = false;
    }
  };

  return true;
})()"##;

/// Code/DOM-first semantic page snapshotter.
/// Assigns stable `data-netto-ref="n1"` attributes to visible interactive elements
/// and extracts structured page text + element coordinates in <10ms without screenshots.
pub const SNAPSHOT_JS: &str = r##"((maxTextChars = 6000, maxElements = 140) => {
  const isVisible = (el) => {
    if (!el || el.nodeType !== 1) return false;
    if (el.id === 'netto-agent-overlay-host') return false;
    const style = window.getComputedStyle(el);
    if (!style || style.display === 'none' || style.visibility === 'hidden' || parseFloat(style.opacity) === 0) {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1 && r.bottom >= 0 && r.top <= window.innerHeight + 600;
  };

  const interactiveSelector = [
    'a[href]',
    'button',
    'input:not([type="hidden"])',
    'textarea',
    'select',
    '[role="button"]',
    '[role="link"]',
    '[role="tab"]',
    '[role="menuitem"]',
    '[role="checkbox"]',
    '[role="switch"]',
    '[role="textbox"]',
    '[contenteditable="true"]'
  ].join(',');

  const nodes = Array.from(document.querySelectorAll(interactiveSelector));
  const elements = [];
  let idx = 1;

  for (const el of nodes) {
    if (elements.length >= maxElements) break;
    if (!isVisible(el)) continue;

    const r = el.getBoundingClientRect();
    const ref = `n${idx++}`;
    el.setAttribute('data-netto-ref', ref);

    const tag = el.tagName.toLowerCase();
    const role = el.getAttribute('role') || '';
    const type = el.getAttribute('type') || '';
    const label = (
      el.getAttribute('aria-label') ||
      el.getAttribute('placeholder') ||
      el.getAttribute('title') ||
      (el.labels && el.labels[0] ? el.labels[0].innerText : '') ||
      el.innerText ||
      el.textContent ||
      ''
    ).replace(/\s+/g, ' ').trim().slice(0, 120);

    const item = {
      ref,
      tag,
      label,
      x: Math.round(r.left + r.width / 2),
      y: Math.round(r.top + r.height / 2),
      rect: {
        left: Math.round(r.left),
        top: Math.round(r.top),
        width: Math.round(r.width),
        height: Math.round(r.height)
      }
    };
    if (role) item.role = role;
    if (type) item.type = type;
    if (tag === 'a' && el.href) item.href = el.href.slice(0, 200);
    if (tag === 'input' || tag === 'textarea' || tag === 'select') {
      item.value = String(el.value ?? '').slice(0, 120);
      if (type === 'checkbox' || type === 'radio') item.checked = !!el.checked;
    }
    if (el.disabled) item.disabled = true;
    elements.push(item);
  }

  const headings = Array.from(document.querySelectorAll('h1, h2, h3'))
    .filter(isVisible)
    .slice(0, 24)
    .map(h => `${h.tagName.toLowerCase()}: ${(h.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 140)}`);

  const mainRoot = document.querySelector('main, article, [role="main"]') || document.body;
  const text = ((mainRoot && mainRoot.innerText) || '')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
    .slice(0, maxTextChars);

  const focused = document.activeElement && document.activeElement !== document.body
    ? {
        tag: document.activeElement.tagName.toLowerCase(),
        ref: document.activeElement.getAttribute('data-netto-ref') || null
      }
    : null;

  return {
    title: document.title,
    url: location.href,
    viewport: {
      width: window.innerWidth,
      height: window.innerHeight,
      scrollX: Math.round(window.scrollX),
      scrollY: Math.round(window.scrollY),
      scrollHeight: document.documentElement ? document.documentElement.scrollHeight : 0
    },
    focused,
    headings,
    text,
    elements
  };
})"##;
