Param(
  [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
)

$ErrorActionPreference = "Stop"

$runner = Join-Path $RepoRoot "cozmio\src-tauri\src\world_projector\runner.rs"
if (-not (Test-Path $runner)) {
  Write-Host "[world_projector_live_lane] FAIL: runner.rs not found at $runner"
  exit 1
}

$text = Get-Content -Raw -Path $runner
$failures = New-Object System.Collections.Generic.List[string]

function Require-Contains($needle, $message) {
  if (-not $text.Contains($needle)) {
    [void]$failures.Add($message)
  }
}

function Forbid-Contains($needle, $message) {
  if ($text.Contains($needle)) {
    [void]$failures.Add($message)
  }
}

Forbid-Contains "read_events_for_windows" "projector must not read current and full-day windows in one blocking call"
Require-Contains "fn read_events_for_window" "projector must have a single-window reader"
Require-Contains "const DAY_WRITE_INTERVAL" "full-day rebuild must have its own cadence"
Require-Contains "day_write_in_flight" "health must expose whether day.md rebuild is still running"
Require-Contains '"current_read_started"' "health must expose current read phase before awaiting blocking IO"
Require-Contains '"current_written"' "health must expose successful current.md write phase"
Require-Contains "[world_projector] day rebuild started" "logs must show when day.md rebuild begins"
Require-Contains "[world_projector] wrote days/" "logs must show when day.md rebuild completes"

$currentReadPos = $text.IndexOf('"current_read_started"')
$daySpawnPos = $text.IndexOf("[world_projector] day rebuild started")
if ($currentReadPos -lt 0 -or $daySpawnPos -lt 0 -or $currentReadPos -gt $daySpawnPos) {
  [void]$failures.Add("current.md foreground lane must run before dispatching day.md rebuild")
}

if ($failures.Count -gt 0) {
  Write-Host "[world_projector_live_lane] FAIL"
  foreach ($failure in $failures) {
    Write-Host " - $failure"
  }
  exit 1
}

Write-Host "[world_projector_live_lane] PASS: current.md live lane is decoupled from day.md rebuild"
exit 0
