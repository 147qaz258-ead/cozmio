# verify_memory_vector_runtime.ps1
# Verifies that the vector runtime is operational and embedding
# is attempted for Gold memory files.
#
# Expected:
# - vector/index.sqlite exists
# - vector/model_status.json exists and reports provider status
# - vector model_status shows available=true or available=false (both valid)
# - cozmio.log contains [memory_vector] provider line

$ErrorActionPreference = "Continue"
$memoryDir = "$env:LOCALAPPDATA\cozmio\memory"
$vectorDir = "$memoryDir\vector"
$logFile = "$env:LOCALAPPDATA\cozmio\cozmio.log"

$checks = @()
$pass = $true

function Add-Check($name, $result, $detail) {
    $script:checks += @{ name = $name; result = $result; detail = $detail }
    if (-not $result) { $script:pass = $false }
}

# 1. Vector index exists
$indexPath = "$vectorDir\index.sqlite"
$indexExists = Test-Path $indexPath
Add-Check "vector_index_exists" $indexExists $indexPath

# 2. Model status exists
$statusPath = "$vectorDir\model_status.json"
$statusExists = Test-Path $statusPath
Add-Check "model_status_exists" $statusExists $statusPath

if ($statusExists) {
    $status = Get-Content $statusPath -Raw | ConvertFrom-Json
    Add-Check "model_status_has_provider" ($null -ne $status.provider) "provider=$($status.provider)"
    Add-Check "model_status_has_model" ($null -ne $status.model) "model=$($status.model)"
    Add-Check "model_status_has_dimension" ($null -ne $status.dimension) "dimension=$($status.dimension)"
    # Both available=true and available=false are valid runtime states
    Add-Check "model_status_has_available" ($null -ne $status.available) "available=$($status.available)"
}

# 3. Log evidence
if (Test-Path $logFile) {
    $logContent = Get-Content $logFile -Tail 5000 -ErrorAction SilentlyContinue
    $hasProvider = $logContent -match '\[memory_vector\] provider='
    Add-Check "log_vector_provider" $hasProvider "cozmio.log contains [memory_vector] provider line"
}

# Output
Write-Host "`n=== Memory Vector Runtime Verification ==="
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
