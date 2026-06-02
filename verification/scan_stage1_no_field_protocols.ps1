# CI scan: prevent Stage 1 business-field protocols from entering mainline implementation.
#
# Stage 1 must stay Claude-Code-style:
# - generic read/grep/glob/write/agent tools
# - Markdown/JSONL world, memory, skill, and transcript files
# - message-stream UI rendering
#
# It must NOT introduce business schemas or tools such as recap_card,
# page_anchor, flow_candidate, skill_draft, session_search, or skill_search.
#
# Usage:
#   pwsh -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1

param(
    [string]$RepoRoot = (Join-Path $PSScriptRoot "..")
)

$ErrorActionPreference = "Stop"
$repo = (Resolve-Path -LiteralPath $RepoRoot).Path
$srcRoot = Join-Path $repo "cozmio\src-tauri\src"
$plansRoot = Join-Path $repo "docs\superpowers\plans"

if (-not (Test-Path -LiteralPath $srcRoot)) {
    Write-Host "[scan_stage1_no_field_protocols] src root not found: $srcRoot" -ForegroundColor Red
    exit 1
}

$violations = 0

$blocked = @(
    @{ Pattern = '\brecap_card\b|\bRecapCard\b'; Rule = 'STAGE1-FIELD-01'; Desc = 'recap_card/RecapCard field protocol is not allowed' },
    @{ Pattern = '\bpage_anchor\b|\bPageAnchor\b'; Rule = 'STAGE1-FIELD-02'; Desc = 'page_anchor/PageAnchor field protocol is not allowed' },
    @{ Pattern = '\bflow_candidate\b|\bFlowCandidate\b'; Rule = 'STAGE1-FIELD-03'; Desc = 'flow_candidate/FlowCandidate field protocol is not allowed' },
    @{ Pattern = '\bskill_draft\b|\bSkillDraft\b'; Rule = 'STAGE1-FIELD-04'; Desc = 'skill_draft/SkillDraft field protocol is not allowed' },
    @{ Pattern = '\bsession_search\b|\bSessionSearch\b'; Rule = 'STAGE1-TOOL-01'; Desc = 'session_search/SessionSearch business tool is not allowed' },
    @{ Pattern = '\bskill_search\b|\bSkillSearch\b'; Rule = 'STAGE1-TOOL-02'; Desc = 'skill_search/SkillSearch business tool is not allowed' }
)

function Is-SkippedPath {
    param([string]$Path)
    $normalized = $Path.Replace('/', '\')
    if ($normalized -match '\\cozmio\\src-tauri\\src\\archive\\') { return $true }
    if ($normalized -match '\\target\\') { return $true }
    if ($normalized -match '\\node_modules\\') { return $true }
    return $false
}

function Scan-File {
    param(
        [string]$FilePath,
        [switch]$AllowRejectedMentions
    )
    if (Is-SkippedPath -Path $FilePath) { return }
    if (-not (Test-Path -LiteralPath $FilePath)) { return }

    [string[]]$lines = @(Get-Content -LiteralPath $FilePath)
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        $lineNum = $i + 1
        $trimmed = $line.Trim()

        if ($trimmed.Length -eq 0) { continue }

        # Corrected design docs and plans may mention old names only as rejected examples.
        if ($AllowRejectedMentions) {
            $lower = $trimmed.ToLowerInvariant()
            $isRejectedContext =
                $lower.Contains('not allowed') -or
                $lower.Contains('not design') -or
                $lower.Contains('do not') -or
                $lower.Contains('forbidden') -or
                $lower.Contains('reject') -or
                $lower.Contains('rejected') -or
                $lower.Contains('fieldized') -or
                $lower.Contains('field protocol') -or
                $lower.Contains('old field')
            if ($isRejectedContext) { continue }
        }

        foreach ($rule in $blocked) {
            if ($trimmed -match $rule.Pattern) {
                Write-Host "[$($rule.Rule)] $($rule.Desc)" -ForegroundColor Red
                Write-Host "  file ${FilePath}:$lineNum"
                Write-Host "  line: $trimmed"
                Write-Host ""
                $script:violations++
            }
        }
    }
}

Write-Host "[scan_stage1_no_field_protocols] scanning mainline implementation..."
Write-Host ""

$codeFiles = Get-ChildItem -Path $srcRoot -Recurse -File -Include *.rs,*.js,*.ts,*.tsx,*.md,*.json |
    Where-Object { -not (Is-SkippedPath -Path $_.FullName) }

foreach ($file in $codeFiles) {
    Scan-File -FilePath $file.FullName
}

Write-Host "[scan_stage1_no_field_protocols] scanning Stage 1 plans for accidental field protocols..."

if (Test-Path -LiteralPath $plansRoot) {
    $stage1Plans = Get-ChildItem -Path $plansRoot -File -Filter "*stage1*.md"
    foreach ($file in $stage1Plans) {
        if ($file.Name -eq '2026-05-31-stage1-context-compression-and-world-agent-plan.md') { continue }
        if ($file.Name -eq '2026-05-31-stage1-detailed-activation-plan.md') { continue }
        Scan-File -FilePath $file.FullName -AllowRejectedMentions
    }
}

Write-Host "========================================"
if ($violations -gt 0) {
    Write-Host "[scan_stage1_no_field_protocols] FAILED: $violations violation(s) found" -ForegroundColor Red
    exit 1
}

Write-Host "[scan_stage1_no_field_protocols] PASS: no Stage 1 field protocols in mainline implementation" -ForegroundColor Green
exit 0
