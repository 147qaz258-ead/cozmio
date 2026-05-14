$ErrorActionPreference = "SilentlyContinue"

$inputJson = [Console]::In.ReadToEnd()
$inputObj = $null

try {
    $inputObj = $inputJson | ConvertFrom-Json
} catch {
    exit 0
}

$subject = $inputObj.task_subject

# For verification/implementation tasks, require verification file
if ($subject -match "verify|verification|implement|UI|review") {
    if (-not (Test-Path "verification/last_verification.json")) {
        Write-Error "Task cannot be marked completed because verification/last_verification.json is missing."
        exit 2
    }

    $raw = Get-Content "verification/last_verification.json" -Raw

    if ($raw -match "\[ERROR\]") {
        Write-Error "Task cannot be marked completed because latest verification contains [ERROR]."
        exit 2
    }
}

exit 0