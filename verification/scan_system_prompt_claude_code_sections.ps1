# scan_system_prompt_claude_code_sections.ps1 — RP-1 prompt verification.
# Asserts cozmio/src-tauri/src/recall_agent/prompts/system.md has the
# Claude Code 11-section structure, all 5 placeholders, the
# <world-snapshot> reservation tag, a numeric anchor, the
# SUMMARIZE_TOOL_RESULTS hint, and none of the v1 召唤式 language.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$promptPath = Join-Path $root 'cozmio/src-tauri/src/recall_agent/prompts/system.md'
$prompt = Get-Content $promptPath -Raw
$failed = $false

function Fail($msg) {
    Write-Host "FAIL: $msg" -ForegroundColor Red
    $script:failed = $true
}

# 1. ≥8 H1 sections
$h1Count = ([regex]::Matches($prompt, '(?m)^# ')).Count
if ($h1Count -lt 8) { Fail "expected >=8 H1 sections, got $h1Count" }

# 2. all 5 placeholders present
foreach ($p in @('{{NOW_RFC3339}}', '{{NOW_UNIX_MS}}', '{{NOW_TZ_OFFSET}}', '{{INDEX_MD_CONTENT}}', '{{MAX_STEPS}}')) {
    if ($prompt -notmatch [regex]::Escape($p)) { Fail "placeholder $p missing" }
}

# 3. <world-snapshot> reservation tag
if ($prompt -notmatch '<world-snapshot>') { Fail "<world-snapshot> tag missing" }

# 4. at least one numeric length anchor
if ($prompt -notmatch '<=\s*\d+\s*(词|字|tokens?|chars?)' -and $prompt -notmatch '≤\s*\d+\s*(词|字|tokens?|chars?)') {
    Fail "numeric length anchor (<=N词|字|tokens|chars) missing"
}

# 5. SUMMARIZE_TOOL_RESULTS-style hint
if ($prompt -notmatch '清理|记下|消失|腾出空间|后续可能找不到|第一时间写进') {
    Fail "SUMMARIZE_TOOL_RESULTS hint missing"
}

# 6. v1 召唤式 blacklist must not appear
$blacklist = @(
    '你刚被召回', '你被唤起', '你被召唤', '你被唤醒',
    '此次召回', '本次召回',
    '你是 Recall Agent', '你是助手',
    'as an AI', 'as a recall agent'
)
foreach ($b in $blacklist) {
    if ($prompt -match [regex]::Escape($b)) { Fail "v1 召唤式 language present: $b" }
}

# 7. char count sanity (1500-3500 expected; warn outside, don't fail)
$chars = $prompt.Length
if ($chars -lt 1500 -or $chars -gt 3500) {
    Write-Host "WARN: system.md char count $chars outside expected range 1500-3500" -ForegroundColor Yellow
}

if ($failed) { exit 1 }
Write-Host "PASS: $h1Count H1 sections, $chars chars, all placeholders + tag + anchor + hint present" -ForegroundColor Green
exit 0
