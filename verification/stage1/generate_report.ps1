# Stage 1 Verification Report Generator
#
# Generates verification/stage1/report.json with mechanical fields only.
# No semantic labels — just file existence, mtime, paths, counts.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/generate_report.ps1
#
# Output:
#   verification/stage1/report.json

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio"
)

$ErrorActionPreference = "Stop"

$report = @{
    data_dir = $DataDir
    generated_at = (Get-Date -Format "o")
    world_current_path = $null
    world_current_exists = $false
    world_current_mtime = $null
    world_session_files = @()
    context_spine_path = "$DataDir\memory\context_spine.md"
    context_spine_exists = $false
    context_spine_mtime = $null
    context_spine_size_bytes = 0
    compact_summary_files = @()
    daily_summary_files = @()
    profile_exists = (Test-Path "$DataDir\memory\profile.md")
    skill_files = @()
    tool_calls = @()
    final_answer_present = $false
}

# ---- World current.md ----
$currentPath = "$DataDir\world\current.md"
$report.world_current_path = $currentPath
if (Test-Path $currentPath) {
    $report.world_current_exists = $true
    $meta = Get-Item $currentPath
    $report.world_current_mtime = $meta.LastWriteTimeUtc.ToString("o")
}

# ---- World session files ----
$sessionsDir = "$DataDir\world\sessions"
if (Test-Path $sessionsDir) {
    $sessionFiles = Get-ChildItem -Path $sessionsDir -Filter "*.md" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 10 |
        ForEach-Object {
            @{
                path = $_.FullName
                mtime = $_.LastWriteTimeUtc.ToString("o")
                size_bytes = $_.Length
            }
        }
    $report.world_session_files = @($sessionFiles)
}

# ---- Context spine ----
if (Test-Path $report.context_spine_path) {
    $report.context_spine_exists = $true
    $meta = Get-Item $report.context_spine_path
    $report.context_spine_mtime = $meta.LastWriteTimeUtc.ToString("o")
    $report.context_spine_size_bytes = $meta.Length
}

# ---- Compact summaries ----
$compactDir = "$DataDir\memory\compact"
if (Test-Path $compactDir) {
    $compactFiles = Get-ChildItem -Path $compactDir -Recurse -Filter "*.summary.md" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending |
        ForEach-Object {
            @{
                path = $_.FullName
                mtime = $_.LastWriteTimeUtc.ToString("o")
                size_bytes = $_.Length
            }
        }
    $report.compact_summary_files = @($compactFiles)
}

# ---- Daily summaries ----
$dailyDir = "$DataDir\memory\daily"
if (Test-Path $dailyDir) {
    $dailyFiles = Get-ChildItem -Path $dailyDir -Filter "*.summary.md" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending |
        ForEach-Object {
            @{
                path = $_.FullName
                mtime = $_.LastWriteTimeUtc.ToString("o")
                size_bytes = $_.Length
            }
        }
    $report.daily_summary_files = @($dailyFiles)
}

# ---- Skills ----
$skillsDir = "$DataDir\memory\skills"
if (Test-Path $skillsDir) {
    $skillFiles = Get-ChildItem -Path $skillsDir -Filter "*.md" -ErrorAction SilentlyContinue |
        ForEach-Object {
            @{
                path = $_.FullName
                mtime = $_.LastWriteTimeUtc.ToString("o")
                size_bytes = $_.Length
            }
        }
    $report.skill_files = @($skillFiles)
}

# ---- Write report ----
$outputDir = "$PSScriptRoot"
$outputPath = "$outputDir\report.json"
$report | ConvertTo-Json -Depth 5 | Set-Content -Path $outputPath -Encoding UTF8

Write-Host "Report written to: $outputPath"
Write-Host "  world_current_exists: $($report.world_current_exists)"
Write-Host "  context_spine_exists: $($report.context_spine_exists)"
Write-Host "  context_spine_size_bytes: $($report.context_spine_size_bytes)"
Write-Host "  compact_summary_files: $($report.compact_summary_files.Count)"
Write-Host "  daily_summary_files: $($report.daily_summary_files.Count)"
Write-Host "  profile_exists: $($report.profile_exists)"
Write-Host "  skill_files: $($report.skill_files.Count)"
