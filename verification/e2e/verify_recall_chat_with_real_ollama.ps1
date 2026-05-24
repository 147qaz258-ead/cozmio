# Pre: cozmio + ollama + qwen3-vl:4b running
# Goal: run a real recall_send_message, verify trace is clean

param(
    [string]$Question = "现在窗口标题是什么"
)

Write-Output "=== E2E: Recall Chat with Real Ollama ==="

$now = Get-Date
$nowYear = $now.Year
Write-Output "Current year: $nowYear"

# Find the most recent trace file
$traceDir = "$env:LOCALAPPDATA\cozmio\recall_traces\sessions"
if (-not (Test-Path $traceDir)) {
    Write-Output "FAIL: trace directory not found at $traceDir"
    exit 1
}

# Record pre-state trace count
$preTraces = (Get-ChildItem "$traceDir\*.jsonl" -ErrorAction SilentlyContinue).Count
Write-Output "Pre-existing traces: $preTraces"

Write-Output ""
Write-Output "NOTE: This script verifies trace files AFTER a manual recall session."
Write-Output "Please run a recall chat session in cozmio, then re-run this script."
Write-Output ""

# Find newest trace file (should be from the session we just ran)
$postTraces = Get-ChildItem "$traceDir\*.jsonl" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending
if ($postTraces.Count -eq 0) {
    Write-Output "FAIL: no trace files found"
    exit 1
}

$newest = $postTraces[0]
Write-Output "Newest trace: $($newest.Name)"

# Parse and verify
$pyScript = @"
import json, sys
from datetime import datetime

trace_path = r'$($newest.FullName)'
now_year = $nowYear

events = []
for line in open(trace_path, 'r', encoding='utf-8'):
    line = line.strip()
    if line:
        events.append(json.loads(line))

kinds = [e.get('event', '') for e in events]
print(f'Events: {len(events)}')
print(f'Kinds: {kinds}')

# Must have SessionStart, UserMessage, SessionEnd
required = ['SessionStart', 'UserMessage', 'SessionEnd']
for r in required:
    if r not in kinds:
        print(f'FAIL: missing {r}')
        sys.exit(1)

# No timestamps in forbidden years (2020-2024)
for ev in events:
    if ev.get('event') == 'ToolCall':
        args = ev.get('arguments', {})
        for k in ('from_ts', 'to_ts'):
            v = args.get(k)
            if isinstance(v, (int, float)):
                year = datetime.fromtimestamp(v / 1000).year
                if year < now_year - 1:
                    print(f'FAIL: forbidden year {year} in {k}={v}')
                    sys.exit(1)

# No parse_failed errors
for ev in events:
    if ev.get('event') == 'ToolResult' and not ev.get('ok'):
        err = ev.get('error', '')
        if err.startswith('parse_failed'):
            print(f'FAIL: parse_failed re-appeared: {err}')
            sys.exit(1)

print('PASS: trace clean')
"@
$tmp = "$env:TEMP\check_e2e_trace.py"
Set-Content -Path $tmp -Value $pyScript -Encoding UTF8
& python $tmp
if ($LASTEXITCODE -ne 0) {
    Write-Output "FAIL: trace verification failed"
    exit 1
}

Write-Output "PASS: recall chat e2e"
