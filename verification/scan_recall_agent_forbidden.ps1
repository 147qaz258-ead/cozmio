# CI scan: detect FORBIDDEN anti-patterns from anchor spec §6.
#
# Scans recall_agent + screen_memory/http_api + Chat.js for patterns
# that violate the recall-agent-loop-tool-fault-anchor spec.
#
# Usage:
#   pwsh -ExecutionPolicy Bypass -File verification/scan_recall_agent_forbidden.ps1

param(
    [string]$RepoRoot = (Join-Path $PSScriptRoot "..")
)

$ErrorActionPreference = "Stop"
$srcRoot = Join-Path $RepoRoot "cozmio\src-tauri\src"

if (-not (Test-Path -LiteralPath $srcRoot)) {
    Write-Host "[scan_recall_forbidden] src root not found: $srcRoot"
    exit 1
}

$recallDir = Join-Path $srcRoot "recall_agent"
$httpApiDir = Join-Path $srcRoot "screen_memory\http_api"
$chatJs = Join-Path $srcRoot "components\Chat.js"
$promptsDir = Join-Path $recallDir "prompts"

$violations = 0

function Scan-File {
    param(
        [string]$FilePath,
        [string]$Pattern,
        [string]$RuleId,
        [string]$Description,
        [switch]$SkipTestCode
    )
    if (-not (Test-Path -LiteralPath $FilePath)) { return }
    [string[]]$lines = @(Get-Content -Path $FilePath)
    $first_test_line = -1

    if ($SkipTestCode) {
        # Find the first #[cfg(test)] line — skip everything from there on
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if ($lines[$i].Trim() -match '\#\[cfg\(test\)\]') {
                $first_test_line = $i
                break
            }
        }
    }

    $lineNum = 0
    foreach ($line in $lines) {
        $lineNum++
        # Skip test code entirely
        if ($first_test_line -gt 0 -and $lineNum -gt $first_test_line) { break }

        $trimmed = $line.Trim()
        # Skip comments
        if ($trimmed.StartsWith("//") -or $trimmed.StartsWith("#") -or $trimmed.StartsWith("/*") -or $trimmed.StartsWith("*")) {
            continue
        }

        if ($trimmed -match $Pattern) {
            Write-Host "[$RuleId] $Description" -ForegroundColor Red
            Write-Host "  file ${FilePath}:$lineNum"
            Write-Host "  line: $trimmed"
            Write-Host ""
            $script:violations++
        }
    }
}

function Scan-Dir {
    param(
        [string]$DirPath,
        [string]$Pattern,
        [string]$RuleId,
        [string]$Description,
        [string]$Glob = "*.rs",
        [switch]$SkipTestCode
    )
    if (-not (Test-Path -LiteralPath $DirPath)) { return }
    $files = Get-ChildItem -Path $DirPath -Filter $Glob -Recurse -File
    foreach ($f in $files) {
        Scan-File -FilePath $f.FullName -Pattern $Pattern -RuleId $RuleId -Description $Description -SkipTestCode:$SkipTestCode
    }
}

Write-Host "[scan_recall_forbidden] scanning for anchor spec §6 violations..."
Write-Host ""

# --- §6 #1: 0 token + finish_reason=stop + empty tool_calls treated as complete ---
Scan-Dir -DirPath $recallDir -Pattern 'Ok\(.*content\s*==\s*""' -RuleId "FORB-1" -Description "EmptyCompletion disguised as Ok(content='')" -Glob "*.rs" -SkipTestCode

# --- §6 #2: Stream interruption catch returning Ok(content="") ---
Scan-Dir -DirPath $recallDir -Pattern 'Ok\(ChatResponse\s*\{[^}]*content:\s*""' -RuleId "FORB-2" -Description "Stream interruption returning Ok with empty content" -Glob "*.rs" -SkipTestCode

# --- §6 #3: tool_calls=[] directly treated as final answer without checking finish_reason ---
Scan-Dir -DirPath $recallDir -Pattern 'tool_calls\.is_empty\(\).*return' -RuleId "FORB-3" -Description "tool_calls.is_empty() used as final-answer guard (should use ChatResponseStatus)" -Glob "reactor.rs" -SkipTestCode

# --- §6 #5: Reactor injecting retry messages ---
Scan-Dir -DirPath $recallDir -Pattern '基于上面.*思考' -RuleId "FORB-5a" -Description "Reactor injecting '基于上面思考' retry message" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $recallDir -Pattern '请你.*最终答案' -RuleId "FORB-5b" -Description "Reactor injecting '请你最终答案' retry message" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $recallDir -Pattern '立刻给出.*最终' -RuleId "FORB-5c" -Description "Reactor injecting '立刻给出最终' retry message" -Glob "*.rs" -SkipTestCode

# --- §6 #8: Tauri chat command returning bare String ---
Scan-File -FilePath (Join-Path $recallDir "commands.rs") -Pattern 'fn recall_send_message.*-> Result<String' -RuleId "FORB-8" -Description "recall_send_message returning bare String instead of structured RecallChatReply" -SkipTestCode

# --- §6 #9/#10: Frontend hardcoded fallback placeholders ---
if (Test-Path -LiteralPath $chatJs) {
    Scan-File -FilePath $chatJs -Pattern '\(空回答\)' -RuleId "FORB-9a" -Description "Frontend hardcoded '(空回答)' placeholder"
    Scan-File -FilePath $chatJs -Pattern '\(no answer\)' -RuleId "FORB-9b" -Description "Frontend hardcoded '(no answer)' placeholder"
    Scan-File -FilePath $chatJs -Pattern '\(model didn.t reply\)' -RuleId "FORB-9c" -Description "Frontend hardcoded 'model didn't reply' placeholder"
    Scan-File -FilePath $chatJs -Pattern "\|\|\s*'\(空回答\)'" -RuleId "FORB-10" -Description "Frontend || fallback to empty-answer placeholder"
}

# --- §6 #11: Tool return with semantic fields ---
Scan-Dir -DirPath $httpApiDir -Pattern 'is_relevant' -RuleId "FORB-11a" -Description "Tool return contains 'is_relevant' semantic field" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $httpApiDir -Pattern 'importance_score' -RuleId "FORB-11b" -Description "Tool return contains 'importance_score' semantic field" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $httpApiDir -Pattern 'topic_label' -RuleId "FORB-11c" -Description "Tool return contains 'topic_label' semantic field" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $httpApiDir -Pattern 'confidence_label' -RuleId "FORB-11d" -Description "Tool return contains 'confidence_label' semantic field" -Glob "*.rs" -SkipTestCode

# --- §6 #12: Tool descriptions with semantic guidance ---
Scan-Dir -DirPath $recallDir -Pattern '建议优先' -RuleId "FORB-12a" -Description "Tool description contains '建议优先' semantic guidance" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $recallDir -Pattern '通常情况下' -RuleId "FORB-12b" -Description "Tool description contains '通常情况下' semantic guidance" -Glob "*.rs" -SkipTestCode
Scan-Dir -DirPath $recallDir -Pattern '推荐.*组合' -RuleId "FORB-12c" -Description "Tool description contains '推荐组合' semantic guidance" -Glob "*.rs" -SkipTestCode

# --- §6 #13: Tool failure returning empty array instead of error ---
Scan-Dir -DirPath $recallDir -Pattern 'ok:\s*true.*error:\s*None' -RuleId "FORB-13" -Description "Tool failure disguised as ok=true (should be ok=false with error)" -Glob "tool_client.rs" -SkipTestCode

# --- §6 #15: System prompt with role label ---
if (Test-Path -LiteralPath $promptsDir) {
    $mdFiles = Get-ChildItem -Path $promptsDir -Filter "*.md" -File
    foreach ($f in $mdFiles) {
        Scan-File -FilePath $f.FullName -Pattern '你是.*Agent' -RuleId "FORB-15" -Description "System prompt contains '你是...Agent' role label (should be existence式)"
    }
}

# --- §6 #16: System prompt with imperative语气 ---
if (Test-Path -LiteralPath $promptsDir) {
    $mdFiles = Get-ChildItem -Path $promptsDir -Filter "*.md" -File
    foreach ($f in $mdFiles) {
        Scan-File -FilePath $f.FullName -Pattern '^你必须' -RuleId "FORB-16a" -Description "System prompt starts line with imperative '你必须'"
        Scan-File -FilePath $f.FullName -Pattern '^你禁止' -RuleId "FORB-16b" -Description "System prompt starts line with imperative '你禁止'"
    }
}

Write-Host "========================================"
if ($violations -gt 0) {
    Write-Host "[scan_recall_forbidden] FAILED: $violations violation(s) found" -ForegroundColor Red
    exit 1
} else {
    Write-Host "[scan_recall_forbidden] PASS: 0 violations" -ForegroundColor Green
    exit 0
}
