# Static scan for the world_projector module + read/grep/glob tools.
#
# Plan: docs/superpowers/plans/2026-05-27-projection-bootstrap-now-md-plan.md RP-3 §3c
# Spec: docs/superpowers/specs/2026-05-27-event-projection-and-curated-notes-spec.md
#
# Asserts (all must hold; any failure exits 1):
# 1. The 4 module files exist under cozmio/src-tauri/src/world_projector/
# 2. main.rs has `mod world_projector;` AND a spawn call,
#    AND the spawn call is NOT inside a feature-gated block
# 3. project.rs does not import the model layer and does not contain
#    FORBIDDEN_FIELDS or v1 layout names (now.md / today.md / etc.)
#    in its STRUCTURAL output (frontmatter + section metadata) — this
#    file is the projector's source of truth for fact-only output
# 4. provider.rs registers the 3 new tools (read / grep / glob)
# 5. server.rs registers the 3 new HTTP routes
#
# Exit 0 on PASS, 1 on FAIL.

$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..')
$srcRoot = Join-Path $repo 'cozmio/src-tauri/src'
$failures = New-Object System.Collections.ArrayList

function Fail($msg) {
    [void]$failures.Add($msg)
    Write-Host "[FAIL] $msg"
}

# 1. Module files exist.
foreach ($f in @(
    'world_projector/mod.rs',
    'world_projector/paths.rs',
    'world_projector/project.rs',
    'world_projector/runner.rs'
)) {
    $p = Join-Path $srcRoot $f
    if (-not (Test-Path $p)) { Fail "missing $f" }
}

# 2. main.rs wiring.
$main = Get-Content (Join-Path $srcRoot 'main.rs') -Raw
if ($main -notmatch '(?m)^\s*mod world_projector;') {
    Fail "main.rs missing 'mod world_projector;'"
}
if ($main -notmatch 'spawn_world_projector_loop') {
    Fail "main.rs missing spawn_world_projector_loop call"
}
# The spawn call must NOT be inside a `#[cfg(feature = "...")]` block.
# Heuristic: look at the 5 lines preceding the spawn call; none of them
# may open a feature-gated block.
$lines = $main -split "`r?`n"
$spawnIdx = -1
for ($i = 0; $i -lt $lines.Length; $i++) {
    if ($lines[$i] -match 'spawn_world_projector_loop') { $spawnIdx = $i; break }
}
if ($spawnIdx -ge 0) {
    $window = $lines[[Math]::Max(0, $spawnIdx - 30)..$spawnIdx] -join "`n"
    if ($window -match '#\[cfg\(feature\s*=\s*"world_projector"') {
        Fail "spawn_world_projector_loop is inside a feature-gated block"
    }
}

# 3. project.rs cleanliness.
$projectRs = Get-Content (Join-Path $srcRoot 'world_projector/project.rs') -Raw

if ($projectRs -match 'use\s+crate::(recall_agent|model_client|model_call_coordinator|memory_curator)') {
    Fail "project.rs imports the model/curator layer (must stay pure)"
}

if ($projectRs -notmatch 'fn project_current_md') {
    Fail "project.rs missing 'fn project_current_md'"
}
if ($projectRs -notmatch 'fn project_day_md') {
    Fail "project.rs missing 'fn project_day_md'"
}

# Strip Rust comments (// ... and /* ... */) and string literals so the
# FORBIDDEN_FIELDS scan only flags structural code, not test docstrings
# or comparison constants. We use a simple line-strip for // and a
# minimal regex for /* */; full lexing is overkill for a heuristic.
$structural = $projectRs -split "`r?`n" |
    ForEach-Object { ($_ -replace '//.*$', '') } |
    Where-Object { $_ -notmatch '^\s*$' } |
    Out-String
$structural = $structural -replace '/\*[\s\S]*?\*/', ''

$forbiddenStrings = @(
    'is_oscillating',
    'just_arrived',
    'last_switch_direction',
    'task_stage',
    'user_intent',
    'workspace_hint',
    'urgency',
    'importance',
    'is_focused',
    'auto_remember_model_output',
    'current_activity',
    'user_focus_score',
    'task_summary',
    'context_brief',
    'what_user_is_doing'
)
foreach ($f in $forbiddenStrings) {
    # Must NOT appear as a literal string inside a String::push_str /
    # format! payload, but it may appear in test comparison constants
    # ("must NOT appear ..."). We scan the structural code only and
    # require zero matches.
    if ($structural -match [regex]::Escape($f)) {
        # Allow occurrences in #[cfg(test)] modules (test asserts the
        # absence of these fields). Locate the `#[cfg(test)]` line and
        # ignore matches that come after it.
        $testIdx = ($structural -as [string]).IndexOf('#[cfg(test)]')
        $matchIdx = ($structural -as [string]).IndexOf($f)
        if ($testIdx -lt 0 -or $matchIdx -lt $testIdx) {
            Fail "FORBIDDEN field '$f' appears in project.rs structural code"
        }
    }
}

# v1 layout names ('now.md', 'today.md', 'recent.md', 'important.md',
# 'windows/', 'segments/') must not appear in production output paths.
foreach ($v1 in @('now\.md', 'today\.md', 'recent\.md', 'important\.md')) {
    # Allow these strings inside test modules so the tests can assert
    # that production output never emits them. Match the same scoping
    # rule as above.
    if ($structural -match $v1) {
        $testIdx = ($structural -as [string]).IndexOf('#[cfg(test)]')
        $matchIdx = ($structural -as [string]).IndexOf(($v1 -replace '\\\.', '.'))
        if ($testIdx -lt 0 -or $matchIdx -lt $testIdx) {
            Fail "v1 layout name '$v1' appears in project.rs structural code"
        }
    }
}

# 4. provider.rs registers read/grep/glob tools.
$providerRs = Get-Content (Join-Path $srcRoot 'recall_agent/provider.rs') -Raw
if ($providerRs -notmatch '"name":\s*"read"') { Fail "provider.rs missing 'read' tool spec" }
if ($providerRs -notmatch '"name":\s*"grep"') { Fail "provider.rs missing 'grep' tool spec" }
if ($providerRs -notmatch '"name":\s*"glob"') { Fail "provider.rs missing 'glob' tool spec" }

# 5. server.rs registers the 3 new routes.
$serverRs = Get-Content (Join-Path $srcRoot 'agent_query_api/server.rs') -Raw
if ($serverRs -notmatch '/tools/read"') { Fail "server.rs missing /tools/read route" }
if ($serverRs -notmatch '/tools/grep"') { Fail "server.rs missing /tools/grep route" }
if ($serverRs -notmatch '/tools/glob"') { Fail "server.rs missing /tools/glob route" }

if ($failures.Count -gt 0) {
    Write-Host ""
    Write-Host "[scan_world_projector_current_and_day.ps1] FAIL: $($failures.Count) issue(s)"
    exit 1
}

Write-Host "[scan_world_projector_current_and_day.ps1] PASS"
exit 0
