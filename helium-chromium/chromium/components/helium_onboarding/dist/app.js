// Connects Netto's OLED onboarding page to Chromium's OnboardingMessageHandler
// while keeping full interactive preview behavior outside Chromium WebUI.

const hasChromeWebUI = typeof window.chrome !== 'undefined' && typeof window.chrome.send === 'function'
let callbackSeq = 1
const pendingCallbacks = new Map()

if (hasChromeWebUI) {
  window.cr = window.cr || {}
  window.cr.webUIResponse = (id, isSuccess, response) => {
    const entry = pendingCallbacks.get(id)
    if (!entry) return
    pendingCallbacks.delete(id)
    if (isSuccess) entry.resolve(response)
    else entry.reject(new Error(String(response)))
  }
}

function sendWithPromise(method, ...args) {
  if (!hasChromeWebUI) {
    return Promise.resolve(null)
  }
  const id = `netto_cb_${callbackSeq++}`
  return new Promise((resolve, reject) => {
    pendingCallbacks.set(id, { resolve, reject })
    window.chrome.send(method, [id, ...args])
  })
}

const previewEl = document.getElementById('browser-preview')
const previewLabel = document.getElementById('preview-layout-label')
const statusMsg = document.getElementById('status-msg')
const profileInput = document.getElementById('profile-name')
const cloudToggle = document.getElementById('toggle-cloud')
const layoutButtons = Array.from(document.querySelectorAll('.layout-option'))

const LAYOUT_LABELS = {
  vertical: 'Vertical OLED',
  compact: 'Compact OLED',
  classic: 'Classic OLED',
}

function selectLayout(btn, persist) {
  const layoutKey = btn.dataset.layout || 'vertical'
  const prefVal = Number(btn.dataset.prefValue ?? 2)

  for (const b of layoutButtons) {
    const active = b === btn
    b.classList.toggle('is-selected', active)
    b.setAttribute('aria-checked', String(active))
  }

  previewEl.dataset.layout = layoutKey
  previewLabel.textContent = LAYOUT_LABELS[layoutKey] || 'Vertical OLED'

  if (persist) {
    sendWithPromise('setPref', 'browser.layout', prefVal).catch(() => {})
    statusMsg.textContent = `${LAYOUT_LABELS[layoutKey]} selected.`
  }
}

layoutButtons.forEach((btn) => {
  btn.addEventListener('click', () => selectLayout(btn, true))
})

cloudToggle.addEventListener('change', () => {
  const enabled = cloudToggle.checked
  sendWithPromise('setPref', 'services.enabled', enabled).catch(() => {})
  sendWithPromise('setPref', 'services.user_consented', enabled).catch(() => {})
  statusMsg.textContent = enabled
    ? 'External services enabled.'
    : 'External services disabled.'
})

document.getElementById('default-browser-btn').addEventListener('click', () => {
  if (hasChromeWebUI) {
    window.chrome.send('setAsDefaultBrowser', [])
  }
  statusMsg.textContent = 'Requested system default browser check.'
})

async function finishSetup() {
  const name = profileInput.value.trim()
  if (name && hasChromeWebUI) {
    window.chrome.send('setProfileName', [name])
  }
  await sendWithPromise('setPref', 'completed_onboarding', true).catch(() => {})
  if (hasChromeWebUI) {
    window.location.href = 'netto://newtab'
  } else {
    statusMsg.textContent = 'Setup complete — ready to browse in Netto.'
  }
}

document.getElementById('skip-btn').addEventListener('click', finishSetup)
document.getElementById('finish-btn').addEventListener('click', finishSetup)

// Hydrate initial profile name and prefs if running inside live Chromium
if (hasChromeWebUI) {
  sendWithPromise('getProfileName')
    .then((name) => {
      if (typeof name === 'string' && name.trim()) {
        profileInput.value = name.trim()
      }
    })
    .catch(() => {})

  sendWithPromise('getPrefs')
    .then((prefs) => {
      if (!prefs || typeof prefs !== 'object') return
      if (typeof prefs['services.enabled'] === 'boolean') {
        cloudToggle.checked = prefs['services.enabled']
      }
      if (typeof prefs['browser.layout'] === 'number') {
        const match = layoutButtons.find(
          (b) => Number(b.dataset.prefValue) === prefs['browser.layout'],
        )
        if (match) selectLayout(match, false)
      }
    })
    .catch(() => {})
}
