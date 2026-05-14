$ErrorActionPreference = "SilentlyContinue"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$dirty = Test-Path (Join-Path $repoRoot ".claude/tmp/dirty.flag")
$verificationPath = Join-Path $repoRoot "verification/last_result.json"

# If not dirty, allow stop
if (-not $dirty) {
    exit 0
}

# If no verification file, block
if (-not (Test-Path $verificationPath)) {
    @{
        decision = "block"
        reason = "Code changed but verification/last_result.json does not exist. Run /verify-task and update flywheel files before stopping."
    } | ConvertTo-Json -Depth 5
    exit 0
}

$verificationRaw = Get-Content $verificationPath -Raw

# If contains [ERROR], block
if ($verificationRaw -match "\[ERROR\]") {
    @{
        decision = "block"
        reason = "Latest verification contains [ERROR]. Continue debugging or mark feature as failing with clear handoff before stopping."
    } | ConvertTo-Json -Depth 5
    exit 0
}

# If status is not pass, block
try {
    $verification = $verificationRaw | ConvertFrom-Json
    if ($verification.status -ne "pass") {
        @{
            decision = "block"
            reason = "Latest verification status is '$($verification.status)', not 'pass'. Update claude-progress.txt and feature_list.json with failing/partial state before stopping."
        } | ConvertTo-Json -Depth 5
        exit 0
    }
} catch {
    @{
        decision = "block"
        reason = "verification/last_result.json is not valid JSON. Fix verification record before stopping."
    } | ConvertTo-Json -Depth 5
    exit 0
}

# If no progress file, block
if (-not (Test-Path (Join-Path $repoRoot "claude-progress.txt"))) {
    @{
        decision = "block"
        reason = "claude-progress.txt is missing. Write a handoff before stopping."
    } | ConvertTo-Json -Depth 5
    exit 0
}

exit 0
