# verify_world_liveness.ps1
# Checks freshness of fact_stream, screen_memory, world/current.md, world/days, world/sessions.
# Outputs JSON report to verification/stage1/world_liveness_report.json.
#
# Plan: docs/superpowers/plans/2026-06-01-stage1-09-inhabited-world-and-memory-consumption-plan.md RP-1

param(
    [int]$FreshThresholdSeconds = 120,
    [int]$ScreenMemoryFreshThresholdSeconds = 600
)

$ErrorActionPreference = "Stop"

$dataDir = "$env:LOCALAPPDATA\cozmio"
$verificationDir = Join-Path $PSScriptRoot ".."
$reportPath = Join-Path $PSScriptRoot "world_liveness_report.json"

$today = Get-Date -Format "yyyy-MM-dd"

# --- fact_stream ---
$factStreamPath = Join-Path $dataDir "fact_stream\$today\snapshots.jsonl"
$factStreamFresh = $false
$factStreamMtime = $null
if (Test-Path $factStreamPath) {
    $mtime = (Get-Item $factStreamPath).LastWriteTime
    $factStreamMtime = $mtime.ToString("o")
    $age = (Get-Date) - $mtime
    $factStreamFresh = $age.TotalSeconds -lt $FreshThresholdSeconds
}

# --- screen_memory ---
$smDbPath = Join-Path $dataDir "screen_memory\screen_memory.db"
$smFresh = $false
$smMtime = $null
if (Test-Path $smDbPath) {
    $mtime = (Get-Item $smDbPath).LastWriteTime
    $smMtime = $mtime.ToString("o")
    $age = (Get-Date) - $mtime
    $smFresh = $age.TotalSeconds -lt $ScreenMemoryFreshThresholdSeconds
}

# --- world/current.md ---
$currentPath = Join-Path $dataDir "world\current.md"
$currentFresh = $false
$currentMtime = $null
$currentGeneratedAt = $null
if (Test-Path $currentPath) {
    $mtime = (Get-Item $currentPath).LastWriteTime
    $currentMtime = $mtime.ToString("o")
    $age = (Get-Date) - $mtime
    $currentFresh = $age.TotalSeconds -lt $FreshThresholdSeconds

    # Parse generated_at from frontmatter
    $content = Get-Content $currentPath -TotalCount 20 -ErrorAction SilentlyContinue
    foreach ($line in $content) {
        if ($line -match '^generated_at:\s*(.+)$') {
            $currentGeneratedAt = $Matches[1].Trim()
            break
        }
    }
}

# --- world/days/<today>.md ---
$dayPath = Join-Path $dataDir "world\days\$today.md"
$dayFresh = $false
$dayMtime = $null
if (Test-Path $dayPath) {
    $mtime = (Get-Item $dayPath).LastWriteTime
    $dayMtime = $mtime.ToString("o")
    $age = (Get-Date) - $mtime
    $dayFresh = $age.TotalSeconds -lt $FreshThresholdSeconds
}

# --- world/sessions (latest) ---
$sessionsDir = Join-Path $dataDir "world\sessions"
$sessionFresh = $false
$sessionMtime = $null
$sessionPath = $null
if (Test-Path $sessionsDir) {
    $latestSession = Get-ChildItem $sessionsDir -Filter "*.md" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($latestSession) {
        $sessionPath = $latestSession.FullName
        $mtime = $latestSession.LastWriteTime
        $sessionMtime = $mtime.ToString("o")
        $age = (Get-Date) - $mtime
        $sessionFresh = $age.TotalSeconds -lt $FreshThresholdSeconds
    }
}

# --- Diagnosis ---
$diagnosis = "unknown"
if ($factStreamFresh -and $smFresh -and (-not $currentFresh)) {
    $diagnosis = "sources_fresh_world_stale"
} elseif ($factStreamFresh -and $smFresh -and $currentFresh) {
    $diagnosis = "all_fresh"
} elseif (-not $factStreamFresh -and -not $smFresh) {
    $diagnosis = "sources_stale"
} elseif ($currentFresh) {
    $diagnosis = "world_fresh_sources_mixed"
} else {
    $diagnosis = "mixed"
}

# --- Report ---
$report = @{
    fact_stream_fresh            = $factStreamFresh
    fact_stream_mtime            = $factStreamMtime
    screen_memory_fresh          = $smFresh
    screen_memory_mtime          = $smMtime
    world_current_fresh          = $currentFresh
    world_current_mtime          = $currentMtime
    world_current_generated_at   = $currentGeneratedAt
    world_day_fresh              = $dayFresh
    world_day_mtime              = $dayMtime
    world_session_fresh          = $sessionFresh
    world_session_mtime          = $sessionMtime
    diagnosis                    = $diagnosis
    check_timestamp              = (Get-Date).ToString("o")
    fresh_threshold_seconds      = $FreshThresholdSeconds
}

$json = $report | ConvertTo-Json -Depth 3
$json | Set-Content $reportPath -Encoding UTF8

Write-Output "World liveness report written to: $reportPath"
Write-Output $json

# Exit code: 0 = all fresh, 1 = some stale
if ($diagnosis -eq "all_fresh") {
    exit 0
} else {
    exit 1
}
