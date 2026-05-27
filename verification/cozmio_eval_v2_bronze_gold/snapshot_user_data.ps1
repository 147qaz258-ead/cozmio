# snapshot_user_data.ps1
# 从用户实机的 %LOCALAPPDATA%\cozmio\ 拷贝评测所需数据到 snapshots/
# 用法：.\snapshot_user_data.ps1

$ErrorActionPreference = 'Stop'

$srcBase = Join-Path $env:LOCALAPPDATA "cozmio"
if (-not (Test-Path $srcBase)) {
    Write-Error "找不到 cozmio 数据目录: $srcBase"
    exit 1
}

# 检查 cozmio 是否在运行（避免 SQLite 锁）
$proc = Get-Process -Name "cozmio" -ErrorAction SilentlyContinue
if ($proc) {
    Write-Warning "cozmio 进程正在运行 (PID: $($proc.Id))。SQLite 可能被锁定。"
    $confirm = Read-Host "继续？(y/N)"
    if ($confirm -ne 'y') { exit 0 }
}

$snapId = "snap-$(Get-Date -Format 'yyyyMMdd-HHmmss')"
$snapDir = Join-Path $PSScriptRoot "snapshots" $snapId
New-Item -ItemType Directory -Force $snapDir | Out-Null

Write-Host "=== 创建快照: $snapId ===" -ForegroundColor Cyan

# 1. screen_memory.db
$screenDb = Join-Path $srcBase "screen_memory" "screen_memory.db"
if (Test-Path $screenDb) {
    Write-Host "  拷贝 screen_memory.db ..."
    Copy-Item $screenDb (Join-Path $snapDir "screen_memory.db")
    Write-Host "  OK ($((Get-Item $screenDb).Length / 1MB) MB)" -ForegroundColor Green
} else {
    Write-Warning "  screen_memory.db 不存在，跳过"
}

# 2. memory 目录（长期记忆 md）
$memoryDir = Join-Path $srcBase "memory"
if (Test-Path $memoryDir) {
    Write-Host "  拷贝 memory/ 目录 ..."
    $dest = Join-Path $snapDir "memory"
    Copy-Item $memoryDir $dest -Recurse -Force
    $mdCount = (Get-ChildItem $dest -Filter "*.md" -Recurse).Count
    Write-Host "  OK ($mdCount 个 .md 文件)" -ForegroundColor Green
} else {
    Write-Warning "  memory/ 目录不存在，跳过"
}

# 3. 最近 7 天的 trace JSONL
$tracesDir = Join-Path $srcBase "recall_agent" "traces"
if (Test-Path $tracesDir) {
    Write-Host "  拷贝最近 7 天的 trace JSONL ..."
    $cutoff = (Get-Date).AddDays(-7)
    $destTraces = Join-Path $snapDir "traces"
    New-Item -ItemType Directory -Force $destTraces | Out-Null
    $copied = 0
    Get-ChildItem $tracesDir -Recurse -Filter "*.jsonl" | Where-Object {
        $_.LastWriteTime -gt $cutoff
    } | ForEach-Object {
        $rel = $_.FullName.Substring($tracesDir.Length)
        $destFile = Join-Path $destTraces $rel
        New-Item -ItemType Directory -Force (Split-Path $destFile) | Out-Null
        Copy-Item $_.FullName $destFile
        $copied++
    }
    Write-Host "  OK ($copied 个 JSONL 文件)" -ForegroundColor Green
} else {
    Write-Warning "  traces/ 目录不存在，跳过"
}

Write-Host ""
Write-Host "=== 快照完成 ===" -ForegroundColor Green
Write-Host "快照 ID: $snapId"
Write-Host "位置: $snapDir"
Write-Host ""
Write-Host "请将这个 snap ID 填入 cases/*.json 的 preload.snapshot_id 字段。"
