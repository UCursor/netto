# Netto

True OLED, privacy-first Chromium browser forked from `imputnet/helium` and `imputnet/helium-windows` (GPL-3.0) with a native Rust core (`crates/`) and low-storage cloud Windows CI builds.

## Phase 1 Changes Included
- **True OLED Dark UI:** Native Chromium `ui/color` neutral ramp remapped to `#000000` canvas, `#08080C` / `#11121A` surfaces, and Netto cobalt accent (`helium-chromium/patches/helium/ui/helium-color-scheme.patch`, `helium-color-mixers.patch`, `default-theme.patch`).
- **Vertical & Compact Defaults:** Defaults new profiles to native Vertical Tabs (`helium-chromium/patches/helium/ui/layout/core.patch`).
- **Full Netto Branding & OLED Onboarding:** Rebranded `Helium` → `Netto`, `helium://` → `netto://`, Windows installer/portable packages (`netto_*.zip` / `netto_*-installer.exe`), generated Netto icons from `assets/netto-logo.png`, and replaced upstream `"Welcome to Helium"` with a local OLED `"Welcome to Netto"` WebUI (`helium-chromium/chromium/components/helium_onboarding/`).
- **Privacy Hardening:** Keeps bundled uBlock Origin + Helium fingerprint noise protection while stripping upstream `imputnet` / `helium.computer` cloud/updater endpoints by default.
- **Rust Workspace (`crates/`):**
  - `crates/netto-core`: Fast local bang router, tracking-parameter stripper, cloud host blocker, and WCAG-verified OLED palette tokens (mirrored into Chromium `build/rust` `cxx` FFI at `helium-chromium/chromium/chrome/browser/netto/`).
  - `crates/netto-agent`: Native Rust CDP + DOM-first bridge, virtual agent cursor overlay, authenticated local HTTP/MCP API, and the standalone browser assistant backend used by the side panel.
  - `crates/netto-cli`: Icon/branding generator (`netto-cli brand`) and full fork verifier (`netto-cli verify`).

## Netto Assistant Side Panel
The `sidepanel/` MV3 extension is a standalone T3-style assistant. It streams directly from OpenAI, Anthropic, Gemini, or a local Ollama server, and in **Agent** mode it calls the authenticated `netto-agent` MCP tools to read and control Netto tabs. No T3 Code installation or cloud account is required beyond the model provider you choose.

```powershell
# Build/start the local agent and launch Netto (or Chrome/Edge) with the side panel
.\scripts\start-netto-panel.ps1 -LaunchBrowser

# Then open the panel (Ctrl+Shift+E), click Connections, paste the token printed
# by the launcher, choose a provider/model, and Save connections.
```

For Ollama, allow the extension origin before testing: set `OLLAMA_ORIGINS=chrome-extension://*` and restart Ollama.


## Local Commands (< 1 GB Disk)
```powershell
# Run Rust unit tests
cargo +stable-x86_64-pc-windows-gnullvm test --workspace

# Regenerate all Chromium/Windows icons from assets/netto-logo.png
.\target\release\netto-cli.exe brand

# Verify all patches, OLED tokens, branding, cloud stripping, and onboarding assets
.\target\release\netto-cli.exe verify
```

## Cloud Windows Build (Zero 150 GB Local Chromium Tree)
Push to GitHub and trigger **Actions → Build Netto Windows binaries (`workflow_dispatch`)** on `windows-2025`. Signing secrets are optional — without Azure secrets, CI packages unsigned `netto_<version>_x64-windows.zip` and `netto_<version>_x64-installer.exe` artifacts automatically.
