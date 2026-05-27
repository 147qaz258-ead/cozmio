# Runtime (M3) verification for the world_projector materialized views.
#
# Plan: docs/superpowers/plans/2026-05-27-projection-bootstrap-now-md-plan.md RP-3 §3d
#
# Run AFTER `cargo run -p cozmio --bin cozmio` has been live for ≥30s.
# Asserts:
# 1. %LOCALAPPDATA%/cozmio/world/current.md exists with full frontmatter
#    + window_kind: sliding_30min + mtime within last 5 minutes
# 2. %LOCALAPPDATA%/cozmio/world/days/<today>.md exists with
#    window_kind: day:<today>
# 3. cozmio.log shows [world_projector] started + wrote current.md
#    + wrote days/...md
# 4. CLI `cozmio world current` returns 0 and matches the file byte-for-byte
#
# The model放权 trace check (chat panel asks a question, recall_traces
# JSONL contains a read/grep/glob call) is NOT scripted here — see the
# script comments at the bottom for the manual recipe.
#
# Exit 0 on PASS, 1 on FAIL.

$ErrorActionPreference = 'Stop'
$failures = New-Object System.Collections.ArrayList

function Fail($msg) {
    [void]$failures.Add($msg)
    Write-Host "[FAIL] $msg"
}

$cozmioRoot = Join-Path $env:LOCALAPPDATA 'cozmio'
$worldRoot = Join-Path $cozmioRoot 'world'
$current = Join-Path $worldRoot 'current.md'
$today = (Get-Date).ToString('yyyy-MM-dd')
$dayMd = Join-Path (Join-Path $worldRoot 'days') "$today.md"
$logFile = Join-Path $cozmioRoot 'cozmio.log'

# 1. current.md
if (-not (Test-Path $current)) {
    Fail "current.md not present at $current"
} else {
    $content = Get-Content $current -Raw
    foreach ($field in @(
        'generated_at:',
        'generated_by: world_projector',
        'projection_fn: project_current_md',
        'window_kind: sliding_30min',
        'event_log_hash:',
        'event_count:',
        'trust_level:',
        'provenance:'
    )) {
        if ($content -notmatch [regex]::Escape($field)) {
            Fail "current.md missing frontmatter field: $field"
        }
    }
    if ($content -match 'event_count:\s*(\d+)') {
        $ec = [int]$Matches[1]
        if ($ec -gt 0) {
            if ($content -notmatch '(?m)^## \d{2}:\d{2}:\d{2}') {
                Fail "current.md event_count=$ec but no '## HH:MM:SS' section header"
            }
        }
    } else {
        Fail "current.md event_count field missing or malformed"
    }
    $age = (Get-Date) - (Get-Item $current).LastWriteTime
    if ($age.TotalMinutes -gt 5) {
        Fail "current.md is stale (mtime $($age.TotalMinutes) min ago, expected <5)"
    }
}

# 2. days/<today>.md
if (-not (Test-Path $dayMd)) {
    Fail "days/$today.md not present at $dayMd"
} else {
    $dayContent = Get-Content $dayMd -Raw
    if ($dayContent -notmatch 'projection_fn: project_day_md') {
        Fail "days/$today.md missing projection_fn"
    }
    if ($dayContent -notmatch "window_kind:\s*day:$today") {
        Fail "days/$today.md missing window_kind: day:$today"
    }
}

# 3. cozmio.log markers
if (-not (Test-Path $logFile)) {
    Fail "cozmio.log not present at $logFile"
} else {
    $log = Get-Content $logFile -Raw
    if ($log -notmatch '\[world_projector\] started') {
        Fail "cozmio.log missing '[world_projector] started'"
    }
    if ($log -notmatch '\[world_projector\] wrote current\.md') {
        Fail "cozmio.log missing '[world_projector] wrote current.md'"
    }
    if ($log -notmatch '\[world_projector\] wrote days/') {
        Fail "cozmio.log missing '[world_projector] wrote days/...'"
    }
}

# 4. CLI byte-for-byte match.
$cozmioExe = (Get-Command cozmio -ErrorAction SilentlyContinue).Path
if (-not $cozmioExe) {
    # Fallback: look in target/release / target/debug.
    $repo = Resolve-Path (Join-Path $PSScriptRoot '..')
    foreach ($candidate in @(
        (Join-Path $repo 'cozmio/target/release/cozmio.exe'),
        (Join-Path $repo 'cozmio/target/debug/cozmio.exe')
    )) {
        if (Test-Path $candidate) { $cozmioExe = $candidate; break }
    }
}
if (-not $cozmioExe) {
    Fail "cozmio binary not found on PATH or in target/{release,debug}/"
} elseif (Test-Path $current) {
    $cliOut = & $cozmioExe world current 2>$null
    if ($LASTEXITCODE -ne 0) {
        Fail "'$cozmioExe world current' returned exit code $LASTEXITCODE"
    } else {
        $fileBytes = [System.IO.File]::ReadAllText($current)
        # Powershell collapses CRLF; normalize for comparison.
        $cliText = $cliOut -join "`n"
        if ($cliText.TrimEnd("`r", "`n") -ne $fileBytes.TrimEnd("`r", "`n")) {
            Fail "'cozmio world current' output does not match $current"
        }
    }
}

if ($failures.Count -gt 0) {
    Write-Host ""
    Write-Host "[m3_world_projector.ps1] FAIL: $($failures.Count) issue(s)"
    exit 1
}

Write-Host "[m3_world_projector.ps1] PASS"

# --- Manual recipe for the model放权 trace check ---
# 1. Open the chat panel and ask: "我刚才在做什么"
# 2. Wait for the model to respond.
# 3. Inspect the most recent recall_traces file:
#      $tracesDir = Join-Path $env:LOCALAPPDATA 'cozmio/recall_traces'
#      $latest = Get-ChildItem $tracesDir -File |
#          Sort-Object LastWriteTime -Descending |
#          Select-Object -First 1
#      Get-Content $latest.FullName -Raw |
#          Select-String -Pattern '"tool":\s*"(read|grep|glob|grep_screen|read_screen|grep_memory|read_memory)"'
# 4. Expect at least one match. The MVP only requires that any tool
#    fires; the new 3-tool surface gets activated for real in the
#    follow-up plan that rewrites system.md.
exit 0
