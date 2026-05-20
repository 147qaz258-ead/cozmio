param(
  [string]$Root = $PSScriptRoot,
  [string]$RuntimeTraceDir = "",
  [int]$Limit = 10
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($RuntimeTraceDir)) {
  $RuntimeTraceDir = Join-Path $env:LOCALAPPDATA "cozmio\memory\recall_traces"
}

if (-not (Test-Path -LiteralPath $RuntimeTraceDir -PathType Container)) {
  throw "Runtime recall trace directory does not exist: $RuntimeTraceDir"
}

$pendingRoot = Join-Path $Root "pending_labels"
$pendingCases = Join-Path $pendingRoot "cases"
$pendingTraces = Join-Path $pendingRoot "traces"
$pendingExpected = Join-Path $pendingRoot "expected"
New-Item -ItemType Directory -Force -Path $pendingCases, $pendingTraces, $pendingExpected | Out-Null

function Read-JsonFile {
  param([string]$Path)
  try {
    return Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
  } catch {
    throw "Invalid JSON in $Path`: $($_.Exception.Message)"
  }
}

function Write-JsonFile {
  param([string]$Path, $Value)
  $json = $Value | ConvertTo-Json -Depth 12
  $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
  [System.IO.File]::WriteAllText($Path, $json + [Environment]::NewLine, $utf8NoBom)
}

function As-Array {
  param($Value)
  if ($null -eq $Value) {
    return @()
  }
  if ($Value -is [System.Array]) {
    return @($Value)
  }
  return @($Value)
}

$traceFiles = @(
  Get-ChildItem -LiteralPath $RuntimeTraceDir -Filter "*.json" -File |
    Where-Object { $_.Name -ne "latest_runtime_recall_trace.json" } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First $Limit
)

$created = @()
foreach ($traceFile in $traceFiles) {
  $trace = Read-JsonFile -Path $traceFile.FullName
  $traceId = if ($trace.PSObject.Properties.Name -contains "trace_id") {
    [string]$trace.trace_id
  } else {
    [System.IO.Path]::GetFileNameWithoutExtension($traceFile.Name)
  }
  if ([string]::IsNullOrWhiteSpace($traceId)) {
    $traceId = [System.IO.Path]::GetFileNameWithoutExtension($traceFile.Name)
  }

  $safeId = ($traceId -replace "[^A-Za-z0-9_.-]", "_").Trim("_")
  if ([string]::IsNullOrWhiteSpace($safeId)) {
    $safeId = [System.IO.Path]::GetFileNameWithoutExtension($traceFile.Name)
  }
  $caseId = "runtime_pending_$safeId"

  $targetTrace = Join-Path $pendingTraces "$caseId.json"
  Copy-Item -LiteralPath $traceFile.FullName -Destination $targetTrace -Force

  $admittedRefs = @(
    As-Array $trace.admitted |
      ForEach-Object {
        if ($null -ne $_.candidate_ref) {
          [string]$_.candidate_ref
        }
      } |
      Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
  )

  $queryFacts = @(As-Array $trace.query_facts)
  $firstQuery = if ($queryFacts.Count -gt 0) { $queryFacts[0] } else { $null }

  $case = [ordered]@{
    case_id = $caseId
    category = "needs_human_category"
    label_origin = "runtime_pending_label"
    trace_file = "pending_labels/traces/$caseId.json"
    current_facts = [ordered]@{
      window_title = if ($null -ne $firstQuery -and $firstQuery.window_title) { [string]$firstQuery.window_title } else { "" }
      process_name = if ($null -ne $firstQuery -and $firstQuery.process_name) { [string]$firstQuery.process_name } else { "" }
      recent_records = @(
        [ordered]@{
          source_ref = "runtime_trace:$traceId"
          captured_at = if ($trace.PSObject.Properties.Name -contains "captured_at") { [string]$trace.captured_at } else { "" }
          content = if ($null -ne $firstQuery -and $firstQuery.text_excerpt) { [string]$firstQuery.text_excerpt } else { "" }
        }
      )
    }
    memory_events = @()
    agent_memories = @()
    expected_admitted_refs = @()
    expected_forbidden_refs = @()
    expected_abstain = $false
    observed_admitted_refs_for_labeling = $admittedRefs
    labeling_instructions = "Human review required: set category, expected_admitted_refs, expected_forbidden_refs, expected_abstain, then change label_origin to runtime_human_labeled before moving into cases/."
  }
  Write-JsonFile -Path (Join-Path $pendingCases "$caseId.json") -Value $case

  $expected = [ordered]@{
    case_id = $caseId
    notes = "Pending human label. Do not move to expected/ until reviewed."
  }
  Write-JsonFile -Path (Join-Path $pendingExpected "$caseId.json") -Value $expected

  $created += [ordered]@{
    case_id = $caseId
    source_trace = $traceFile.FullName
    pending_case = (Join-Path $pendingCases "$caseId.json")
    pending_trace = $targetTrace
    observed_admitted_count = $admittedRefs.Count
  }
}

$summary = [ordered]@{
  generated_at = (Get-Date).ToString("o")
  status = "pending_human_label"
  runtime_trace_dir = $RuntimeTraceDir
  pending_root = $pendingRoot
  created_count = $created.Count
  created = $created
}

Write-JsonFile -Path (Join-Path $pendingRoot "collection_result.json") -Value $summary
$summary | ConvertTo-Json -Depth 8
