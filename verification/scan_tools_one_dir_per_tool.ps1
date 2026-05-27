# scan_tools_one_dir_per_tool.ps1 — RP-0 architecture verification.
# Asserts the read/grep/glob 一目录一工具 layout under
# cozmio/src-tauri/src/agent_query_api/tools/ is in place and the old
# single-file world_tools.rs is gone.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$tools = Join-Path $root 'cozmio/src-tauri/src/agent_query_api/tools'
$failed = $false

function Fail($msg) {
    Write-Host "FAIL: $msg" -ForegroundColor Red
    $script:failed = $true
}

# 1. three tool dirs each with mod.rs + prompt.rs + handler.rs
foreach ($name in @('read', 'grep', 'glob')) {
    foreach ($f in @('mod.rs', 'prompt.rs', 'handler.rs')) {
        $p = Join-Path $tools "$name/$f"
        if (-not (Test-Path $p)) { Fail "$p missing" }
    }
}

# 2. tools/mod.rs registers everything
$toolsMod = Get-Content (Join-Path $tools 'mod.rs') -Raw
foreach ($p in @('pub mod read', 'pub mod grep', 'pub mod glob', 'pub fn router')) {
    if ($toolsMod -notmatch [regex]::Escape($p)) { Fail "tools/mod.rs missing pattern: $p" }
}

# 3. old world_tools.rs deleted
$old = Join-Path $root 'cozmio/src-tauri/src/agent_query_api/world_tools.rs'
if (Test-Path $old) { Fail "world_tools.rs still exists - RP-0 not complete" }

# 4. provider.rs references new tools::*::prompt::SPEC
$prov = Get-Content (Join-Path $root 'cozmio/src-tauri/src/recall_agent/provider.rs') -Raw
foreach ($pat in @('tools::read::prompt', 'tools::grep::prompt', 'tools::glob::prompt')) {
    if ($prov -notmatch [regex]::Escape($pat)) { Fail "provider.rs missing reference: $pat" }
}

# 5. server.rs no longer defines world_*_handler functions (handlers moved)
$srv = Get-Content (Join-Path $root 'cozmio/src-tauri/src/agent_query_api/server.rs') -Raw
foreach ($pat in @('async fn world_read_handler', 'async fn world_grep_handler', 'async fn world_glob_handler')) {
    if ($srv -match [regex]::Escape($pat)) { Fail "server.rs still defines $pat - should be in tools/<name>/handler.rs" }
}

# 6. zero `world_tools::` references across src
$srcDir = Join-Path $root 'cozmio/src-tauri/src'
$matches = Get-ChildItem -Path $srcDir -Recurse -Include *.rs `
    | Select-String -Pattern 'world_tools::' -SimpleMatch
if ($matches) {
    Fail "still found references to world_tools::: $($matches.Count) hits"
    $matches | Select-Object -First 5 | ForEach-Object { Write-Host "  $_" }
}

if ($failed) { exit 1 }
Write-Host "PASS: 3 tool dirs (read/grep/glob) + provider rewired + server cleaned + zero world_tools refs" -ForegroundColor Green
exit 0
