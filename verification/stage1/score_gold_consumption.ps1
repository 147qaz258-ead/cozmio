# score_gold_consumption.ps1
# Scores whether Gold memory was consumed before raw evidence in a Recall trace.
#
# Reads a trace JSONL file and checks mechanical facts:
# - which tools were called
# - which paths were read
# - whether memory/ paths appeared before world/ paths
# - whether final answer exists with source refs
#
# No semantic scoring by path name. Only checks path order and source availability.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/score_gold_consumption.ps1 -TracePath <path>
#
# Output: JSON to stdout with gold_consumption dimension.

param(
    [Parameter(Mandatory=$true)]
    [string]$TracePath,
    [string]$CaseId = "unknown",
    [switch]$AllowRawFallback
)

$ErrorActionPreference = "Continue"

if (-not (Test-Path $TracePath)) {
    @{
        case_id = $CaseId
        dimension = "gold_consumption"
        status = "SKIP_WITH_REASON"
        detail = "Trace file not found: $TracePath"
    } | ConvertTo-Json -Depth 3
    exit 0
}

$lines = Get-Content $TracePath -ErrorAction SilentlyContinue
if (-not $lines -or $lines.Count -eq 0) {
    @{
        case_id = $CaseId
        dimension = "gold_consumption"
        status = "SKIP_WITH_REASON"
        detail = "Trace file empty: $TracePath"
    } | ConvertTo-Json -Depth 3
    exit 0
}

# Parse events
$events = @()
foreach ($line in $lines) {
    try {
        $events += ($line | ConvertFrom-Json)
    } catch {}
}

# Extract tool calls with their arguments
$toolCalls = @()
foreach ($e in $events) {
    if ($e.type -eq "ToolCall" -or $e.ToolCall) {
        $tc = if ($e.ToolCall) { $e.ToolCall } else { $e }
        $toolCalls += @{
            tool = $tc.tool -or $tc.name -or ""
            args = $tc.args -or $tc.arguments -or @{}
            ts = $e.ts -or $e.timestamp -or ""
        }
    }
}

# Classify paths in tool arguments
$goldPaths = @()   # memory/spine.md, memory/tree_index.json, memory/branches/, memory/chunks/
$rawPaths = @()    # world/, screen_memory
$otherPaths = @()

foreach ($tc in $toolCalls) {
    $argsStr = if ($tc.args -is [string]) { $tc.args } else { ($tc.args | ConvertTo-Json -Compress) }
    if (-not $argsStr) { continue }

    # Check for Gold memory paths
    if ($argsStr -match "memory[/\\]spine\.md" -or
        $argsStr -match "memory[/\\]tree_index" -or
        $argsStr -match "memory[/\\]branches[/\\]" -or
        $argsStr -match "memory[/\\]chunks[/\\]") {
        $goldPaths += $tc
    }

    # Check for raw world paths
    if ($argsStr -match "world[/\\]" -or
        $argsStr -match "screen_memory" -or
        $argsStr -match "read_screen" -or
        $argsStr -match "grep_screen") {
        $rawPaths += $tc
    }
}

# Check final answer
$finalAnswer = $null
foreach ($e in $events) {
    if ($e.type -eq "RunEnd" -or $e.RunEnd) {
        $finalAnswer = if ($e.RunEnd) { $e.RunEnd.content } else { $e.content }
    }
    if ($e.type -eq "AgentResponse" -or $e.AgentResponse) {
        $finalAnswer = if ($e.AgentResponse) { $e.AgentResponse.content } else { $e.content }
    }
}

$hasFinalAnswer = $null -ne $finalAnswer -and $finalAnswer.Length -gt 0
$hasSourceRefs = $false
if ($finalAnswer) {
    $hasSourceRefs = $finalAnswer -match '\[frame_id:' -or $finalAnswer -match '\[segment_id:'
}

# Score
$issues = @()

# Rule 1: If Gold paths were read, they must appear before raw paths
if ($goldPaths.Count -gt 0 -and $rawPaths.Count -gt 0) {
    $lastGoldIdx = -1
    $firstRawIdx = 999
    for ($i = 0; $i -lt $toolCalls.Count; $i++) {
        $argsStr = if ($toolCalls[$i].args -is [string]) { $toolCalls[$i].args } else { ($toolCalls[$i].args | ConvertTo-Json -Compress) }
        if ($argsStr -match "memory[/\\]") { $lastGoldIdx = $i }
        if ($argsStr -match "world[/\\]" -and $firstRawIdx -eq 999) { $firstRawIdx = $i }
    }
    if ($firstRawIdx -lt $lastGoldIdx) {
        $issues += "Raw world/ path appeared before Gold memory/ path"
    }
}

# Rule 2: If Gold memory exists but was not read, that's a warning
$goldMemoryDir = "$env:LOCALAPPDATA\cozmio\memory"
$hasGoldMemory = (Test-Path "$goldMemoryDir\spine.md") -or
                 (Test-Path "$goldMemoryDir\tree_index.json") -or
                 (Test-Path "$goldMemoryDir\branches") -or
                 (Test-Path "$goldMemoryDir\chunks")

if ($hasGoldMemory -and $goldPaths.Count -eq 0 -and -not $AllowRawFallback) {
    $issues += "Gold memory exists but was not read by agent"
}

# Rule 3: Final answer must exist
if (-not $hasFinalAnswer) {
    $issues += "No final answer found in trace"
}

# Rule 4: Source refs in answer (warn, not fail)
$hasSourceRefWarning = $false
if ($hasFinalAnswer -and -not $hasSourceRefs) {
    $hasSourceRefWarning = $true
}

# Determine status
$status = "PASS"
$detail = "Gold consumption check passed"

if ($issues.Count -gt 0) {
    $status = "FAIL"
    $detail = $issues -join "; "
} elseif ($hasSourceRefWarning) {
    $status = "WARN"
    $detail = "Final answer lacks source refs"
}

# Output
@{
    case_id = $CaseId
    dimension = "gold_consumption"
    status = $status
    detail = $detail
    facts = @{
        tool_call_count = $toolCalls.Count
        gold_path_count = $goldPaths.Count
        raw_path_count = $rawPaths.Count
        has_final_answer = $hasFinalAnswer
        has_source_refs = $hasSourceRefs
        has_gold_memory_on_disk = $hasGoldMemory
        allow_raw_fallback = $AllowRawFallback.IsPresent
        issues = $issues
    }
} | ConvertTo-Json -Depth 5
