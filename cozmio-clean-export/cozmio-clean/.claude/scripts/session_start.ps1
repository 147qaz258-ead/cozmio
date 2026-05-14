$ErrorActionPreference = "SilentlyContinue"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$progressPath = Join-Path $repoRoot "claude-progress.txt"
$featuresPath = Join-Path $repoRoot "feature_list.json"

$progress = ""
$features = ""
$gitlog = ""

if (Test-Path $progressPath) {
    $progress = Get-Content $progressPath -Raw
}

if (Test-Path $featuresPath) {
    $features = Get-Content $featuresPath -Raw
}

$gitlog = git -C $repoRoot log --oneline -10 2>$null

$context = @"
# Cozmio Session Context

## Recent Progress
$progress

## Feature List
$features

## Recent Git History
$gitlog

## Session Instruction
Start by reading claude-progress.txt and feature_list.json.
Choose one active failing or incomplete feature.
Do not claim completion without verification evidence.

## Task Routing
- Unclear idea: use /discover-task
- Need plan: use /plan-task
- Approved plan: use /implement-task
- Bug/verification failure: use /debug-task
- Completion claim: use /verify-task first
- End of substantial work: use /handoff-task
"@

$result = @{
    hookSpecificOutput = @{
        hookEventName = "SessionStart"
        additionalContext = $context
    }
}

$result | ConvertTo-Json -Depth 5
exit 0
