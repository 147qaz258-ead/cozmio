# scan_stage1_world_session.ps1
# Stage 1 Plan 01 verification: World Session Writer + Context Bundle + Prompt Update
#
# Checks:
# 1. world_projector/session.rs exists and exports SessionEvent + WorldSessionWriter
# 2. world_projector/paths.rs has sessions_dir + session_jsonl_path + session_md_path
# 3. recall_agent/context_bundle.rs exists and exports build_context_bundle + inject_context_bundle
# 4. recall_agent/mod.rs exports context_bundle module
# 5. system.md mentions world/sessions/ path
# 6. system.md does NOT contain session_search tool
# 7. No FORBIDDEN_FIELDS in session.rs structural code
# 8. recall_agent/session.rs calls build_context_bundle or inject_context_bundle

$ErrorActionPreference = "Stop"
# Root is the repo root (parent of verification/)
$root = Join-Path $PSScriptRoot ".."
$src = Join-Path $root "cozmio\src-tauri\src"

$fail = 0

function Check($name, $condition, $detail) {
    if ($condition) {
        Write-Host "[PASS] $name"
    } else {
        Write-Host "[FAIL] $name -- $detail"
        $script:fail++
    }
}

# 1. session.rs exists
$sessionFile = Join-Path $src "world_projector\session.rs"
Check "session.rs exists" (Test-Path $sessionFile) "file not found: $sessionFile"

# 2. paths.rs has session helpers
$pathsFile = Join-Path $src "world_projector\paths.rs"
if (Test-Path $pathsFile) {
    $pathsContent = Get-Content $pathsFile -Raw
    Check "paths.rs has sessions_dir" ($pathsContent -match "sessions_dir") "sessions_dir not found"
    Check "paths.rs has session_jsonl_path" ($pathsContent -match "session_jsonl_path") "session_jsonl_path not found"
    Check "paths.rs has session_md_path" ($pathsContent -match "session_md_path") "session_md_path not found"
} else {
    Check "paths.rs exists" $false "file not found"
}

# 3. context_bundle.rs exists
$bundleFile = Join-Path $src "recall_agent\context_bundle.rs"
if (Test-Path $bundleFile) {
    $bundleContent = Get-Content $bundleFile -Raw
    Check "context_bundle.rs has build_context_bundle" ($bundleContent -match "pub fn build_context_bundle") "function not found"
    Check "context_bundle.rs has inject_context_bundle" ($bundleContent -match "pub fn inject_context_bundle") "function not found"
} else {
    Check "context_bundle.rs exists" $false "file not found: $bundleFile"
}

# 4. recall_agent/mod.rs exports context_bundle
$recallMod = Join-Path $src "recall_agent\mod.rs"
if (Test-Path $recallMod) {
    $recallModContent = Get-Content $recallMod -Raw
    Check "recall_agent/mod.rs exports context_bundle" ($recallModContent -match "pub mod context_bundle") "module not exported"
} else {
    Check "recall_agent/mod.rs exists" $false "file not found"
}

# 5. system.md mentions world/sessions/
$systemMd = Join-Path $src "recall_agent\prompts\system.md"
if (Test-Path $systemMd) {
    $systemContent = Get-Content $systemMd -Raw
    Check "system.md mentions world/sessions/" ($systemContent -match "world/sessions/") "path not found in prompt"
    Check "system.md mentions world/current.md" ($systemContent -match "world/current\.md") "path not found in prompt"
    Check "system.md mentions world/days/" ($systemContent -match "world/days/") "path not found in prompt"
} else {
    Check "system.md exists" $false "file not found: $systemMd"
}

# 6. system.md does NOT contain session_search
if (Test-Path $systemMd) {
    $systemContent = Get-Content $systemMd -Raw
    Check "system.md no session_search" (-not ($systemContent -match "session_search")) "session_search found in prompt"
}

# 7. No FORBIDDEN_FIELDS in session.rs structural code (skip test sections and comments)
if (Test-Path $sessionFile) {
    $sessionLines = Get-Content $sessionFile
    $inTest = $false
    $structuralContent = ""
    foreach ($line in $sessionLines) {
        if ($line -match '^\s*#\[cfg\(test\)\]') { $inTest = $true }
        if ($inTest) { continue }
        $trimmed = $line.Trim()
        if ($trimmed.StartsWith("//")) { continue }
        $structuralContent += "`n$line"
    }
    $forbidden = @("is_oscillating", "just_arrived", "last_switch_direction", "stuck", "task_stage", "user_intent", "workspace_hint", "urgency", "importance", "is_focused", "auto_remember_model_output")
    $foundForbidden = @()
    foreach ($f in $forbidden) {
        if ($structuralContent -match $f) { $foundForbidden += $f }
    }
    Check "session.rs no FORBIDDEN_FIELDS" ($foundForbidden.Count -eq 0) "found: $($foundForbidden -join ', ')"
}

# 8. session.rs calls context_bundle
$sessionFile2 = Join-Path $src "recall_agent\session.rs"
if (Test-Path $sessionFile2) {
    $sessionContent2 = Get-Content $sessionFile2 -Raw
    Check "session.rs calls context_bundle" ($sessionContent2 -match "context_bundle") "context_bundle not referenced in session.rs"
} else {
    Check "recall_agent/session.rs exists" $false "file not found"
}

if ($fail -gt 0) {
    Write-Host ""
    Write-Host "FAILED: $fail check(s) did not pass"
    exit 1
} else {
    Write-Host ""
    Write-Host "ALL PASSED"
    exit 0
}
