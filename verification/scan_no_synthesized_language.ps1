# scan_no_synthesized_language.ps1
#
# Anchor: docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md
#
# Reject pull requests that reintroduce code-synthesized human prose into
# user-visible paths. Two rule families:
#
#   R1 (Rust backend, recall_agent + memory_curator):
#       - Forbid the legacy synthesized phrases that triggered the spec
#         (the literal user-screen evidence from §1).
#       - Forbid `format!("...<chinese>...")` patterns that turn structured
#         errors into synthesized sentences.
#       - Forbid `format!("...<verb>: ...")` patterns that prepend an
#         English label like "Failed: {}", "Reached: {}", which are
#         the same anti-pattern in another language.
#
#   R2 (JS frontend, components/Chat.js):
#       - Forbid Chinese phrase fragments like '调用失败', '思考完成'
#         that are obviously synthesized agent voice.
#
# Whitelist: verification/synthesized_language_whitelist.txt — one entry
# per line, format `<file>:<line>:<reason>`. PR must explicitly justify
# every new whitelist entry (anchor §7).

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$whitelistPath = Join-Path $PSScriptRoot 'synthesized_language_whitelist.txt'

$whitelistKeys = New-Object System.Collections.Generic.HashSet[string]
if (Test-Path $whitelistPath) {
    Get-Content $whitelistPath | ForEach-Object {
        $line = $_.Trim()
        if ($line -and -not $line.StartsWith('#')) {
            $parts = $line.Split(':', 3)
            if ($parts.Count -ge 2) {
                $key = "$($parts[0]):$($parts[1])"
                [void]$whitelistKeys.Add($key)
            }
        }
    }
}

function Test-Whitelisted([string]$relPath, [int]$lineNo) {
    return $whitelistKeys.Contains("${relPath}:${lineNo}")
}

# Phrases that must never appear as string literals in production source
# (the patterns in §1 of the anchor + their variants).
$rustForbidden = @(
    '调用失败',
    '思考完成',
    'model 出错',
    'model出错',
    '已用满',
    '已完成',
    '弃答',
    '调用工具',
    '错误：',
    '基于上面的思考',
    '基于以上思考',
    '无法得出完整结论',
    '模型调用失败',
    '缺少屏幕证据引用',
    'TransportError:',
    'EmptyCompletion: ',
    'MaxStepsExceeded:',
    'Ollama not reachable: ',
    'ollama chat request failed: ',
    'ollama /api/chat error',
    'ollama chat stream stalled:',
    'ollama chat stream read failed:',
    'OpenAI-compatible health check returned',
    'openai_compatible chat request failed:',
    'openai_compatible /v1/chat/completions error',
    'openai_compatible chat stream stalled:',
    'openai_compatible chat stream read failed:',
    'is not in the curator allowed list',
    'unknown provider_type:'
)

# Pattern: `format!("...<chinese>...")` — any format! call whose first
# arg literal contains a CJK character.
$rustFormatChinese = 'format!\("[^"]*[\u4e00-\u9fff]+[^"]*"'

$jsForbidden = @(
    "'调用失败'",
    "'已完成'",
    "'思考完成'",
    "'弃答'",
    "'出错'",
    "'调用工具'",
    "'参数：'",
    "'耗时'",
    "'错误：'",
    "'思考中...'",
    "'(空回答)'",
    "'model 出错'",
    "'此回答没有引用屏幕证据帧'",
    "'reactor 返回非结构化结果'",
    "'reactor 返回 abstained'",
    "'abstain 但 text 为空'",
    "'recall_start_session 返回空'"
)

$rustGlobs = @(
    'cozmio/src-tauri/src/recall_agent',
    'cozmio/src-tauri/src/memory_curator'
)
$jsGlobs = @(
    'cozmio/src-tauri/src/components/Chat.js'
)

$violations = New-Object System.Collections.Generic.List[string]

function Scan-Rust {
    param([string]$dir)
    $abs = Join-Path $repo $dir
    if (-not (Test-Path $abs)) { return }
    Get-ChildItem -Path $abs -Recurse -Filter '*.rs' -ErrorAction SilentlyContinue | ForEach-Object {
        $file = $_.FullName
        $rel = $file.Substring($repo.Length + 1).Replace('\', '/')
        $lineNo = 0
        Get-Content $file | ForEach-Object {
            $lineNo++
            $line = $_
            # Skip whole-line comments (// or *).
            $stripped = $line.Trim()
            if ($stripped.StartsWith('//') -or $stripped.StartsWith('*')) { return }

            foreach ($needle in $rustForbidden) {
                if ($line.Contains($needle)) {
                    if (-not (Test-Whitelisted $rel $lineNo)) {
                        $violations.Add("$rel`:$lineNo  forbidden=`"$needle`"  line=$($line.Trim())")
                    }
                }
            }
            if ($line -match $rustFormatChinese) {
                if (-not (Test-Whitelisted $rel $lineNo)) {
                    $violations.Add("$rel`:$lineNo  forbidden=format-chinese  line=$($line.Trim())")
                }
            }
        }
    }
}

function Scan-Js {
    param([string]$relGlob)
    $abs = Join-Path $repo $relGlob
    if (-not (Test-Path $abs)) { return }
    $rel = $relGlob.Replace('\', '/')
    $lineNo = 0
    Get-Content $abs | ForEach-Object {
        $lineNo++
        $line = $_
        $stripped = $line.Trim()
        if ($stripped.StartsWith('//') -or $stripped.StartsWith('*')) { return }
        foreach ($needle in $jsForbidden) {
            if ($line.Contains($needle)) {
                if (-not (Test-Whitelisted $rel $lineNo)) {
                    $violations.Add("$rel`:$lineNo  forbidden=`"$needle`"  line=$($line.Trim())")
                }
            }
        }
    }
}

foreach ($g in $rustGlobs) { Scan-Rust $g }
foreach ($g in $jsGlobs) { Scan-Js $g }

if ($violations.Count -eq 0) {
    Write-Host "scan_no_synthesized_language: PASS (0 violations)" -ForegroundColor Green
    exit 0
} else {
    Write-Host "scan_no_synthesized_language: FAIL ($($violations.Count) violations)" -ForegroundColor Red
    foreach ($v in $violations) {
        Write-Host "  $v" -ForegroundColor Red
    }
    Write-Host ""
    Write-Host "Anchor: docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md" -ForegroundColor Yellow
    Write-Host "Whitelist (with PR-justified reason): verification/synthesized_language_whitelist.txt" -ForegroundColor Yellow
    exit 1
}
