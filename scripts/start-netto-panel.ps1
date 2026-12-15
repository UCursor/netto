param(
    [int]$CdpPort = 9222,
    [int]$AgentPort = 47910,
    [string]$BrowserExe = "",
    [switch]$LaunchBrowser
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$AgentExe = Join-Path $RepoRoot "target\release\netto-agent.exe"
$ExtensionDir = Join-Path $RepoRoot "sidepanel"
$PanelHome = Join-Path $env:LOCALAPPDATA "Netto\panel"

if (-not (Test-Path $AgentExe)) {
    Write-Host "Building netto-agent..." -ForegroundColor Cyan
    $llvmBin = Join-Path $env:USERPROFILE ".local\llvm-mingw\bin"
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $llvmBin) { $env:PATH = "$llvmBin;$cargoBin;" + $env:PATH }
    cargo build --release -p netto-agent
    if ($LASTEXITCODE -ne 0) {
        cargo +stable-x86_64-pc-windows-gnullvm build --release -p netto-agent
        if ($LASTEXITCODE -ne 0) { throw "Failed to build netto-agent" }
    }
}

New-Item -ItemType Directory -Force -Path $PanelHome | Out-Null

if ($LaunchBrowser) {
    if (-not $BrowserExe) {
        $candidates = @(
            "$env:LOCALAPPDATA\Netto\Netto\Application\chrome.exe",
            "$env:ProgramFiles\Netto\Netto\Application\chrome.exe",
            "$env:LOCALAPPDATA\imput\Helium\Application\chrome.exe",
            "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
            "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
        )
        $BrowserExe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if (-not $BrowserExe -or -not (Test-Path $BrowserExe)) {
        throw "No Chromium browser found. Pass -BrowserExe <path>, or load sidepanel\ as an unpacked extension."
    }

    $BrowserProfile = Join-Path $PanelHome "browser-profile"
    Write-Host "Launching the browser with the Netto side panel..." -ForegroundColor Cyan
    Start-Process -FilePath $BrowserExe -ArgumentList @(
        "--remote-debugging-port=$CdpPort",
        "--user-data-dir=$BrowserProfile",
        "--load-extension=$ExtensionDir",
        "--no-first-run"
    )
}

Write-Host ""
Write-Host "Netto Assistant ready (auto-connect enabled):" -ForegroundColor Green
Write-Host "  Agent API : http://127.0.0.1:$AgentPort"
Write-Host "  Extension : $ExtensionDir"
Write-Host "Press Ctrl+C to stop the agent." -ForegroundColor DarkGray

& $AgentExe --cdp-port "$CdpPort" serve --port "$AgentPort"
