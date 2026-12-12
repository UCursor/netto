const DEFAULT_PANEL_URL = 'http://127.0.0.1:47912'
const DEFAULT_AGENT_URL = 'http://127.0.0.1:47910'

const controlStrip = document.getElementById('control-strip')
const statusDot = document.getElementById('status-dot')
const spotlightCard = document.getElementById('spotlight-card')
const btnCopyCmd = document.getElementById('btn-copy-cmd')
const tabTitleEl = document.getElementById('tab-title')
const agentStateEl = document.getElementById('agent-state')
const btnContext = document.getElementById('btn-context')
const btnCode = document.getElementById('btn-code')
const btnSnap = document.getElementById('btn-snap')
const btnTakeover = document.getElementById('btn-takeover')
const btnResume = document.getElementById('btn-resume')
const btnSettings = document.getElementById('btn-settings')
const settingsPopover = document.getElementById('settings-popover')
const cfgTokenInput = document.getElementById('cfg-token')
const cfgPanelUrlInput = document.getElementById('cfg-panel-url')
const cfgAgentUrlInput = document.getElementById('cfg-agent-url')
const cfgHealthEl = document.getElementById('cfg-health')
const btnSaveCfg = document.getElementById('btn-save-cfg')
const snapDrawer = document.getElementById('snap-drawer')
const snapLabel = document.getElementById('snap-label')
const snapSlot = document.getElementById('snap-slot')
const btnSnapCopy = document.getElementById('btn-snap-copy')
const btnSnapClose = document.getElementById('btn-snap-close')
const t3Frame = document.getElementById('t3-frame')
const offlineView = document.getElementById('offline-view')
const offlineError = document.getElementById('offline-error')
const btnRetry = document.getElementById('btn-retry')
const btnOpenCfg = document.getElementById('btn-open-cfg')
const toastEl = document.getElementById('toast')

let config = {
  token: '',
  panelUrl: DEFAULT_PANEL_URL,
  agentUrl: DEFAULT_AGENT_URL,
}
let eventSocket = null
let lastScreenshotDataUrl = ''
let toastTimer = null

function showToast(msg) {
  toastEl.textContent = msg
  toastEl.hidden = false
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => {
    toastEl.hidden = true
  }, 2200)
}

async function loadConfig() {
  if (typeof chrome !== 'undefined' && chrome.storage && chrome.storage.local) {
    const saved = await chrome.storage.local.get(['token', 'panelUrl', 'agentUrl'])
    config = {
      token: saved.token || '',
      panelUrl: (saved.panelUrl || DEFAULT_PANEL_URL).replace(/\/+$/, ''),
      agentUrl: (saved.agentUrl || DEFAULT_AGENT_URL).replace(/\/+$/, ''),
    }
  }
  cfgTokenInput.value = config.token
  cfgPanelUrlInput.value = config.panelUrl
  cfgAgentUrlInput.value = config.agentUrl
}

async function saveConfig() {
  config = {
    token: cfgTokenInput.value.trim(),
    panelUrl: (cfgPanelUrlInput.value.trim() || DEFAULT_PANEL_URL).replace(/\/+$/, ''),
    agentUrl: (cfgAgentUrlInput.value.trim() || DEFAULT_AGENT_URL).replace(/\/+$/, ''),
  }
  if (typeof chrome !== 'undefined' && chrome.storage && chrome.storage.local) {
    await chrome.storage.local.set(config)
  }
}

async function agentFetch(path, options = {}) {
  const headers = {
    'Content-Type': 'application/json',
    ...(options.headers || {}),
  }
  if (config.token) {
    headers.Authorization = `Bearer ${config.token}`
  }
  const resp = await fetch(`${config.agentUrl}${path}`, { ...options, headers })
  const data = await resp.json().catch(() => ({}))
  if (!resp.ok) {
    throw new Error(data.error || `HTTP ${resp.status}`)
  }
  return data
}

function updateAgentIndicators({ activeAgent, takenOver, online }) {
  btnTakeover.hidden = true
  btnResume.hidden = true

  if (takenOver) {
    controlStrip.dataset.state = 'taken-over'
    agentStateEl.textContent = 'Taken over'
    btnResume.hidden = false
  } else if (activeAgent) {
    controlStrip.dataset.state = 'active'
    agentStateEl.textContent = `${activeAgent} active`
    btnTakeover.hidden = false
  } else if (online) {
    controlStrip.dataset.state = 'online'
    agentStateEl.textContent = 'Bridge connected'
  } else {
    controlStrip.dataset.state = 'offline'
    agentStateEl.textContent = 'Bridge offline'
  }
}

async function refreshActiveTab() {
  if (typeof chrome !== 'undefined' && chrome.tabs && chrome.tabs.query) {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true }).catch(() => [])
    if (tab) {
      tabTitleEl.textContent = tab.title || tab.url || 'Active tab'
      tabTitleEl.title = tab.url || ''
      return
    }
  }
  try {
    const data = await agentFetch('/api/tabs')
    const active = (data.tabs || []).find((t) => t.active) || (data.tabs || [])[0]
    if (active) {
      tabTitleEl.textContent = active.title || active.url
      tabTitleEl.title = active.url || ''
    }
  } catch (_) {}
}

function connectEventSocket() {
  if (eventSocket) {
    try {
      eventSocket.close()
    } catch (_) {}
    eventSocket = null
  }
  if (!config.token) return

  const wsBase = config.agentUrl.replace(/^http/, 'ws')
  const ws = new WebSocket(`${wsBase}/ws/events?token=${encodeURIComponent(config.token)}`)
  eventSocket = ws

  ws.onmessage = (event) => {
    try {
      const msg = JSON.parse(event.data)
      if (msg.type === 'status' && msg.data) {
        updateAgentIndicators({
          activeAgent: msg.data.activeAgent,
          takenOver: msg.data.takenOver,
          online: true,
        })
      } else if (msg.type === 'event' && msg.data) {
        const evt = msg.data
        if (evt.kind === 'takeover') {
          updateAgentIndicators({ activeAgent: null, takenOver: true, online: true })
        } else if (evt.kind === 'resume' || evt.kind === 'release') {
          updateAgentIndicators({ activeAgent: null, takenOver: false, online: true })
        } else if (evt.kind === 'action') {
          controlStrip.dataset.state = 'active'
          agentStateEl.textContent = evt.action || 'Agent active'
          btnTakeover.hidden = false
          btnResume.hidden = true
        }
      }
    } catch (_) {}
  }

  ws.onerror = () => {
    updateAgentIndicators({ activeAgent: null, takenOver: false, online: false })
  }
}

async function checkAndMountPanel() {
  offlineError.textContent = ''
  let agentOk = false
  let panelOk = false

  try {
    const h = await fetch(`${config.agentUrl}/health`)
    agentOk = h.ok
  } catch (_) {}

  try {
    const p = await fetch(`${config.panelUrl}/`)
    panelOk = p.ok || p.status === 401 || p.status === 302
  } catch (_) {}

  cfgHealthEl.textContent = `Agent: ${agentOk ? 'OK' : 'offline'} | Panel: ${panelOk ? 'OK' : 'offline'}`

  if (panelOk) {
    offlineView.hidden = true
    t3Frame.hidden = false
    if (t3Frame.src !== `${config.panelUrl}/`) {
      t3Frame.src = `${config.panelUrl}/`
    }
  } else {
    t3Frame.hidden = true
    offlineView.hidden = false
    offlineError.textContent = agentOk
      ? 'Agent is online, waiting for local T3 panel backend on 127.0.0.1:47920.'
      : 'Cannot reach local Netto panel proxy (127.0.0.1:47912).'
  }

  if (agentOk && config.token) {
    try {
      const st = await agentFetch('/api/status')
      updateAgentIndicators({
        activeAgent: st.activeAgent,
        takenOver: st.takenOver,
        online: true,
      })
      connectEventSocket()
    } catch (e) {
      agentStateEl.textContent = 'Invalid token'
      cfgHealthEl.textContent = `Auth error: ${e.message}`
    }
  } else {
    updateAgentIndicators({ activeAgent: null, takenOver: false, online: false })
  }
}

function sendContextToChatbar(text, label) {
  let acked = false
  const onMsg = (e) => {
    if (e.data && e.data.type === 'netto:paste-ack') {
      acked = !!e.data.ok
      window.removeEventListener('message', onMsg)
    }
  }
  window.addEventListener('message', onMsg)

  if (!t3Frame.hidden && t3Frame.contentWindow) {
    t3Frame.contentWindow.postMessage({ type: 'netto:paste-context', text }, '*')
  }

  setTimeout(async () => {
    window.removeEventListener('message', onMsg)
    if (acked) {
      showToast(`${label} inserted into chatbar`)
    } else {
      await navigator.clipboard.writeText(text).catch(() => {})
      showToast(`${label} copied (paste into chatbar)`)
    }
  }, 140)
}

btnContext.addEventListener('click', async () => {
  try {
    const res = await agentFetch('/api/snapshot', {
      method: 'POST',
      body: JSON.stringify({ maxTextChars: 3500, maxElements: 60 }),
    })
    const snap = res.snapshot || {}
    const refs = (snap.elements || [])
      .slice(0, 35)
      .map((el) => `[${el.ref}] <${el.tag}> ${el.label || el.href || ''}`.trim())
      .join('\n')
    const block = [
      `Active Netto Tab: ${snap.title || ''} (${snap.url || ''})`,
      refs ? `Interactive Elements:\n${refs}` : '',
      snap.text ? `Page Text:\n${snap.text.slice(0, 2200)}` : '',
    ]
      .filter(Boolean)
      .join('\n\n')
    sendContextToChatbar(block, 'Tab context')
  } catch (e) {
    showToast(`Snapshot failed: ${e.message}`)
  }
})

btnCode.addEventListener('click', async () => {
  try {
    const res = await agentFetch('/api/read-code', {
      method: 'POST',
      body: JSON.stringify({ mode: 'html', maxChars: 6000 }),
    })
    const code = res.code || {}
    const block = `Active Tab HTML (${code.url || ''}):\n\`\`\`html\n${code.html || ''}\n\`\`\``
    sendContextToChatbar(block, 'Page code')
  } catch (e) {
    showToast(`Code read failed: ${e.message}`)
  }
})

btnSnap.addEventListener('click', async () => {
  try {
    const res = await agentFetch('/api/screenshot', {
      method: 'POST',
      body: JSON.stringify({ fullPage: false }),
    })
    lastScreenshotDataUrl = `data:${res.mimeType || 'image/jpeg'};base64,${res.dataBase64}`
    snapSlot.textContent = ''
    const img = document.createElement('img')
    img.src = lastScreenshotDataUrl
    img.alt = 'Captured active tab screenshot'
    snapSlot.appendChild(img)
    snapLabel.textContent = res.url || 'Active tab screenshot'
    snapDrawer.hidden = false
  } catch (e) {
    showToast(`Screenshot failed: ${e.message}`)
  }
})

btnSnapCopy.addEventListener('click', async () => {
  if (!lastScreenshotDataUrl) return
  try {
    const blob = await (await fetch(lastScreenshotDataUrl)).blob()
    await navigator.clipboard.write([new ClipboardItem({ [blob.type]: blob })])
    showToast('Screenshot copied')
  } catch (_) {
    await navigator.clipboard.writeText(lastScreenshotDataUrl).catch(() => {})
    showToast('Screenshot data URL copied')
  }
})

btnSnapClose.addEventListener('click', () => {
  snapDrawer.hidden = true
})

btnTakeover.addEventListener('click', async () => {
  try {
    await agentFetch('/api/takeover', {
      method: 'POST',
      body: JSON.stringify({ reason: 'sidepanel_takeover' }),
    })
    updateAgentIndicators({ activeAgent: null, takenOver: true, online: true })
    showToast('Agent halted — you have control')
  } catch (e) {
    showToast(`Take Over failed: ${e.message}`)
  }
})

btnResume.addEventListener('click', async () => {
  try {
    await agentFetch('/api/resume', { method: 'POST', body: '{}' })
    updateAgentIndicators({ activeAgent: null, takenOver: false, online: true })
    showToast('Agent control resumed')
  } catch (e) {
    showToast(`Resume failed: ${e.message}`)
  }
})

function toggleSettings(forceOpen) {
  const next = typeof forceOpen === 'boolean' ? forceOpen : settingsPopover.hidden
  settingsPopover.hidden = !next
  btnSettings.setAttribute('aria-expanded', String(next))
}

btnSettings.addEventListener('click', () => toggleSettings())
btnOpenCfg.addEventListener('click', () => toggleSettings(true))
btnRetry.addEventListener('click', () => checkAndMountPanel())
btnSaveCfg.addEventListener('click', async () => {
  await saveConfig()
  toggleSettings(false)
  await checkAndMountPanel()
  showToast('Panel settings saved')
})

if (btnCopyCmd) {
  btnCopyCmd.addEventListener('click', async () => {
    await navigator.clipboard.writeText('.\\scripts\\start-netto-panel.ps1').catch(() => {})
    showToast('Command copied')
  })
}

if (spotlightCard) {
  spotlightCard.addEventListener('pointermove', (e) => {
    const r = spotlightCard.getBoundingClientRect()
    spotlightCard.style.setProperty('--mx', `${Math.round(e.clientX - r.left)}px`)
    spotlightCard.style.setProperty('--my', `${Math.round(e.clientY - r.top)}px`)
  })
}

if (typeof chrome !== 'undefined' && chrome.tabs) {
  chrome.tabs.onActivated.addListener(() => refreshActiveTab())
  chrome.tabs.onUpdated.addListener((_, change) => {
    if (change.title || change.url) refreshActiveTab()
  })
}

;(async () => {
  await loadConfig()
  await refreshActiveTab()
  await checkAndMountPanel()
})()
