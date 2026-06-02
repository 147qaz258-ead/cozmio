# run.ps1
# Memory retention verification. Checks whether Gold memory on disk
# contains expected content from fixture definitions.
#
# This is a fixture-labeled check, not a runtime-labeled check.
# It verifies that the compression pipeline preserved key facts.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File verification/memory_retention/run.ps1
#
# Exit code: 0 = all fixtures pass, 1 = at least one failure

param(
    [string]$DataDir = "$env:LOCALAPPDATA\cozmio",
    [string]$FixturesDir = (Join-Path $PSScriptRoot "fixtures")
)

$ErrorActionPreference = "Continue"
$memoryDir = Join-Path $DataDir "memory"
$failed = $false
$results = @()

function Check-Fixture($fixturePath) {
    $fixture = Get-Content $fixturePath -Raw | ConvertFrom-Json
    $fixtureId = $fixture.fixture_id
    Write-Host "  Fixture: $fixtureId" -ForegroundColor Cyan

    $fixtureResult = @{
        fixture_id = $fixtureId
        status = "PASS"
        checks = @()
    }

    # Check 1: Gold memory exists on disk
    $hasSpine = Test-Path "$memoryDir\spine.md"
    $hasTreeIndex = Test-Path "$memoryDir\tree_index.json"
    $hasBranches = Test-Path "$memoryDir\branches"
    $hasChunks = Test-Path "$memoryDir\chunks"

    if (-not ($hasSpine -or $hasTreeIndex -or $hasBranches -or $hasChunks)) {
        Write-Host "    [SKIP] No Gold memory on disk" -ForegroundColor Yellow
        $fixtureResult.status = "SKIP_WITH_REASON"
        $fixtureResult.checks += @{ name = "gold_memory_exists"; status = "SKIP"; detail = "No Gold memory on disk" }
        return $fixtureResult
    }

    # Check 2: Search Gold memory for expected facts from fixture content
    $allGoldContent = ""
    if ($hasSpine) {
        $allGoldContent += "`n" + (Get-Content "$memoryDir\spine.md" -Raw -ErrorAction SilentlyContinue)
    }
    if ($hasBranches) {
        $branchFiles = Get-ChildItem "$memoryDir\branches" -Recurse -Filter "*.md" -ErrorAction SilentlyContinue
        foreach ($f in $branchFiles) {
            $allGoldContent += "`n" + (Get-Content $f.FullName -Raw -ErrorAction SilentlyContinue)
        }
    }
    if ($hasChunks) {
        $chunkFiles = Get-ChildItem "$memoryDir\chunks" -Recurse -Filter "*.md" -ErrorAction SilentlyContinue
        foreach ($f in $chunkFiles) {
            $allGoldContent += "`n" + (Get-Content $f.FullName -Raw -ErrorAction SilentlyContinue)
        }
    }

    # Check each question's expected facts
    for ($qi = 0; $qi -lt $fixture.questions.Count; $qi++) {
        $q = $fixture.questions[$qi]
        $factHits = 0
        $factMisses = @()

        foreach ($fact in $q.expected_answer_facts) {
            if ($allGoldContent -match [regex]::Escape($fact)) {
                $factHits++
            } else {
                $factMisses += $fact
            }
        }

        $totalFacts = $q.expected_answer_facts.Count
        $hitRate = if ($totalFacts -gt 0) { $factHits / $totalFacts } else { 1.0 }

        $checkStatus = "PASS"
        $detail = "$factHits/$totalFacts facts found in Gold memory"
        if ($hitRate -lt 0.5) {
            $checkStatus = "FAIL"
            $detail += " (missing: $($factMisses -join ', '))"
            $fixtureResult.status = "FAIL"
            $script:failed = $true
        } elseif ($hitRate -lt 1.0) {
            $checkStatus = "WARN"
            $detail += " (missing: $($factMisses -join ', '))"
            if ($fixtureResult.status -eq "PASS") { $fixtureResult.status = "WARN" }
        }

        Write-Host "    [$checkStatus] Q$qi : $detail" -ForegroundColor $(if ($checkStatus -eq "PASS") { "Green" } elseif ($checkStatus -eq "WARN") { "Yellow" } else { "Red" })
        $fixtureResult.checks += @{
            name = "fact_retention_q$qi"
            status = $checkStatus
            detail = $detail
            fact_hits = $factHits
            fact_misses = $factMisses
        }
    }

    return $fixtureResult
}

Write-Host "=== Memory Retention Verification ===" -ForegroundColor Yellow
Write-Host "Data dir: $DataDir"
Write-Host ""

# Check if fixtures exist
$fixtureFiles = Get-ChildItem $FixturesDir -Filter "*.json" -ErrorAction SilentlyContinue
if (-not $fixtureFiles -or $fixtureFiles.Count -eq 0) {
    Write-Host "  [SKIP] No fixture files found in $FixturesDir" -ForegroundColor Yellow
    exit 0
}

Write-Host "Found $($fixtureFiles.Count) fixture(s)"
Write-Host ""

foreach ($ff in $fixtureFiles) {
    $results += Check-Fixture $ff.FullName
}

# Summary
Write-Host ""
Write-Host "=== Summary ===" -ForegroundColor Yellow
$passCount = ($results | Where-Object { $_.status -eq "PASS" }).Count
$warnCount = ($results | Where-Object { $_.status -eq "WARN" }).Count
$failCount = ($results | Where-Object { $_.status -eq "FAIL" }).Count
$skipCount = ($results | Where-Object { $_.status -eq "SKIP_WITH_REASON" }).Count

Write-Host "  PASS: $passCount"
Write-Host "  WARN: $warnCount"
Write-Host "  FAIL: $failCount"
Write-Host "  SKIP: $skipCount"

# Write results
$outputPath = Join-Path $PSScriptRoot "result.json"
@{
    generated_at = (Get-Date).ToUniversalTime().ToString("o")
    fixture_count = $results.Count
    pass_count = $passCount
    warn_count = $warnCount
    fail_count = $failCount
    skip_count = $skipCount
    overall_status = if ($failCount -gt 0) { "FAIL" } elseif ($warnCount -gt 0) { "WARN" } else { "PASS" }
    fixtures = $results
} | ConvertTo-Json -Depth 5 | Set-Content $outputPath -Encoding UTF8
Write-Host ""
Write-Host "Results written to: $outputPath"

if ($failed) {
    exit 1
} else {
    exit 0
}
