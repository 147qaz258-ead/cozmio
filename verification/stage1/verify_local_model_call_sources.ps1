# verify_local_model_call_sources.ps1
# RP-7: Static scan for local Ollama model call sources.
#
# Scans the Rust source for direct /api/chat and /api/generate calls
# that bypass the model_call_coordinator. Any such call must be
# explicitly documented as non-local/cloud-only.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_local_model_call_sources.ps1

$ErrorActionPreference = "Continue"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$srcDir = Join-Path $repoRoot "cozmio\src-tauri\src"
$resultDir = Join-Path $repoRoot "verification\stage1\runtime_resource"
$resultPath = Join-Path $resultDir "local_model_call_sources.json"

if (-not (Test-Path $resultDir)) {
    New-Item -ItemType Directory -Path $resultDir -Force | Out-Null
}

$result = @{
    timestamp = (Get-Date -Format "yyyy-MM-ddTHH:mm:ss.fff")
    scan_results = @()
    violations = @()
    overall = "UNKNOWN"
}

# Known local Ollama endpoints
$localEndpoints = @("/api/chat", "/api/generate")

# Scan for direct HTTP calls to local Ollama
Write-Host "Scanning for local model call sites..." -ForegroundColor Cyan

$rustFiles = Get-ChildItem -Path $srcDir -Filter "*.rs" -Recurse
foreach ($file in $rustFiles) {
    $content = Get-Content $file.FullName -Raw -ErrorAction SilentlyContinue
    if (-not $content) { continue }

    foreach ($endpoint in $localEndpoints) {
        $pattern = [regex]::Escape($endpoint)
        $matches = [regex]::Matches($content, ".*$pattern.*")
        foreach ($match in $matches) {
            $lineNum = ($content.Substring(0, $match.Index) -split "`n").Count
            $lineText = $match.Value.Trim()

            # Skip if it's in a comment
            if ($lineText -match "^\s*//" -or $lineText -match "^\s*\*") { continue }

            # Check if coordinator is used nearby (within 20 lines)
            $startLine = [Math]::Max(0, $lineNum - 20)
            $endLine = [Math]::Min($content.Split("`n").Count, $lineNum + 20)
            $nearbyContent = ($content.Split("`n")[$startLine..$endLine]) -join "`n"
            $usesCoordinator = $nearbyContent -match "model_call_coordinator|coordinator\.acquire|classify_request_source"

            $relativePath = $file.FullName.Replace($srcDir, "").TrimStart("\")

            $entry = @{
                file = $relativePath
                line = $lineNum
                endpoint = $endpoint
                uses_coordinator = $usesCoordinator
                code = $lineText.Substring(0, [Math]::Min($lineText.Length, 120))
            }

            $result.scan_results += $entry

            if (-not $usesCoordinator) {
                $result.violations += $entry
                Write-Host "[WARN] Direct $endpoint without coordinator: $relativePath`:$lineNum" -ForegroundColor Yellow
            }
        }
    }
}

# Check source classification coverage
Write-Host "`nChecking source classification coverage..." -ForegroundColor Cyan
$classifyFile = Join-Path $srcDir "model_call_coordinator.rs"
if (Test-Path $classifyFile) {
    $classifyContent = Get-Content $classifyFile -Raw
    $knownSources = [regex]::Matches($classifyContent, '"(\w+)"\s*=>\s*ModelRequestClass') | ForEach-Object { $_.Groups[1].Value }
    $result.known_sources = $knownSources
    Write-Host "Known sources: $($knownSources -join ', ')" -ForegroundColor Cyan
}

# Overall
if ($result.violations.Count -gt 0) {
    $result.overall = "FAIL"
    Write-Host "`n[FAIL] $($result.violations.Count) direct model calls without coordinator" -ForegroundColor Red
} else {
    $result.overall = "PASS"
    Write-Host "`n[PASS] All local model calls use coordinator" -ForegroundColor Green
}

$result | ConvertTo-Json -Depth 10 | Set-Content -Path $resultPath -Encoding UTF8
Write-Host "Result: $($result.overall) -> $resultPath" -ForegroundColor Cyan
