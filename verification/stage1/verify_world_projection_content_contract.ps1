# Verifies that world projection files are useful model-facing content, not
# merely fresh files or unreadable indexes.

$ErrorActionPreference = "Stop"

$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = Join-Path $env:LOCALAPPDATA "cozmio"
$worldDir = Join-Path $dataDir "world"
$screenMemoryDir = Join-Path $dataDir "screen_memory"
$currentMd = Join-Path $worldDir "current.md"
$today = Get-Date -Format "yyyy-MM-dd"
$dayMd = Join-Path $worldDir "days\$today.md"
$dbPath = Join-Path $screenMemoryDir "screen_memory.db"
$healthPath = Join-Path $worldDir "projector_health.json"

$result = @{
    test = "verify_world_projection_content_contract"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
}

function Add-Check($name, $passed, $detail) {
    $result.checks += @{
        name = $name
        passed = [bool]$passed
        detail = $detail
    }
    if (-not $passed) {
        $result.pass = $false
    }
}

function Read-TextFile($path) {
    if (-not (Test-Path $path)) {
        return $null
    }
    return [System.IO.File]::ReadAllText($path, [System.Text.Encoding]::UTF8)
}

$forbiddenFields = @(
    "is_oscillating", "just_arrived", "last_switch_direction", "stuck",
    "task_stage", "user_intent", "workspace_hint", "urgency",
    "importance", "is_focused", "auto_remember_model_output"
)

function Test-ProjectionFile($label, $path, $projectionFn) {
    if (-not (Test-Path $path)) {
        Add-Check "${label}_exists" $false "File not found: $path"
        return
    }

    $content = Read-TextFile $path
    $length = if ($null -eq $content) { 0 } else { $content.Length }
    Add-Check "${label}_non_empty" ($null -ne $content -and $content.Trim().Length -gt 0) "Length: $length chars"

    Add-Check "${label}_projection_fn_matches_contract" `
        ($content -match "projection_fn:\s*$([regex]::Escape($projectionFn))") `
        "Expected projection_fn: $projectionFn"

    Add-Check "${label}_has_readable_ocr_block" `
        ($content -match '```ocr') `
        "Model-facing markdown must contain OCR text blocks readable by read/grep."

    Add-Check "${label}_has_frame_id" `
        ($content -match 'frame_id:\s*\S+') `
        "Projected facts must preserve frame provenance."

    Add-Check "${label}_has_window_title" `
        ($content -match 'window_title:\s*.+') `
        "Projected facts must preserve window title."

    Add-Check "${label}_has_process" `
        ($content -match 'process=') `
        "Projected facts must preserve process name."

    Add-Check "${label}_has_time_anchor" `
        ($content -match '\d{2}:\d{2}:\d{2}') `
        "Projected facts must preserve human-readable time anchors."

    $frameRefs = [regex]::Matches($content, 'screen_memory:frame:[A-Za-z0-9_-]+').Count
    $rangeRefs = [regex]::Matches($content, 'screen_memory:range:\d+:\d+').Count
    Add-Check "${label}_not_ref_only_projection" `
        (($frameRefs + $rangeRefs) -eq 0) `
        "Found frame refs: $frameRefs; range refs: $rangeRefs. Generic tools cannot dereference these as primary content."

    $foundForbidden = @()
    foreach ($field in $forbiddenFields) {
        if ($content -match [regex]::Escape($field)) {
            $foundForbidden += $field
        }
    }
    Add-Check "${label}_no_code_semantic_fields" `
        ($foundForbidden.Count -eq 0) `
        "Forbidden fields found: $($foundForbidden -join ', ')"
}

Test-ProjectionFile "current_md" $currentMd "project_current_md"
Test-ProjectionFile "day_md" $dayMd "project_day_md"

if (Test-Path $dbPath) {
    $dbItem = Get-Item $dbPath
    Add-Check "bronze_screen_memory_db_exists" $true "DB size: $($dbItem.Length) bytes"
    Add-Check "bronze_screen_memory_db_nontrivial" ($dbItem.Length -gt 1048576) "Expected > 1MB when screen memory has runtime data."
} else {
    Add-Check "bronze_screen_memory_db_exists" $false "File not found: $dbPath"
}

if (Test-Path $healthPath) {
    $healthItem = Get-Item $healthPath
    $ageSeconds = [math]::Round(((Get-Date) - $healthItem.LastWriteTime).TotalSeconds, 1)
    Add-Check "projector_health_fresh" ($ageSeconds -le 120) "projector_health.json age: $ageSeconds seconds"
} else {
    Add-Check "projector_health_exists" $false "File not found: $healthPath"
}

$result | ConvertTo-Json -Depth 6 | Set-Content -Path (Join-Path $outputDir "verify_world_projection_content_contract.json") -Encoding UTF8

if ($result.pass) {
    exit 0
}
exit 1
