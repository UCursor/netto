/// Self-contained Shadow DOM Virtual Agent Cursor + Active Control HUD injected
/// into pages controlled by Netto agents. Completely isolated from page styles.
pub const AGENT_OVERLAY_BOOTSTRAP_JS: &str = r##"(() => {
  if (window.__nettoAgent && window.__nettoAgent.__version === 2) {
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
        border: 2px solid rgba(255, 255, 255, 0.88);
        border-radius: 12px;
        box-shadow: inset 0 0 22px rgba(255, 255, 255, 0.08), inset 0 0 1px rgba(255, 255, 255, 0.95);
        opacity: 0;
        transition: opacity 180ms ease, border-color 180ms ease, box-shadow 180ms ease;
        box-sizing: border-box;
      }
      .frame.active { opacity: 1; }
      .frame.needs-help {
        border-color: rgba(245, 158, 11, 0.95);
        box-shadow: inset 0 0 28px rgba(245, 158, 11, 0.28), inset 0 0 3px rgba(251, 191, 36, 0.95);
      }
      .hud {
        position: fixed;
        top: 12px;
        left: 50%;
        transform: translateX(-50%) translateY(-10px);
        display: inline-flex;
        align-items: center;
        gap: 10px;
        padding: 6px 10px 6px 12px;
        border-radius: 12px;
        background: rgba(0, 0, 0, 0.94);
        border: 1px solid rgba(255, 255, 255, 0.78);
        box-shadow: 0 12px 32px rgba(0, 0, 0, 0.75);
        backdrop-filter: blur(12px);
        color: #F4F4F5;
        font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
        font-size: 12px;
        line-height: 1;
        letter-spacing: -0.01em;
        opacity: 0;
        pointer-events: none;
        transition: opacity 180ms ease, transform 180ms cubic-bezier(0.22, 1, 0.36, 1), border-color 180ms ease;
      }
      .hud.active {
        opacity: 1;
        transform: translateX(-50%) translateY(0);
        pointer-events: auto;
      }
      .hud.needs-help {
        border-color: rgba(245, 158, 11, 0.78);
      }
      .dot {
        width: 7px;
        height: 7px;
        border-radius: 999px;
        background: transparent;
        border: 1.5px solid #FFFFFF;
        box-sizing: border-box;
        animation: nettoPulse 1.4s ease-in-out infinite;
        flex-shrink: 0;
      }
      .hud.needs-help .dot {
        background: #F59E0B;
        border-color: #F59E0B;
        box-shadow: 0 0 10px #F59E0B;
      }
      @keyframes nettoPulse {
        0%, 100% { transform: scale(1); opacity: 1; }
        50% { transform: scale(1.25); opacity: 0.55; }
      }
      .label {
        font-weight: 600;
        color: #FFFFFF;
        white-space: nowrap;
      }
      .hud.needs-help .label {
        color: #FDE68A;
      }
      .sep {
        color: rgba(255, 255, 255, 0.25);
      }
      .status {
        color: #A1A1AA;
        max-width: 340px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .takeover {
        margin-left: 4px;
        padding: 4px 10px;
        border-radius: 12px;
        border: 1px solid rgba(255, 255, 255, 0.35);
        background: transparent;
        color: #FFFFFF;
        font-size: 11px;
        font-weight: 600;
        cursor: pointer;
        transition: background 120ms ease, border-color 120ms ease;
      }
      .takeover:hover {
        background: rgba(255, 255, 255, 0.14);
        border-color: #FFFFFF;
      }
      .target-box {
        position: fixed;
        border: 1.5px solid rgba(255, 255, 255, 0.9);
        background: rgba(255, 255, 255, 0.06);
        border-radius: 12px;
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
        border-radius: 8px;
        background: #000000;
        border: 1px solid rgba(255, 255, 255, 0.85);
        color: #FFFFFF;
        font-family: ui-sans-serif, system-ui, -apple-system, sans-serif;
        font-size: 10px;
        font-weight: 600;
        letter-spacing: 0.01em;
        white-space: nowrap;
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.6);
      }
      .ripple {
        position: fixed;
        width: 16px;
        height: 16px;
        margin-left: -8px;
        margin-top: -8px;
        border-radius: 999px;
        border: 1.5px solid #FFFFFF;
        background: rgba(255, 255, 255, 0.12);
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
      <button class="takeover" id="takeoverBtn" type="button">Step In (Esc)</button>
    </div>
    <div class="cursor" id="cursor">
      <svg class="cursor-svg" viewBox="0 0 24 24" fill="none">
        <path d="M4.2 2.8L20.4 10.6C21.3 11 21.1 12.4 20.1 12.6L13.3 14.1L10.3 20.4C9.8 21.3 8.5 21.1 8.3 20.1L3.3 3.9C3.1 3.1 3.5 2.5 4.2 2.8Z"
              fill="#000000" stroke="#FFFFFF" stroke-width="1.6" stroke-linejoin="round"/>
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
  let originalTitle = null;

  function setTitlePrefix(prefix) {
    if (originalTitle === null) {
      originalTitle = document.title.replace(/^[●⚠]\s+/, '');
    }
    if (prefix) {
      document.title = prefix + ' ' + originalTitle;
    } else if (originalTitle !== null) {
      document.title = originalTitle;
      originalTitle = null;
    }
  }

  function triggerTakeover() {
    if (!active && !hud.classList.contains('needs-help')) return;
    takenOver = true;
    active = false;
    frame.classList.remove('active', 'needs-help');
    hud.classList.remove('active', 'needs-help');
    cursor.classList.remove('active');
    targetBox.classList.remove('active');
    setTitlePrefix(null);
    try {
      if (typeof window.__nettoTakeover === 'function') {
        window.__nettoTakeover(JSON.stringify({ url: location.href, reason: 'user_takeover' }));
      }
    } catch (_) {}
  }

  takeoverBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    triggerTakeover();
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && (active || hud.classList.contains('needs-help'))) {
      triggerTakeover();
    }
  }, true);

  window.__nettoAgent = {
    __version: 2,
    activate(name, status) {
      takenOver = false;
      active = true;
      frame.classList.remove('needs-help');
      hud.classList.remove('needs-help');
      if (name) {
        agentLabel.textContent = name;
        cursorBadge.textContent = name.replace(/\s+Agent$/i, '') || 'Netto';
      }
      if (status) statusText.textContent = status;
      takeoverBtn.textContent = 'Step In (Esc)';
      frame.classList.add('active');
      hud.classList.add('active');
      cursor.classList.add('active');
      setTitlePrefix('●');
    },
    needsHelp(reason) {
      takenOver = true;
      active = false;
      agentLabel.textContent = 'Needs your help';
      statusText.textContent = reason || 'Please complete this step in the tab';
      takeoverBtn.textContent = 'Dismiss';
      frame.classList.add('active', 'needs-help');
      hud.classList.add('active', 'needs-help');
      cursor.classList.remove('active');
      targetBox.classList.remove('active');
      setTitlePrefix('⚠');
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
      frame.classList.remove('active', 'needs-help');
      hud.classList.remove('active', 'needs-help');
      cursor.classList.remove('active');
      targetBox.classList.remove('active');
      setTitlePrefix(null);
    },
    isTakenOver() {
      return takenOver;
    },
    clearTakeover() {
      takenOver = false;
      frame.classList.remove('needs-help');
      hud.classList.remove('needs-help');
      setTitlePrefix(null);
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

/// Read-only organized Markdown extractor of what is visibly rendered on screen.
/// Filters out hidden/zero-size/aria-hidden DOM nodes to reduce hidden prompt-injection surface.
pub const PAGE_MARKDOWN_JS: &str = r##"((maxChars = 9000) => {
  const isVisible = (el) => {
    if (!el || el.nodeType !== 1) return false;
    if (el.id === 'netto-agent-overlay-host') return false;
    if (el.getAttribute('aria-hidden') === 'true') return false;
    if (el.closest('[aria-hidden="true"], [hidden], template, script, style, noscript')) return false;
    const st = window.getComputedStyle(el);
    if (!st || st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity) === 0) {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };

  const clean = (s) => String(s || '').replace(/\s+/g, ' ').trim();
  const root = document.querySelector('main, article, [role="main"]') || document.body;
  const lines = [];
  const seenText = new Set();

  const pushUnique = (line) => {
    if (!line) return;
    const key = line.toLowerCase();
    if (seenText.has(key)) return;
    seenText.add(key);
    lines.push(line);
  };

  if (root) {
    const blocks = root.querySelectorAll('h1, h2, h3, h4, p, li, blockquote, pre, tr');
    for (const el of blocks) {
      if (!isVisible(el)) continue;
      if (el.tagName === 'LI' && el.closest('li') !== el) continue;
      if (el.tagName === 'P' && el.closest('li, blockquote')) continue;
      const tag = el.tagName.toLowerCase();
      if (tag === 'pre') {
        const code = (el.innerText || '').trim().slice(0, 1200);
        if (code) lines.push('```\n' + code + '\n```');
        continue;
      }
      if (tag === 'tr') {
        const cells = Array.from(el.querySelectorAll('th, td')).map(c => clean(c.innerText).replace(/\|/g, '\\|'));
        if (cells.some(Boolean)) lines.push('| ' + cells.join(' | ') + ' |');
        continue;
      }
      const txt = clean(el.innerText);
      if (!txt) continue;
      if (tag === 'h1') pushUnique('# ' + txt);
      else if (tag === 'h2') pushUnique('## ' + txt);
      else if (tag === 'h3') pushUnique('### ' + txt);
      else if (tag === 'h4') pushUnique('#### ' + txt);
      else if (tag === 'li') pushUnique('- ' + txt);
      else if (tag === 'blockquote') pushUnique('> ' + txt);
      else pushUnique(txt);
    }
  }

  if (lines.length === 0 && root) {
    const fallback = (root.innerText || '').replace(/\n{3,}/g, '\n\n').trim();
    if (fallback) lines.push(fallback);
  }

  const controls = [];
  const ctrlNodes = document.querySelectorAll('a[href], button, input:not([type="hidden"]), textarea, select, [role="button"]');
  let idx = 1;
  for (const el of ctrlNodes) {
    if (controls.length >= 45) break;
    if (!isVisible(el)) continue;
    const r = el.getBoundingClientRect();
    if (r.bottom < 0 || r.top > window.innerHeight + 600) continue;
    const ref = 'n' + (idx++);
    el.setAttribute('data-netto-ref', ref);
    const label = clean(
      el.getAttribute('aria-label') ||
      el.getAttribute('placeholder') ||
      el.getAttribute('title') ||
      el.innerText ||
      el.value ||
      ''
    ).slice(0, 90);
    const href = el.tagName === 'A' && el.href ? ` (${el.href.slice(0, 100)})` : '';
    controls.push(`- [${ref}] <${el.tagName.toLowerCase()}> ${label || '(unlabeled)'}${href}`);
  }

  const scrollY = Math.round(window.scrollY);
  const scrollH = document.documentElement ? document.documentElement.scrollHeight : 0;
  const header = [
    `# ${clean(document.title) || 'Untitled page'}`,
    `- **URL:** ${location.href}`,
    `- **Viewport:** ${window.innerWidth}x${window.innerHeight} (scroll ${scrollY}/${scrollH})`,
    ''
  ].join('\n');

  const bodyMd = lines.join('\n\n');
  const controlsMd = controls.length ? `\n\n## Visible Controls\n${controls.join('\n')}` : '';
  const combined = (header + '## Visible Content\n' + bodyMd + controlsMd).slice(0, maxChars);

  return {
    title: document.title || '',
    url: location.href,
    markdown: combined
  };
})"##;

/// Optional Code-as-Markdown extractor for inspecting page structure, scripts,
/// metadata, and hidden/offscreen DOM nodes when explicitly enabled by the user.
pub const PAGE_CODE_MARKDOWN_JS: &str = r##"((maxChars = 9000) => {
  const clean = (s) => String(s || '').replace(/\s+/g, ' ').trim();
  const metas = Array.from(document.querySelectorAll('meta'))
    .slice(0, 24)
    .map(m => {
      const k = m.getAttribute('name') || m.getAttribute('property') || m.getAttribute('http-equiv') || '';
      const v = clean(m.getAttribute('content') || '').slice(0, 160);
      return (k || v) ? `- \`${k || 'meta'}\`: ${v}` : '';
    })
    .filter(Boolean);

  const scripts = Array.from(document.querySelectorAll('script[src]'))
    .slice(0, 24)
    .map(s => `- ${s.src}`);

  const hiddenFindings = [];
  for (const el of Array.from(document.querySelectorAll('[hidden], [aria-hidden="true"], [style*="display:none" i], [style*="display: none" i], [style*="opacity:0" i], [style*="opacity: 0" i]'))) {
    if (el.id === 'netto-agent-overlay-host') continue;
    const txt = clean(el.textContent || '').slice(0, 180);
    if (txt) {
      hiddenFindings.push(`- <${el.tagName.toLowerCase()}> ${txt}`);
    }
    if (hiddenFindings.length >= 20) break;
  }

  const clone = document.documentElement.cloneNode(true);
  clone.querySelectorAll('#netto-agent-overlay-host, svg path').forEach(n => n.remove());
  const htmlBudget = Math.max(1500, maxChars - 2200);
  const htmlSnippet = (clone.outerHTML || '').slice(0, htmlBudget);

  const sections = [
    `# Page Source Report`,
    `- **URL:** ${location.href}`,
    metas.length ? `\n## Meta Tags\n${metas.join('\n')}` : '',
    scripts.length ? `\n## External Scripts\n${scripts.join('\n')}` : '',
    hiddenFindings.length ? `\n## Hidden DOM Text Nodes\n${hiddenFindings.join('\n')}` : '\n## Hidden DOM Text Nodes\n- None with text content detected',
    `\n## HTML Snapshot\n\`\`\`html\n${htmlSnippet}\n\`\`\``
  ].filter(Boolean).join('\n');

  return {
    url: location.href,
    markdown: sections.slice(0, maxChars)
  };
})"##;
