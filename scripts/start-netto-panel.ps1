param(
    [int]$CdpPort = 9222,
    [int]$AgentPort = 47910,
    [int]$PanelPort = 47912,
    [int]$T3Port = 47920,
    [string]$BrowserExe = "",
    [switch]$LaunchBrowser
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$AgentExe = Join-Path $RepoRoot "target\release\netto-agent.exe"
$ExtensionDir = Join-Path $RepoRoot "sidepanel"
$PanelHome = Join-Path $env:LOCALAPPDATA "Netto\panel"
$UserDataDir = Join-Path $PanelHome "userdata"
$SettingsPath = Join-Path $UserDataDir "settings.json"
$TokenPath = Join-Path $PanelHome "agent-token.txt"

if (-not (Test-Path $AgentExe)) {
    Write-Host "Building netto-agent release binary..." -ForegroundColor Cyan
    cargo +stable-x86_64-pc-windows-gnullvm build --release -p netto-agent
    if ($LASTEXITCODE -ne 0) { throw "Failed to build netto-agent" }
}

New-Item -ItemType Directory -Force -Path $UserDataDir | Out-Null

# Persist a per-install Bearer token for the Side Panel extension
if (Test-Path $TokenPath) {
    $AgentToken = (Get-Content $TokenPath -Raw).Trim()
} else {
    $bytes = New-Object byte[] 32
    [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $AgentToken = -join ($bytes | ForEach-Object { $_.ToString("x2") })
    Set-Content -Path $TokenPath -Value $AgentToken -NoNewline
}

# Pre-register netto-browser MCP server in the isolated Netto panel settings.json
$settings = @{}
if (Test-Path $SettingsPath) {
    try {
        $existing = Get-Content $SettingsPath -Raw | ConvertFrom-Json
        if ($existing) {
            foreach ($prop in $existing.PSObject.Properties) {
                $settings[$prop.Name] = $prop.Value
            }
        }
    } catch {}
}

$mcpServers = @{}
if ($settings.ContainsKey("mcpServers") -and $settings["mcpServers"]) {
    foreach ($prop in $settings["mcpServers"].PSObject.Properties) {
        $mcpServers[$prop.Name] = $prop.Value
    }
}
$mcpServers["netto-browser"] = @{
    command = $AgentExe
    args    = @("--cdp-port", "$CdpPort", "mcp")
}
$settings["mcpServers"] = $mcpServers
$settings | ConvertTo-Json -Depth 10 | Set-Content -Path $SettingsPath -Encoding UTF8

# Start isolated T3 Code backend (MIT) on loopback port $T3Port
$T3OutLog = Join-Path $PanelHome "t3-stdout.log"
$T3ErrLog = Join-Path $PanelHome "t3-stderr.log"
Remove-Item -Force -ErrorAction SilentlyContinue $T3OutLog, $T3ErrLog

Write-Host "Starting isolated panel backend on http://127.0.0.1:$T3Port ..." -ForegroundColor Cyan
$t3Proc = Start-Process -FilePath "cmd.exe" `
    -ArgumentList "/c", "npx --yes t3@0.1.16 serve --host 127.0.0.1 --port $T3Port --no-browser --base-dir `"$PanelHome`" --auto-bootstrap-project-from-cwd" `
    -WorkingDirectory $RepoRoot `
    -RedirectStandardOutput $T3OutLog `
    -RedirectStandardError $T3ErrLog `
    -PassThru -WindowStyle Hidden

$PairToken = ""
for ($i = 0; $i -lt 90; $i++) {
    if ($t3Proc.HasExited) {
        $errTxt = if (Test-Path $T3ErrLog) { Get-Content $T3ErrLog -Raw } else { "" }
        throw "Panel backend exited early.`n$errTxt"
    }
    if (Test-Path $T3OutLog) {
        $raw = Get-Content $T3OutLog -Raw -ErrorAction SilentlyContinue
        if ($raw -match "Token:\s*(\S+)") {
            $PairToken = $Matches[1].Trim()
            break
        }
    }
    Start-Sleep -Milliseconds 500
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
    if ($BrowserExe -and (Test-Path $BrowserExe)) {
        $BrowserProfile = Join-Path $PanelHome "browser-profile"
        Write-Host "Launching browser with CDP :$CdpPort and Netto Side Panel..." -ForegroundColor Cyan
        Start-Process -FilePath $BrowserExe -ArgumentList @(
            "--remote-debugging-port=$CdpPort",
            "--user-data-dir=$BrowserProfile",
            "--load-extension=$ExtensionDir"
        )
    } else {
        Write-Warning "No Netto/Chromium browser binary found; pass -BrowserExe <path> or load $ExtensionDir unpacked."
    }
}

Write-Host ""
Write-Host "Netto Panel Ready:" -ForegroundColor Green
Write-Host "  OLED Panel URL : http://127.0.0.1:$PanelPort"
Write-Host "  Agent API URL  : http://127.0.0.1:$AgentPort"
Write-Host "  Agent Token    : $AgentToken"
Write-Host "  Extension Dir  : $ExtensionDir"
Write-Host "  MCP Registered : netto-browser (netto-agent --cdp-port $CdpPort mcp)"
Write-Host "Press Ctrl+C to stop both services." -ForegroundColor DarkGray

$agentArgs = @(
    "--cdp-port", "$CdpPort",
    "serve",
    "--port", "$AgentPort",
    "--panel-port", "$PanelPort",
    "--t3-port", "$T3Port",
    "--token", "$AgentToken"
)
if ($PairToken) {
    $agentArgs += @("--t3-pair-token", "$PairToken")
}

try {
    & $AgentExe @agentArgs
} finally {
    if ($t3Proc -and -not $t3Proc.HasExited) {
        Stop-Process -Id $t3Proc.Id -Force -ErrorAction SilentlyContinue
    }
}
