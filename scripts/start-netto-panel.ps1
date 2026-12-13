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
$TokenPath = Join-Path $PanelHome "agent-token.txt"

if (-not (Test-Path $AgentExe)) {
    Write-Host "Building netto-agent..." -ForegroundColor Cyan
    cargo build --release -p netto-agent
    if ($LASTEXITCODE -ne 0) { throw "Failed to build netto-agent" }
}

New-Item -ItemType Directory -Force -Path $PanelHome | Out-Null
if (Test-Path $TokenPath) {
    $AgentToken = (Get-Content $TokenPath -Raw).Trim()
} else {
    $bytes = New-Object byte[] 32
    [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $AgentToken = -join ($bytes | ForEach-Object { $_.ToString("x2") })
    Set-Content -Path $TokenPath -Value $AgentToken -NoNewline
}

if ($LaunchBrowser) {
    if (-not $BrowserExe) {
        $candidates = @(
            "$env:LOCALAPPDATA\Netto\Netto\Application\chrome.exe",
            "$env:ProgramFiles\Netto\Netto\Application\chrome.exe",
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
        "--load-extension=$ExtensionDir"
    )
}

Write-Host ""
Write-Host "Netto Assistant ready:" -ForegroundColor Green
Write-Host "  Agent API : http://127.0.0.1:$AgentPort"
Write-Host "  Token     : $AgentToken"
Write-Host "  Token file: $TokenPath"
Write-Host "  Extension : $ExtensionDir"
Write-Host "Paste the token into Connections in the side panel."
Write-Host "Press Ctrl+C to stop the agent." -ForegroundColor DarkGray

& $AgentExe --cdp-port "$CdpPort" serve --port "$AgentPort" --token "$AgentToken"
