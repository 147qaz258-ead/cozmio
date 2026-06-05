# RP-6: Verify raw world vector index has screen-memory range entries.
#
# Acceptance:
# - raw_world_vectors table exists in vector index
# - Has at least one row with source_ref starting with "screen_memory:"

$ErrorActionPreference = "Stop"
$outputDir = Join-Path $PSScriptRoot "world_runtime"
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$dataDir = "$env:LOCALAPPDATA\cozmio"
$indexPath = Join-Path $dataDir "memory\vector\index.sqlite"

$result = @{
    test = "verify_raw_world_vector_index"
    timestamp = (Get-Date).ToString("o")
    pass = $true
    checks = @()
}

function Add-Check($name, $passed, $detail) {
    $result.checks += @{
        name = $name
        passed = $passed
        detail = $detail
    }
    if (-not $passed) { $result.pass = $false }
}

if (Test-Path $indexPath) {
    # Check table exists using sqlite3 if available
    $sqlite3 = Get-Command sqlite3 -ErrorAction SilentlyContinue
    if ($sqlite3) {
        $tables = & sqlite3 $indexPath ".tables" 2>$null
        $hasTable = $tables -match "raw_world_vectors"
        Add-Check "raw_world_vectors_table_exists" $hasTable "tables: $tables"

        if ($hasTable) {
            $count = & sqlite3 $indexPath "SELECT COUNT(*) FROM raw_world_vectors;" 2>$null
            $hasRows = [int]$count -gt 0
            Add-Check "raw_world_vectors_has_rows" $hasRows "row_count=$count"

            if ($hasRows) {
                $hasSmRef = & sqlite3 $indexPath "SELECT COUNT(*) FROM raw_world_vectors WHERE source_ref LIKE 'screen_memory:%';" 2>$null
                $smRefsExist = [int]$hasSmRef -gt 0
                Add-Check "raw_world_vectors_has_screen_memory_refs" $smRefsExist "screen_memory_ref_count=$hasSmRef"
            }
        }
    } else {
        Add-Check "sqlite3_available" $false "sqlite3 not found in PATH; manual check required"
    }
} else {
    Add-Check "vector_index_exists" $false "File not found: $indexPath"
}

$result | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $outputDir "verify_raw_world_vector_index.json")
if ($result.pass) { exit 0 } else { exit 1 }
