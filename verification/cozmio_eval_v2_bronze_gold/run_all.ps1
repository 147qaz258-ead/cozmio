# run_all.ps1
# 串行跑 cases/ 目录下所有 case，每题 run + score，最后汇总。
# 用法：.\run_all.ps1 [-Limit N]  (Limit 可选，只跑前 N 题)

param(
    [int]$Limit = 0
)

$ErrorActionPreference = 'Continue'
$scriptDir = $PSScriptRoot
$casesDir = Join-Path $scriptDir "cases"

if (-not (Test-Path $casesDir)) {
    Write-Error "cases/ 目录不存在。请先复制 cases.template.json 到 cases/ 并填入数据。"
    exit 1
}

$cases = Get-ChildItem $casesDir -Filter "*.json" | Sort-Object Name
if ($cases.Count -eq 0) {
    Write-Error "cases/ 目录下没有 .json 文件。"
    exit 1
}

if ($Limit -gt 0) {
    $cases = $cases | Select-Object -First $Limit
    Write-Host "限制模式：只跑前 $Limit 题" -ForegroundColor Yellow
}

$outDir = Join-Path $scriptDir "results" (Get-Date -Format 'yyyyMMdd_HHmmss')
New-Item -ItemType Directory -Force $outDir | Out-Null

Write-Host "=== Cozmio Eval v2: Bronze→Gold 回路验证 ===" -ForegroundColor Cyan
Write-Host "题目数: $($cases.Count)"
Write-Host "输出目录: $outDir"
Write-Host ""

$passed = 0
$failed = 0
$skipped = 0

foreach ($case in $cases) {
    $caseName = $case.BaseName
    Write-Host "--- $caseName ---" -ForegroundColor Cyan

    # 1. run
    Write-Host "  [run] 跑模型 ..."
    cargo run -p cozmio-cli -- eval-v2 run --case-path $case.FullName --out-dir $outDir 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "  run 失败: $caseName"
        $failed++
        continue
    }

    # 找到 run 输出文件（格式: run_<case_id>_<ts>.json）
    $runFile = Get-ChildItem $outDir -Filter "run_${caseName}_*.json" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $runFile) {
        Write-Warning "  找不到 run 输出文件: run_${caseName}_*.json"
        $failed++
        continue
    }

    # 2. score
    Write-Host "  [score] 调云端 judge ..."
    $scorePath = Join-Path $outDir "score_${caseName}.json"
    cargo run -p cozmio-cli -- eval-v2 score --case-path $case.FullName --run-path $runFile.FullName --out-path $scorePath 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "  score 失败: $caseName"
        $failed++
        continue
    }

    # 读分数
    try {
        $score = Get-Content $scorePath | ConvertFrom-Json
        Write-Host "  结果: truthfulness=$($score.truthfulness) abstention=$($score.abstention) completeness=$($score.completeness)" -ForegroundColor Green
        $passed++
    } catch {
        Write-Warning "  无法解析 score 文件: $scorePath"
        $failed++
    }
}

Write-Host ""
Write-Host "=== 跑完 ===" -ForegroundColor Cyan
Write-Host "通过: $passed  失败: $failed  跳过: $skipped  总计: $($cases.Count)"

# 3. 汇总
Write-Host ""
Write-Host "=== 生成汇总 ===" -ForegroundColor Cyan
python (Join-Path $scriptDir "summarize.py") --results-dir $outDir
