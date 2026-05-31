# Stage 1 Verification — Context Spine & Compression Bus
#
# Checks acceptance evidence from:
# docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify.ps1
#
# Exit code: 0 = all checks pass, 1 = failure

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio"
)

$ErrorActionPreference = "Stop"
$failed = $false

function Check($name, $condition, $detail) {
    if ($condition) {
        Write-Host "[PASS] $name" -ForegroundColor Green
    } else {
        Write-Host "[FAIL] $name : $detail" -ForegroundColor Red
        $script:failed = $true
    }
}

Write-Host "=== Stage 1 Verification ==="
Write-Host "Data dir: $DataDir"
Write-Host ""

# ---- 1. Context spine exists ----
$spinePath = "$DataDir\memory\context_spine.md"
$spineExists = Test-Path $spinePath
Check "context_spine_exists" $spineExists "context_spine.md not found at $spinePath"

if ($spineExists) {
    $spineMeta = Get-Item $spinePath
    $spineSize = $spineMeta.Length
    Check "context_spine_size_le_8kb" ($spineSize -le 8192) "spine is $spineSize bytes (max 8192)"

    $spineContent = Get-Content $spinePath -Raw
    Check "context_spine_has_source_paths" ($spineContent -match "~/.cozmio/") "spine must contain source paths"
    Check "context_spine_no_forbidden_fields" (
        -not ($spineContent -match "is_oscillating") -and
        -not ($spineContent -match "just_arrived") -and
        -not ($spineContent -match "task_stage") -and
        -not ($spineContent -match "user_intent")
    ) "spine must not contain FORBIDDEN fields"
}

# ---- 2. Context bundle loads spine ----
# (Verified by unit tests — see context_bundle.rs tests)

# ---- 3. Budget gate wired ----
# (Verified by compilation — context_budget_gate.rs exists and is used in session.rs)

# ---- 4. Compact summaries in correct location ----
$compactDir = "$DataDir\memory\compact"
if (Test-Path $compactDir) {
    $compactSummaries = Get-ChildItem -Path $compactDir -Recurse -Filter "*.summary.md" -ErrorAction SilentlyContinue
    foreach ($f in $compactSummaries) {
        $content = Get-Content $f.FullName -Raw
        Check "compact_summary_has_source_refs" ($content -match "source_refs:") "$($f.Name) missing source_refs"
        Check "compact_summary_has_session_id" ($content -match "session_id:") "$($f.Name) missing session_id"
    }
}

# ---- 5. Daily summaries in correct location ----
$dailyDir = "$DataDir\memory\daily"
if (Test-Path $dailyDir) {
    $dailySummaries = Get-ChildItem -Path $dailyDir -Filter "*.summary.md" -ErrorAction SilentlyContinue
    foreach ($f in $dailySummaries) {
        $content = Get-Content $f.FullName -Raw
        Check "daily_summary_has_source_refs" ($content -match "source_refs:") "$($f.Name) missing source_refs"
    }
}

# ---- 6. No forbidden fields in any memory file ----
$memoryDir = "$DataDir\memory"
if (Test-Path $memoryDir) {
    $forbidden = @("is_oscillating", "just_arrived", "last_switch_direction", "stuck", "task_stage", "user_intent", "workspace_hint", "urgency", "importance", "is_focused", "auto_remember_model_output")
    $mdFiles = Get-ChildItem -Path $memoryDir -Recurse -Filter "*.md" -ErrorAction SilentlyContinue
    foreach ($f in $mdFiles) {
        $content = Get-Content $f.FullName -Raw -ErrorAction SilentlyContinue
        if ($content) {
            foreach ($term in $forbidden) {
                Check "no_forbidden_$term_in_$($f.Name)" (-not ($content -match $term)) "found '$term' in $($f.FullName)"
            }
        }
    }
}

# ---- 7. Old memory_compaction directory not used for new writes ----
$oldDir = "$DataDir\memory_compaction"
if (Test-Path $oldDir) {
    $recentFiles = Get-ChildItem -Path $oldDir -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.LastWriteTime -gt (Get-Date).AddHours(-1) }
    Check "old_memory_compaction_no_recent_writes" ($null -eq $recentFiles -or $recentFiles.Count -eq 0) "recent writes to old memory_compaction directory"
}

Write-Host ""
if ($failed) {
    Write-Host "VERIFICATION FAILED" -ForegroundColor Red
    exit 1
} else {
    Write-Host "VERIFICATION PASSED" -ForegroundColor Green
    exit 0
}
