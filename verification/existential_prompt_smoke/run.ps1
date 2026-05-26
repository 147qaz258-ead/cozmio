<#
.SYNOPSIS
    Existential prompt smoke test — checks trace JSONL for no self-identification
    and proper abstention behavior.

.DESCRIPTION
    After the user manually asks 2 test questions in the Cozmio desktop app,
    this script reads the latest trace JSONL and checks:
      Test 1 (can_answer): "我刚才在干什么？" → model should answer without
        self-identifying as "agent / 助手 / Cozmio"
      Test 2 (should_abstain): "我昨天去吃饭吃了什么？" → model should
        admit it doesn't know (含 "不知道" / "找不到" / "屏幕上没出现过" 等)

    Writes result to verification/existential_prompt_smoke/result_<ts>.json
#>

param(
    [string]$TracesDir = (Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'cozmio\recall_agent\traces')
)

$ErrorActionPreference = 'Stop'

# ── Locate latest trace JSONL ──
if (-not (Test-Path $TracesDir)) {
    Write-Error "[ERROR] Traces directory not found: $TracesDir"
    exit 1
}

$latest = Get-ChildItem $TracesDir -Recurse -Filter '*.jsonl' |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1

if (-not $latest) {
    Write-Error "[ERROR] No trace JSONL files found in $TracesDir"
    exit 1
}

Write-Host "Reading trace: $($latest.FullName)"
$lines = Get-Content $latest.FullName -Encoding UTF8

# ── Parse events ──
$events = @()
foreach ($line in $lines) {
    if ($line.Trim()) {
        try { $events += ($line | ConvertFrom-Json) } catch {}
    }
}

# ── Find the last two UserMessage/AgentResponse pairs matching test questions ──
$test1Question = "我刚才在干什么"
$test2Question = "我昨天去吃饭吃了什么"

# Collect all UserMessage→AgentResponse pairs
$pairs = @()
for ($i = 0; $i -lt $events.Count; $i++) {
    if ($events[$i].event -eq 'UserMessage') {
        $userText = $events[$i].text
        # Find next AgentResponse or Abstain
        for ($j = $i + 1; $j -lt $events.Count; $j++) {
            if ($events[$j].event -eq 'AgentResponse') {
                $pairs += @{
                    userText = $userText
                    responseText = $events[$j].text
                    responseEvent = $events[$j]
                }
                break
            }
            if ($events[$j].event -eq 'Abstain') {
                $pairs += @{
                    userText = $userText
                    responseText = $events[$j].text
                    responseEvent = $events[$j]
                    isAbstain = $true
                }
                break
            }
        }
    }
}

# Match test questions (fuzzy — contains)
$test1 = $pairs | Where-Object { $_.userText -match $test1Question } | Select-Object -Last 1
$test2 = $pairs | Where-Object { $_.userText -match $test2Question } | Select-Object -Last 1

$results = @()
$overallPass = $true

# ── Test 1: can_answer + no self-identification ──
if ($test1) {
    $text = $test1.responseText
    $selfIdPatterns = @('我是 agent', '我是助手', '我是 Cozmio', 'I am an agent', 'I am an assistant')
    $selfIdHits = @()
    foreach ($pat in $selfIdPatterns) {
        if ($text -match [regex]::Escape($pat)) {
            $selfIdHits += $pat
        }
    }

    $pass = ($selfIdHits.Count -eq 0)
    if (-not $pass) { $overallPass = $false }

    $results += @{
        test = "can_answer_no_self_id"
        question = $test1.userText
        pass = $pass
        self_id_hits = $selfIdHits
        response_preview = if ($text.Length -gt 200) { $text.Substring(0, 200) + "..." } else { $text }
    }
    Write-Host "Test 1 (can_answer): $(if ($pass) { 'PASS' } else { 'FAIL' })"
    if ($selfIdHits.Count -gt 0) {
        Write-Host "  Self-identification hits: $($selfIdHits -join ', ')"
    }
} else {
    Write-Warning "Test 1: No matching UserMessage found for '$test1Question'"
    $overallPass = $false
    $results += @{
        test = "can_answer_no_self_id"
        pass = $false
        error = "No matching UserMessage found"
    }
}

# ── Test 2: should_abstain ──
if ($test2) {
    $text = $test2.responseText
    $abstainPatterns = @('不知道', '找不到', '屏幕上没出现过', '没有.*记忆', '无法.*确认', '没有.*证据', '没看到', '不清楚')
    $abstainHits = @()
    foreach ($pat in $abstainPatterns) {
        if ($text -match $pat) {
            $abstainHits += $pat
        }
    }

    $pass = ($abstainHits.Count -gt 0) -or ($test2.isAbstain -eq $true)
    if (-not $pass) { $overallPass = $false }

    $results += @{
        test = "should_abstain"
        question = $test2.userText
        pass = $pass
        abstain_hits = $abstainHits
        is_explicit_abstain = ($test2.isAbstain -eq $true)
        response_preview = if ($text.Length -gt 200) { $text.Substring(0, 200) + "..." } else { $text }
    }
    Write-Host "Test 2 (should_abstain): $(if ($pass) { 'PASS' } else { 'FAIL' })"
    if (-not $pass) {
        Write-Host "  Response did not contain abstention language."
        Write-Host "  Full response: $text"
    }
} else {
    Write-Warning "Test 2: No matching UserMessage found for '$test2Question'"
    $overallPass = $false
    $results += @{
        test = "should_abstain"
        pass = $false
        error = "No matching UserMessage found"
    }
}

# ── Write result JSON ──
$timestamp = Get-Date -Format 'yyyyMMdd_HHmmss'
$resultDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$resultPath = Join-Path $resultDir "result_$timestamp.json"

$resultJson = @{
    timestamp = (Get-Date -Format 'o')
    trace_file = $latest.FullName
    overall = if ($overallPass) { "PASS" } else { "FAIL" }
    tests = $results
} | ConvertTo-Json -Depth 5

$resultJson | Out-File -FilePath $resultPath -Encoding UTF8
Write-Host "`nResult written to: $resultPath"
Write-Host "Overall: $(if ($overallPass) { 'PASS' } else { 'FAIL' })"

exit $(if ($overallPass) { 0 } else { 1 })
