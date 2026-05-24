# Pre: cozmio desktop app has been running for at least 60s
# Goal: verify screen memory 4 subsystems (video / ocr / window_meta / segment) are writing

$dataRoot = "$env:LOCALAPPDATA\cozmio\screen_memory"
$videosRoot = "$dataRoot\videos"
$db = "$dataRoot\screen_memory.db"

Write-Output "=== E2E: Capture Pipeline Verification ==="

# 1. videos/<today>/*.mp4 — at least 1, each decodable by ffprobe
$today = Get-Date -Format "yyyy-MM-dd"
$mp4s = Get-ChildItem "$videosRoot\$today\*.mp4" -ErrorAction SilentlyContinue
if (-not $mp4s) {
    Write-Output "FAIL: no mp4 in $videosRoot\$today"
    exit 1
}
foreach ($mp4 in $mp4s) {
    $info = & ffprobe -v error -select_streams v:0 -show_entries stream=codec_name,width,height -of csv=p=0 $mp4.FullName 2>&1
    if ($LASTEXITCODE -ne 0 -or -not $info) {
        Write-Output "FAIL: ffprobe cannot decode $($mp4.Name)"
        exit 1
    }
    Write-Output "OK video: $($mp4.Name) -> $info"
}

# 2. SQLite tables non-empty
if (-not (Test-Path $db)) {
    Write-Output "FAIL: database not found at $db"
    exit 1
}

$pyScript = @"
import sqlite3, sys
con = sqlite3.connect(r'$db')
checks = {
    'frames': "SELECT COUNT(*) FROM frames",
    'segments': "SELECT COUNT(*) FROM segments",
    'window_events': "SELECT COUNT(*) FROM window_events",
    'frames_ocr_done': "SELECT COUNT(*) FROM frames WHERE ocr_status='done'",
    'ocr_text_rows': "SELECT COUNT(*) FROM ocr_text"
}
all_ok = True
for k, q in checks.items():
    n = con.execute(q).fetchone()[0]
    print(f'{k}={n}')
    if n <= 0:
        all_ok = False
if not all_ok:
    sys.exit(1)
"@
$tmp = "$env:TEMP\check_e2e_capture.py"
Set-Content -Path $tmp -Value $pyScript -Encoding UTF8
& python $tmp
if ($LASTEXITCODE -ne 0) {
    Write-Output "FAIL: some capture tables are empty"
    exit 1
}

# 3. cozmio.log — no recent errors (last 5 min)
$log = "$env:LOCALAPPDATA\cozmio\cozmio.log"
if (Test-Path $log) {
    $cutoff = (Get-Date).AddMinutes(-5)
    $bad = Get-Content $log -Tail 500 | Where-Object {
        $_ -match "Failed to rename|502 Bad Gateway|parse_failed"
    } | Where-Object {
        if ($_ -match '^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})') {
            ([datetime]$matches[1]) -gt $cutoff
        } else { $false }
    }
    if ($bad) {
        Write-Output "FAIL: cozmio.log shows recent errors:"
        $bad | Select-Object -First 3 | ForEach-Object { Write-Output "  $_" }
        exit 1
    }
}

Write-Output "PASS: capture pipeline e2e"
