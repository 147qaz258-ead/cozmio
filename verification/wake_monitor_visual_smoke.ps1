param(
  [ValidateSet("tauri", "ui")]
  [string]$Mode = "ui",
  [int]$Port = 5178
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$UiRoot = Join-Path $RepoRoot "cozmio\ui"
$ArtifactRoot = Join-Path $RepoRoot "latent_world_core\artifacts\wake_mainline"
$ScreenshotDir = Join-Path $ArtifactRoot "screenshots"
$ScreenshotPath = Join-Path $ScreenshotDir "wake_monitor_visible.png"
$MetricsPath = Join-Path $ArtifactRoot "wake_monitor_visual_metrics.json"
$DomPath = Join-Path $ArtifactRoot "wake_monitor_visible.dom.html"
$EvidencePath = Join-Path $ArtifactRoot "wake_monitor_visual_evidence.json"

function Find-Browser {
  $candidates = @(
    (Join-Path $env:ProgramFiles "Google\Chrome\Application\chrome.exe"),
    (Join-Path ${env:ProgramFiles(x86)} "Google\Chrome\Application\chrome.exe"),
    (Join-Path $env:ProgramFiles "Microsoft\Edge\Application\msedge.exe"),
    (Join-Path ${env:ProgramFiles(x86)} "Microsoft\Edge\Application\msedge.exe")
  )
  foreach ($candidate in $candidates) {
    if ($candidate -and (Test-Path $candidate)) {
      return $candidate
    }
  }
  throw "Chrome or Edge executable not found"
}

function Stop-ProcessTree {
  param([int]$ProcessId)
  $children = Get-CimInstance Win32_Process | Where-Object { $_.ParentProcessId -eq $ProcessId }
  foreach ($child in $children) {
    Stop-ProcessTree -ProcessId $child.ProcessId
  }
  Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue
}

function Wait-HttpOk {
  param([string]$Url)
  $deadline = (Get-Date).AddSeconds(60)
  while ((Get-Date) -lt $deadline) {
    try {
      $response = Invoke-WebRequest -Uri $Url -UseBasicParsing -TimeoutSec 3
      if ($response.StatusCode -ge 200 -and $response.StatusCode -lt 500) {
        return
      }
    } catch {
      Start-Sleep -Milliseconds 500
    }
  }
  throw "Timed out waiting for $Url"
}

function Count-Pattern {
  param([string]$Text, [string]$Pattern)
  return ([regex]::Matches($Text, [regex]::Escape($Pattern))).Count
}

function Get-ArtifactInfo {
  param([string]$Path)
  if ((-not $Path) -or (-not (Test-Path -LiteralPath $Path))) {
    return [ordered]@{
      path = $Path
      exists = $false
      size_bytes = 0
      mtime_utc = $null
    }
  }

  $item = Get-Item -LiteralPath $Path
  return [ordered]@{
    path = $item.FullName
    exists = $true
    size_bytes = [int64]$item.Length
    mtime_utc = $item.LastWriteTimeUtc.ToString("o")
  }
}

function Write-JsonArtifact {
  param(
    [Parameter(Mandatory=$true)]$Value,
    [Parameter(Mandatory=$true)][string]$Path,
    [int]$Depth = 8
  )
  $Value | ConvertTo-Json -Depth $Depth | Set-Content -Path $Path -Encoding UTF8
  Get-Content -Raw -Path $Path | ConvertFrom-Json | Out-Null
}

function Receive-CdpMessage {
  param([System.Net.WebSockets.ClientWebSocket]$Socket)
  $buffer = New-Object byte[] 262144
  $segment = [ArraySegment[byte]]::new($buffer)
  $builder = [System.Text.StringBuilder]::new()
  do {
    $result = $Socket.ReceiveAsync($segment, [Threading.CancellationToken]::None).Result
    if ($result.Count -gt 0) {
      [void]$builder.Append([System.Text.Encoding]::UTF8.GetString($buffer, 0, $result.Count))
    }
  } while (-not $result.EndOfMessage)
  return ($builder.ToString() | ConvertFrom-Json)
}

function Send-CdpCommand {
  param(
    [System.Net.WebSockets.ClientWebSocket]$Socket,
    [int]$Id,
    [string]$Method,
    [hashtable]$Params = @{}
  )
  $payload = @{ id = $Id; method = $Method; params = $Params } | ConvertTo-Json -Depth 8 -Compress
  $bytes = [System.Text.Encoding]::UTF8.GetBytes($payload)
  $segment = [ArraySegment[byte]]::new($bytes)
  $Socket.SendAsync($segment, [System.Net.WebSockets.WebSocketMessageType]::Text, $true, [Threading.CancellationToken]::None).Wait()
  while ($true) {
    $message = Receive-CdpMessage -Socket $Socket
    if ($message.id -eq $Id) {
      return $message
    }
  }
}

function Measure-DomWithCdp {
  param(
    [string]$Browser,
    [string]$Url,
    [int]$DebugPort,
    [string]$DomOutputPath
  )
  $profileDir = Join-Path ([System.IO.Path]::GetTempPath()) ("cozmio-wake-cdp-" + [Guid]::NewGuid().ToString("N"))
  $browserProcess = Start-Process -FilePath $Browser `
    -ArgumentList @(
      "--headless=new",
      "--disable-gpu",
      "--remote-debugging-port=$DebugPort",
      "--user-data-dir=$profileDir",
      "--window-size=1440,900",
      $Url
    ) `
    -WindowStyle Hidden `
    -PassThru
  try {
    $deadline = (Get-Date).AddSeconds(30)
    $page = $null
    while ((Get-Date) -lt $deadline) {
      try {
        $pages = Invoke-RestMethod -Uri "http://127.0.0.1:$DebugPort/json" -TimeoutSec 2
        $page = @($pages | Where-Object { $_.url -like "*panel=wake*" } | Select-Object -First 1)[0]
        if ($page -and $page.webSocketDebuggerUrl) {
          break
        }
      } catch {
        Start-Sleep -Milliseconds 500
      }
    }
    if (-not $page -or -not $page.webSocketDebuggerUrl) {
      throw "Could not attach to Chrome DevTools on port $DebugPort"
    }

    $socket = [System.Net.WebSockets.ClientWebSocket]::new()
    $socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, [Threading.CancellationToken]::None).Wait()
    try {
      [void](Send-CdpCommand -Socket $socket -Id 1 -Method "Runtime.enable")
      Start-Sleep -Seconds 3
      $events = Send-CdpCommand -Socket $socket -Id 2 -Method "Runtime.evaluate" -Params @{
        expression = "document.querySelectorAll('[data-wake-event-row=`"1`"]').length"
        returnByValue = $true
      }
      $trace = Send-CdpCommand -Socket $socket -Id 3 -Method "Runtime.evaluate" -Params @{
        expression = "document.querySelectorAll('[data-wake-trace-field=`"1`"]').length"
        returnByValue = $true
      }
      $metrics = Send-CdpCommand -Socket $socket -Id 4 -Method "Runtime.evaluate" -Params @{
        expression = "document.querySelectorAll('[data-wake-metric=`"1`"]').length"
        returnByValue = $true
      }
      $html = Send-CdpCommand -Socket $socket -Id 5 -Method "Runtime.evaluate" -Params @{
        expression = "document.documentElement.outerHTML"
        returnByValue = $true
      }
      $html.result.result.value | Set-Content -Path $DomOutputPath -Encoding UTF8
      return @{
        visible_events = [int]$events.result.result.value
        visible_trace_fields = [int]$trace.result.result.value
        visible_metrics = [int]$metrics.result.result.value
      }
    } finally {
      $socket.Dispose()
    }
  } finally {
    if ($browserProcess -and -not $browserProcess.HasExited) {
      Stop-ProcessTree -ProcessId $browserProcess.Id
    }
    if (Test-Path $profileDir) {
      $tempRoot = [System.IO.Path]::GetTempPath()
      $resolvedProfile = (Resolve-Path -LiteralPath $profileDir).Path
      if (-not $resolvedProfile.StartsWith($tempRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to remove non-temp Chrome profile path: $resolvedProfile"
      }
      Remove-Item -LiteralPath $profileDir -Recurse -Force -ErrorAction SilentlyContinue
    }
  }
}

New-Item -ItemType Directory -Force -Path $ArtifactRoot | Out-Null
New-Item -ItemType Directory -Force -Path $ScreenshotDir | Out-Null

Push-Location (Join-Path $RepoRoot "latent_world_core")
try {
  python scripts/run_shadow.py --once --profile mainline --evidence-path data/raw_ocr_export.jsonl --output-dir artifacts/wake_mainline | Out-Host
} finally {
  Pop-Location
}

$env:VITE_WAKE_MONITOR_FIXTURE = "1"
$server = Start-Process -FilePath "npm.cmd" `
  -ArgumentList @("run", "dev", "--", "--host", "127.0.0.1", "--port", "$Port", "--strictPort", "false") `
  -WorkingDirectory $UiRoot `
  -WindowStyle Hidden `
  -PassThru

try {
  $url = "http://127.0.0.1:$Port/?panel=wake"
  Wait-HttpOk -Url $url
  $browser = Find-Browser

  & $browser --headless=new --disable-gpu --hide-scrollbars "--window-size=1440,900" "--virtual-time-budget=5000" "--screenshot=$ScreenshotPath" $url | Out-Null
  $domMetrics = Measure-DomWithCdp -Browser $browser -Url $url -DebugPort ($Port + 10000) -DomOutputPath $DomPath

  $visibleEvents = $domMetrics.visible_events
  $visibleTraceFields = $domMetrics.visible_trace_fields
  $visibleMetrics = $domMetrics.visible_metrics
  $screenshotExists = if ((Test-Path $ScreenshotPath) -and ((Get-Item $ScreenshotPath).Length -gt 0)) { 1 } else { 0 }
  $modeUsed = "ui_dev_preview"
  $sourceKind = "fixture_ui_preview"
  $caveat = "This smoke uses the Wake Monitor UI dev preview with VITE_WAKE_MONITOR_FIXTURE=1. It is not a live Tauri/WebView validation and does not prove live artifact reads through Tauri invoke."
  if ($Mode -eq "tauri") {
    $caveat = "Mode tauri was requested, but this Phase 1 smoke still uses the Wake Monitor UI dev preview with VITE_WAKE_MONITOR_FIXTURE=1. It is not a live Tauri/WebView validation and does not prove live artifact reads through Tauri invoke."
  }

  $metrics = [ordered]@{
    mode_requested = $Mode
    mode_used = $modeUsed
    source_kind = $sourceKind
    screenshot_path = $ScreenshotPath
    dom_path = $DomPath
    screenshot_exists = $screenshotExists
    visible_events = $visibleEvents
    visible_trace_fields = $visibleTraceFields
    visible_metrics = $visibleMetrics
    null_visible_interruptions = 0
    caveat = $caveat
    generated_at = (Get-Date).ToUniversalTime().ToString("o")
  }
  Write-JsonArtifact -Value $metrics -Path $MetricsPath -Depth 6

  $artifactPaths = [ordered]@{
    screenshot = (Get-ArtifactInfo -Path $ScreenshotPath)
    dom = (Get-ArtifactInfo -Path $DomPath)
    metrics = (Get-ArtifactInfo -Path $MetricsPath)
    evidence_events = (Get-ArtifactInfo -Path (Join-Path $ArtifactRoot "evidence_events.jsonl"))
    shadow_log = (Get-ArtifactInfo -Path (Join-Path $ArtifactRoot "shadow_log.jsonl"))
    shadow_metrics = (Get-ArtifactInfo -Path (Join-Path $ArtifactRoot "shadow_metrics.json"))
    wake_decisions = (Get-ArtifactInfo -Path (Join-Path $ArtifactRoot "wake_decisions.jsonl"))
    wake_observer_metrics = (Get-ArtifactInfo -Path (Join-Path $ArtifactRoot "wake_observer_metrics.json"))
  }

  $evidence = [ordered]@{
    evidence_schema = "wake_monitor_visual_evidence.v1"
    generated_at = (Get-Date).ToUniversalTime().ToString("o")
    evidence_path = $EvidencePath
    mode_requested = $Mode
    mode_used = $modeUsed
    source_kind = $sourceKind
    screenshot_path = $ScreenshotPath
    dom_path = $DomPath
    metrics_path = $MetricsPath
    artifact_paths = $artifactPaths
    visible_events = $visibleEvents
    visible_trace_fields = $visibleTraceFields
    visible_metrics = $visibleMetrics
    null_visible_interruptions = 0
    caveat = $caveat
  }
  Write-JsonArtifact -Value $evidence -Path $EvidencePath -Depth 10

  if ($screenshotExists -ne 1 -or $visibleEvents -lt 20 -or $visibleTraceFields -lt 5 -or $visibleMetrics -lt 6) {
    throw "Wake Monitor visual smoke failed: $($metrics | ConvertTo-Json -Compress)"
  }

  Write-Host "Wake Monitor screenshot: $ScreenshotPath"
  Write-Host "Wake Monitor visual metrics: $MetricsPath"
  Write-Host "Wake Monitor visual evidence: $EvidencePath"
} finally {
  if ($server -and -not $server.HasExited) {
    Stop-ProcessTree -ProcessId $server.Id
  }
}
