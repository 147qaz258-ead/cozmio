Param(
  [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
)

$ErrorActionPreference = 'Stop'

$contextBundle = Join-Path $RepoRoot 'cozmio\src-tauri\src\recall_agent\context_bundle.rs'
if (-not (Test-Path $contextBundle)) {
  Write-Host "[context_bundle_entrypoints_only] FAIL: context_bundle.rs not found at $contextBundle"
  exit 1
}

$text = Get-Content -Raw -Path $contextBundle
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

Require-Contains '## World Entrypoints' 'context bundle must expose world entrypoints'
Require-Contains '## Memory Entrypoints' 'context bundle must expose memory entrypoints'
Require-Contains 'file_entry_line' 'context bundle must render file metadata entries'
Require-Contains 'read_event_count_prefix' 'context bundle may read bounded mechanical metadata'

Forbid-Contains 'CURRENT_MD_MAX_CHARS' 'current.md body must not be default-injected'
Forbid-Contains 'SESSION_MD_MAX_CHARS' 'session markdown body must not be default-injected'
Forbid-Contains 'COMPACT_SUMMARY_MAX_CHARS' 'compact summary body must not be default-injected'
Forbid-Contains 'SESSION_SUMMARY_MAX_CHARS' 'session summary body must not be default-injected'
Forbid-Contains 'PROJECT_MEMORY_INJECT_MAX_CHARS' 'project memory body must not be default-injected'
Forbid-Contains 'read_truncated_chars' 'default prompt path must not use truncated body injection'

if ($failures.Count -gt 0) {
  Write-Host '[context_bundle_entrypoints_only] FAIL'
  foreach ($failure in $failures) {
    Write-Host " - $failure"
  }
  exit 1
}

Write-Host '[context_bundle_entrypoints_only] PASS: system context lists entrypoints without default body injection'
exit 0
