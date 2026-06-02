# verify_bounded_world_compression_loop.ps1
# Verifies that bounded world compression produces Gold memory from oversized buffers.
#
# Expected evidence:
# - %LOCALAPPDATA%\cozmio\memory\packets\cursors\*.json exists
# - %LOCALAPPDATA%\cozmio\memory\chunks\YYYY-MM-DD\*.md exists
# - %LOCALAPPDATA%\cozmio\memory\branches\source\*.md exists
# - %LOCALAPPDATA%\cozmio\memory\tree_index.json exists
# - %LOCALAPPDATA%\cozmio\memory\runs\digestion\YYYY-MM-DD\*.json exists
# - Every new chunk <= 1500 estimated tokens
# - Every branch <= 2200 estimated tokens
# - spine.md <= 1500 estimated tokens
# - cozmio.log contains [world_compression] lines

$ErrorActionPreference = "Continue"
$dataDir = "$env:LOCALAPPDATA\cozmio"
$memoryDir = "$dataDir\memory"
$logFile = "$dataDir\cozmio.log"
$today = Get-Date -Format "yyyy-MM-dd"

$checks = @()
$pass = $true

function Estimate-Tokens($text) {
    return [math]::Ceiling($text.Length / 3.5)
}

function Add-Check($name, $result, $detail) {
    $script:checks += @{ name = $name; result = $result; detail = $detail }
    if (-not $result) { $script:pass = $false }
}

# 1. Cursors directory exists
$cursorsDir = "$memoryDir\packets\cursors"
$cursorsExist = Test-Path $cursorsDir
Add-Check "cursors_dir_exists" $cursorsExist $cursorsDir
if ($cursorsExist) {
    $cursorFiles = Get-ChildItem "$cursorsDir\*.json" -ErrorAction SilentlyContinue
    Add-Check "cursor_files_exist" ($null -ne $cursorFiles -and $cursorFiles.Count -gt 0) "Found $($cursorFiles.Count) cursor files"
}

# 2. Chunks directory has files
$chunksDir = "$memoryDir\chunks"
$chunksExist = Test-Path $chunksDir
Add-Check "chunks_dir_exists" $chunksExist $chunksDir
if ($chunksExist) {
    $chunkFiles = Get-ChildItem "$chunksDir\*.md" -ErrorAction SilentlyContinue
    Add-Check "chunk_files_exist" ($null -ne $chunkFiles -and $chunkFiles.Count -gt 0) "Found $($chunkFiles.Count) chunk files"

    # Check chunk sizes
    if ($chunkFiles) {
        foreach ($f in $chunkFiles) {
            $content = Get-Content $f.FullName -Raw
            $tokens = Estimate-Tokens $content
            if ($tokens -gt 1500) {
                Add-Check "chunk_under_cap_$($f.Name)" $false "Chunk $($f.Name) has ~$tokens tokens (max 1500)"
            }
        }
    }
}

# 3. Source branches exist
$sourceBranchesDir = "$memoryDir\branches\source"
$sourceBranchesExist = Test-Path $sourceBranchesDir
Add-Check "source_branches_dir_exists" $sourceBranchesExist $sourceBranchesDir
if ($sourceBranchesExist) {
    $branchFiles = Get-ChildItem "$sourceBranchesDir\*.md" -ErrorAction SilentlyContinue
    Add-Check "source_branch_files_exist" ($null -ne $branchFiles -and $branchFiles.Count -gt 0) "Found $($branchFiles.Count) source branch files"

    # Check branch sizes
    if ($branchFiles) {
        foreach ($f in $branchFiles) {
            $content = Get-Content $f.FullName -Raw
            $tokens = Estimate-Tokens $content
            if ($tokens -gt 2200) {
                Add-Check "branch_under_cap_$($f.Name)" $false "Branch $($f.Name) has ~$tokens tokens (max 2200)"
            }
        }
    }
}

# 4. Tree index exists
$treeIndex = "$memoryDir\tree_index.json"
$treeExists = Test-Path $treeIndex
Add-Check "tree_index_exists" $treeExists $treeIndex
if ($treeExists) {
    $mtime = (Get-Item $treeIndex).LastWriteTime
    $age = (Get-Date) - $mtime
    Add-Check "tree_index_fresh" ($age.TotalHours -lt 24) "Last modified: $mtime"
}

# 5. Spine exists and within limits
$spinePath = "$memoryDir\spine.md"
$spineExists = Test-Path $spinePath
Add-Check "spine_exists" $spineExists $spinePath
if ($spineExists) {
    $spineContent = Get-Content $spinePath -Raw
    $spineTokens = Estimate-Tokens $spineContent
    Add-Check "spine_under_cap" ($spineTokens -le 1500) "Spine has ~$spineTokens tokens (max 1500)"
}

# 6. Run records exist
$runsDir = "$memoryDir\runs\digestion"
$runsExist = Test-Path $runsDir
Add-Check "digestion_runs_dir_exists" $runsExist $runsDir
if ($runsExist) {
    $runFiles = Get-ChildItem "$runsDir\*\*.json" -ErrorAction SilentlyContinue
    Add-Check "run_records_exist" ($null -ne $runFiles -and $runFiles.Count -gt 0) "Found $($runFiles.Count) run records"
}

# 7. Log evidence
if (Test-Path $logFile) {
    $logContent = Get-Content $logFile -Tail 5000 -ErrorAction SilentlyContinue
    $hasSliceReady = $logContent -match '\[world_compression\] slice_ready'
    $hasChunkWritten = $logContent -match '\[world_compression\] chunk_written'
    $hasBranchRewritten = $logContent -match '\[world_compression\] branch_rewritten'
    $hasTreeIndex = $logContent -match '\[world_compression\] tree_index_written'
    $hasCursorAdvanced = $logContent -match '\[world_compression\] buffer_cursor_advanced'

    Add-Check "log_slice_ready" $hasSliceReady "cozmio.log contains [world_compression] slice_ready"
    Add-Check "log_chunk_written" $hasChunkWritten "cozmio.log contains [world_compression] chunk_written"
    Add-Check "log_branch_rewritten" $hasBranchRewritten "cozmio.log contains [world_compression] branch_rewritten"
    Add-Check "log_tree_index_written" $hasTreeIndex "cozmio.log contains [world_compression] tree_index_written"
    Add-Check "log_buffer_cursor_advanced" $hasCursorAdvanced "cozmio.log contains [world_compression] buffer_cursor_advanced"
} else {
    Add-Check "log_file_exists" $false "cozmio.log not found at $logFile"
}

# Output
Write-Host "`n=== Bounded World Compression Loop Verification ==="
Write-Host "Data dir: $dataDir"
Write-Host ""
foreach ($c in $checks) {
    $icon = if ($c.result) { "PASS" } else { "FAIL" }
    Write-Host "[$icon] $($c.name): $($c.detail)"
}
Write-Host ""
if ($pass) {
    Write-Host "Overall: PASS"
    exit 0
} else {
    Write-Host "Overall: FAIL"
    exit 1
}
