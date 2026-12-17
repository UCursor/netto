// Saved OLED cubic-pixel matrix shader:
// Dark Pixel Depth: 0.20 | Pixel Cell Size: 6px | Bayer Dither: 0.00 | Light Falloff: Disabled
(function initOnboardingMatrixShader() {
  const canvas = document.getElementById('matrix-bg')
  if (!canvas) return
  if (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false })
  if (!gl) return

  const vsSrc = 'attribute vec2 a_pos; void main() { gl_Position = vec4(a_pos, 0.0, 1.0); }'
  const fsSrc = `
    precision mediump float;
    uniform vec2 u_res;
    uniform float u_time;
    uniform float u_cell;

    float hash21(vec2 p) {
      p = fract(p * vec2(123.34, 456.21));
      p += dot(p, p + 45.32);
      return fract(p.x * p.y);
    }

    void main() {
      vec2 cellCoord = floor(gl_FragCoord.xy / u_cell);
      vec2 cellLocal = fract(gl_FragCoord.xy / u_cell);
      float wave = 0.5 + 0.5 * sin(cellCoord.x * 0.18 + u_time * 0.45) * cos(cellCoord.y * 0.22 - u_time * 0.32);
      float grain = hash21(cellCoord) * 0.22;
      float raw = (wave * 0.58 + grain) * (1.0 - 0.20 * 0.42);
      float luma = 0.0;
      if (raw > 0.68) luma = 0.10;
      else if (raw > 0.52) luma = 0.06;
      else if (raw > 0.38) luma = 0.03;
      float seam = step(0.18, cellLocal.x) * step(0.18, cellLocal.y);
      gl_FragColor = vec4(vec3(luma * seam), 1.0);
    }
  `
  const compile = (type, src) => {
    const s = gl.createShader(type)
    gl.shaderSource(s, src)
    gl.compileShader(s)
    return s
  }
  const prog = gl.createProgram()
  gl.attachShader(prog, compile(gl.VERTEX_SHADER, vsSrc))
  gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, fsSrc))
  gl.linkProgram(prog)
  gl.useProgram(prog)
  const buf = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, buf)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)
  const loc = gl.getAttribLocation(prog, 'a_pos')
  gl.enableVertexAttribArray(loc)
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0)
  const uRes = gl.getUniformLocation(prog, 'u_res')
  const uTime = gl.getUniformLocation(prog, 'u_time')
  const uCell = gl.getUniformLocation(prog, 'u_cell')
  const frame = (now) => {
    const dpr = Math.min(window.devicePixelRatio || 1, 2)
    const w = Math.max(1, Math.floor(canvas.clientWidth * dpr))
    const h = Math.max(1, Math.floor(canvas.clientHeight * dpr))
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
      gl.viewport(0, 0, w, h)
    }
    gl.uniform2f(uRes, canvas.width, canvas.height)
    gl.uniform1f(uTime, now * 0.001)
    gl.uniform1f(uCell, 6.0 * dpr)
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
    requestAnimationFrame(frame)
  }
  requestAnimationFrame(frame)
})()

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
