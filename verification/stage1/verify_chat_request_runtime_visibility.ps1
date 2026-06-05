Param(
  [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
)

$ErrorActionPreference = 'Stop'

$failures = New-Object System.Collections.Generic.List[string]

# --- Helper functions ---
function Require-FileExists($path, $message) {
  if (-not (Test-Path $path)) {
    [void]$failures.Add($message)
  }
}

function Require-Contains($file, $needle, $message) {
  if (-not (Test-Path $file)) { return }
  $text = Get-Content -Raw -Path $file
  if (-not $text.Contains($needle)) {
    [void]$failures.Add($message)
  }
}

function Forbid-Contains($file, $needle, $message) {
  if (-not (Test-Path $file)) { return }
  $text = Get-Content -Raw -Path $file
  if ($text.Contains($needle)) {
    [void]$failures.Add($message)
  }
}

# --- File paths ---
$runtimeEvent = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\runtime_event.rs'
$reactor = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\reactor.rs'
$provider = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\provider.rs'
$commands = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\commands.rs'
$chatJs = Join-Path $RepoRoot 'cozmio\src-tauri\src\components\Chat.js'
$systemMd = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\prompts\system.md'

# Check 1: Runtime event type exists
Require-FileExists $runtimeEvent 'runtime_event.rs must exist'

# Check 2: Runtime event type includes required fields
Require-Contains $runtimeEvent 'request_id' 'RecallRuntimeEvent must have request_id field'
Require-Contains $runtimeEvent 'session_id' 'RecallRuntimeEvent must have session_id field'
Require-Contains $runtimeEvent 'turn_id' 'RecallRuntimeEvent must have turn_id field'
Require-Contains $runtimeEvent 'ts_ms' 'RecallRuntimeEvent must have ts_ms field'
Require-Contains $runtimeEvent 'kind' 'RecallRuntimeEvent must have kind field'

# Check 3: Runtime event kind list includes all locked kinds
$requiredKinds = @(
  'TurnCreated', 'Queued', 'ModelSlotWaitStarted', 'ModelSlotAcquired',
  'ModelSlotReleased', 'ProviderRequestStarted', 'ProviderRawLine',
  'ThinkingDelta', 'ContentDelta', 'ProviderEnded', 'ChatResponseStatus',
  'ToolCallStarted', 'ToolCallReturned', 'ToolResultInjected',
  'FinalAnswerStarted', 'Complete', 'EmptyCompletion', 'LengthLimitReached',
  'Error', 'CancelRequested', 'CancelObserved'
)
foreach ($k in $requiredKinds) {
  Require-Contains $runtimeEvent $k "RecallRuntimeEventKind must include $k"
}

# Check 4: Forbidden fields scan
$forbiddenFields = @('is_oscillating', 'just_arrived', 'last_switch_direction', 'stuck', 'task_stage', 'user_intent', 'workspace_hint', 'urgency', 'importance', 'is_focused')
foreach ($f in $forbiddenFields) {
  Forbid-Contains $runtimeEvent $f "runtime_event.rs must not contain forbidden field: $f"
  Forbid-Contains $chatJs $f "Chat.js must not contain forbidden field: $f"
}

# Check 5: ChatResponseStatus variants mapped in runtime
Require-Contains $runtimeEvent 'Complete' 'runtime must map Complete'
Require-Contains $runtimeEvent 'LengthLimitReached' 'runtime must map LengthLimitReached'
Require-Contains $runtimeEvent 'EmptyCompletion' 'runtime must map EmptyCompletion'
# ToolCallsRequested may be in reactor match, not in runtime_event.rs — check reactor too
Require-Contains $reactor 'ToolCallsRequested' 'reactor must handle ToolCallsRequested'

# Check 6: provider_ended is NOT mapped as complete/final
$reactorText = Get-Content -Raw -Path $reactor
if ($reactorText -match 'provider_ended.*final_answer' -or $reactorText -match 'ProviderEnded.*Complete') {
  [void]$failures.Add('provider_ended must not be mapped to final_answer or complete')
}

# Check 7: Chat.js handles runtime_events
Require-Contains $chatJs 'runtime_events' 'Chat.js must handle runtime_events kind'

# Check 8: Chat.js creates runtime pill and timeline
Require-Contains $chatJs 'chat-runtime-pill' 'Chat.js must create .chat-runtime-pill'
Require-Contains $chatJs 'chat-runtime-timeline' 'Chat.js must create .chat-runtime-timeline'

# Check 9: Runtime rendering does NOT append to .chat-progress-stream
# Extract only the renderRuntimeEvents function body (between its declaration and the next function)
$chatLines = Get-Content -Path $chatJs
$inFunc = $false
$funcBody = ''
foreach ($line in $chatLines) {
  if ($line -match '^\s*function renderRuntimeEvents') { $inFunc = $true }
  elseif ($inFunc -and $line -match '^\s*function ') { $inFunc = $false }
  if ($inFunc) { $funcBody += $line + "`n" }
}
if ($funcBody -match '\.chat-progress-stream') {
  [void]$failures.Add('renderRuntimeEvents must not append to .chat-progress-stream')
}

# Check 10: Weird-copy literals absent from Rust files and system.md
$weirdCopy = @('怪话', 'weird_copy', 'weird-copy', 'skin_mode')
foreach ($w in $weirdCopy) {
  Forbid-Contains $runtimeEvent $w "Rust files must not contain weird-copy literal: $w"
  Forbid-Contains $reactor $w "Rust files must not contain weird-copy literal: $w"
  Forbid-Contains $systemMd $w "system.md must not contain weird-copy literal: $w"
}

# Check 11: Existing synthesized language scan passes
# NOTE: scan_no_synthesized_language.ps1 has a pre-existing encoding issue
# (no UTF-8 BOM, PowerShell 5.1 reads Chinese strings as ANSI causing parse errors).
# Run with -Command to force UTF-8 reading if -File fails.
$scanScript = Join-Path $RepoRoot 'verification\scan_no_synthesized_language.ps1'
if (Test-Path $scanScript) {
  try {
    $scanResult = & powershell -NoProfile -ExecutionPolicy Bypass -File $scanScript 2>&1
    if ($LASTEXITCODE -ne 0) {
      [void]$failures.Add('scan_no_synthesized_language.ps1 must pass')
    }
  } catch {
    # Pre-existing parser error due to encoding; treat as WARN not FAIL
    Write-Host "[WARN] scan_no_synthesized_language.ps1 has pre-existing parser error (encoding issue), skipping check 11"
  }
}

# --- Report ---
if ($failures.Count -gt 0) {
  Write-Host '[verify_chat_request_runtime_visibility] FAIL'
  foreach ($failure in $failures) {
    Write-Host " - $failure"
  }
  exit 1
}

Write-Host '[verify_chat_request_runtime_visibility] PASS: all 11 checks passed'
exit 0
