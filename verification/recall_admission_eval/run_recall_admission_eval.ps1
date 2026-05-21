param(
  [string]$Root = $PSScriptRoot
)

$ErrorActionPreference = "Stop"

function Read-JsonFile {
  param([string]$Path)
  try {
    return Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
  } catch {
    throw "Invalid JSON in $Path`: $($_.Exception.Message)"
  }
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

$casesDir = Join-Path $Root "cases"
$expectedDir = Join-Path $Root "expected"
$tracesDir = Join-Path $Root "traces"
$resultPath = Join-Path $Root "result.json"

if (-not (Test-Path -LiteralPath $casesDir -PathType Container)) {
  throw "Missing cases directory: $casesDir"
}

if (-not (Test-Path -LiteralPath $expectedDir -PathType Container)) {
  throw "Missing expected directory: $expectedDir"
}

$requiredCaseFields = @(
  "case_id",
  "current_facts",
  "expected_admitted_refs",
  "expected_forbidden_refs",
  "expected_abstain",
  "category",
  "label_origin"
)

$caseFiles = @(Get-ChildItem -LiteralPath $casesDir -Filter "*.json" -File | Sort-Object Name)
$caseResults = @()
$schemaErrors = @()
$usefulAdmitted = 0
$totalAdmitted = 0
$forbiddenAdmissionCount = 0
$traceCompleteCount = 0
$requiredRefHitCount = 0
$requiredRefTotalCount = 0
$abstainCorrectCount = 0
$abstainCaseCount = 0
$routeHealthyCount = 0
$runtimeLabeledCaseCount = 0
$categoryCounts = @{}

foreach ($caseFile in $caseFiles) {
  $case = Read-JsonFile -Path $caseFile.FullName
  $properties = @($case.PSObject.Properties.Name)
  $missing = @($requiredCaseFields | Where-Object { $properties -notcontains $_ })

  $expectedAdmitted = @(As-Array $case.expected_admitted_refs | ForEach-Object { [string]$_ })
  $expectedForbidden = @(As-Array $case.expected_forbidden_refs | ForEach-Object { [string]$_ })
  $expectedAbstain = $false
  if ($properties -contains "expected_abstain") {
    $expectedAbstain = [System.Convert]::ToBoolean($case.expected_abstain)
  }

  $category = if ($properties -contains "category") { [string]$case.category } else { "unknown" }
  if ([string]::IsNullOrWhiteSpace($category)) {
    $category = "unknown"
  }
  if (-not $categoryCounts.ContainsKey($category)) {
    $categoryCounts[$category] = 0
  }
  $categoryCounts[$category] += 1

  $labelOrigin = if ($properties -contains "label_origin") { [string]$case.label_origin } else { "unknown" }
  $isRuntimeLabeled = ($labelOrigin -eq "runtime_human_labeled")
  if ($isRuntimeLabeled) {
    $runtimeLabeledCaseCount += 1
  }

  if ($missing.Count -gt 0) {
    $schemaErrors += [ordered]@{
      file = $caseFile.Name
      missing_fields = $missing
    }
  }

  if ($null -ne $case.case_id -and [string]::IsNullOrWhiteSpace([string]$case.case_id)) {
    $schemaErrors += [ordered]@{
      file = $caseFile.Name
      missing_fields = @("case_id_non_empty")
    }
  }

  if ($properties -contains "actual_admitted_refs") {
    $actualAdmitted = @(As-Array $case.actual_admitted_refs | ForEach-Object { [string]$_ })
    $runnerState = "case_actual_refs"
  } else {
    $actualAdmitted = @()
    $runnerState = "placeholder_no_runtime_trace_input"
  }

  $tracePath = $null
  if ($properties -contains "trace_file" -and -not [string]::IsNullOrWhiteSpace([string]$case.trace_file)) {
    $candidatePath = [string]$case.trace_file
    if ([System.IO.Path]::IsPathRooted($candidatePath)) {
      $tracePath = $candidatePath
    } else {
      $tracePath = Join-Path $Root $candidatePath
    }
  } else {
    $candidatePath = Join-Path $tracesDir "$($case.case_id).json"
    if (Test-Path -LiteralPath $candidatePath -PathType Leaf) {
      $tracePath = $candidatePath
    }
  }

  $trace = $null
  if ($null -ne $tracePath -and (Test-Path -LiteralPath $tracePath -PathType Leaf)) {
    $trace = Read-JsonFile -Path $tracePath
    $traceProps = @($trace.PSObject.Properties.Name)
    if ($traceProps -contains "admitted") {
      $actualAdmitted = @(
        As-Array $trace.admitted |
          ForEach-Object {
            if ($null -ne $_.candidate_ref) {
              [string]$_.candidate_ref
            }
          } |
          Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
      )
      $runnerState = "runtime_trace_input"
    }
  }

  $usefulForCase = @($actualAdmitted | Where-Object { $expectedAdmitted -contains $_ }).Count
  $forbiddenForCase = @($actualAdmitted | Where-Object { $expectedForbidden -contains $_ }).Count
  $requiredHitsForCase = @($expectedAdmitted | Where-Object { $actualAdmitted -contains $_ }).Count
  $totalForCase = $actualAdmitted.Count
  $totalAdmitted += $totalForCase
  $usefulAdmitted += $usefulForCase
  $forbiddenAdmissionCount += $forbiddenForCase
  $requiredRefHitCount += $requiredHitsForCase
  $requiredRefTotalCount += $expectedAdmitted.Count

  $abstainCorrect = $true
  if ($expectedAbstain) {
    $abstainCaseCount += 1
    $abstainCorrect = ($totalForCase -eq 0)
    if ($abstainCorrect) {
      $abstainCorrectCount += 1
    }
  }

  $traceComplete = $false
  $routeHealthy = $true
  $routeErrors = @()
  if ($null -ne $trace) {
    $traceProps = @($trace.PSObject.Properties.Name)
    $hasQuery = ($traceProps -contains "query_facts") -or ($traceProps -contains "query")
    $hasRoutes = $traceProps -contains "routes"
    $hasAdmitted = $traceProps -contains "admitted"
    $admittedRows = @(As-Array $trace.admitted)
    $admittedRowsComplete = $true
    foreach ($row in $admittedRows) {
      $rowProps = @($row.PSObject.Properties.Name)
      $requiredTraceFields = @(
        "candidate_ref",
        "source_table",
        "source_type",
        "score_final",
        "admission_reason",
        "prompt_channel",
        "content_excerpt"
      )
      $missingTraceFields = @($requiredTraceFields | Where-Object { $rowProps -notcontains $_ })
      if ($missingTraceFields.Count -gt 0) {
        $admittedRowsComplete = $false
      }
    }
    $traceComplete = ($hasQuery -and $hasRoutes -and $hasAdmitted -and $admittedRowsComplete)
    foreach ($route in @(As-Array $trace.routes)) {
      $routeProps = @($route.PSObject.Properties.Name)
      foreach ($prop in $routeProps) {
        $propName = [string]$prop
        $value = $route.$prop
        if ($propName -match "error" -and -not [string]::IsNullOrWhiteSpace([string]$value)) {
          $routeHealthy = $false
          $routeErrors += "$propName=$value"
        }
      }
      if (($routeProps -contains "provider_status") -and ([string]$route.provider_status -eq "error")) {
        $routeHealthy = $false
        $routeErrors += "provider_status=error"
      }
    }
  } elseif ($properties -contains "trace") {
    $traceProps = @($case.trace.PSObject.Properties.Name)
    $hasQuery = ($traceProps -contains "query_facts") -or ($traceProps -contains "query")
    $traceComplete = ($hasQuery -and ($traceProps -contains "routes") -and ($traceProps -contains "admitted"))
  }

  if ($traceComplete) {
    $traceCompleteCount += 1
  }
  if ($routeHealthy) {
    $routeHealthyCount += 1
  }

  $caseResults += [ordered]@{
    case_id = [string]$case.case_id
    file = $caseFile.Name
    category = $category
    label_origin = $labelOrigin
    schema_valid = ($missing.Count -eq 0)
    expected_admitted_count = $expectedAdmitted.Count
    expected_forbidden_count = $expectedForbidden.Count
    expected_abstain = $expectedAbstain
    actual_admitted_count = $totalForCase
    useful_admitted_count = $usefulForCase
    required_ref_hit_count = $requiredHitsForCase
    forbidden_admission_count = $forbiddenForCase
    abstain_correct = $abstainCorrect
    trace_complete = $traceComplete
    route_healthy = $routeHealthy
    route_errors = $routeErrors
    trace_file = if ($null -ne $tracePath) { [string]$tracePath } else { $null }
    runner_state = $runnerState
  }
}

if ($totalAdmitted -gt 0) {
  $admissionPrecision = [Math]::Round(($usefulAdmitted / $totalAdmitted), 6)
} else {
  $admissionPrecision = $null
}

if ($caseFiles.Count -gt 0) {
  $traceCompleteness = [Math]::Round(($traceCompleteCount / $caseFiles.Count), 6)
  $routeHealth = [Math]::Round(($routeHealthyCount / $caseFiles.Count), 6)
} else {
  $traceCompleteness = 0
  $routeHealth = 0
}

if ($requiredRefTotalCount -gt 0) {
  $requiredRefRecall = [Math]::Round(($requiredRefHitCount / $requiredRefTotalCount), 6)
} else {
  $requiredRefRecall = $null
}

if ($abstainCaseCount -gt 0) {
  $abstentionCorrectness = [Math]::Round(($abstainCorrectCount / $abstainCaseCount), 6)
} else {
  $abstentionCorrectness = $null
}

$fixtureLabeledCount = $caseFiles.Count - $runtimeLabeledCaseCount

$status = "pass_placeholder"
if ($schemaErrors.Count -gt 0) {
  $status = "schema_error"
} elseif ($totalAdmitted -eq 0) {
  $status = "needs_runtime_trace_input"
} elseif ($admissionPrecision -lt 0.98 -or $requiredRefRecall -lt 0.90 -or $forbiddenAdmissionCount -gt 0 -or $traceCompleteness -lt 1.0 -or $routeHealth -lt 1.0 -or ($abstentionCorrectness -ne $null -and $abstentionCorrectness -lt 0.90)) {
  $status = "fail"
} elseif ($caseFiles.Count -lt 10) {
  $status = "needs_more_cases"
} elseif ($caseFiles.Count -lt 50) {
  $status = "pass_under_sampled"
} elseif ($runtimeLabeledCaseCount -ge 50) {
  $status = "pass_98_gate"
} elseif ($fixtureLabeledCount -ge 50) {
  $status = "pass_fixture_gate"
} else {
  $status = "needs_real_runtime_cases"
}

$result = [ordered]@{
  eval_name = "recall_admission_eval_v0"
  generated_at = (Get-Date).ToString("o")
  status = $status
  scope = "runtime trace comparison when traces are present; no product code executed"
  case_count = $caseFiles.Count
  minimum_case_count_for_scaffold = 10
  minimum_real_case_count_for_98_claim = 50
  threshold = [ordered]@{
    admission_precision = 0.98
    required_ref_recall = 0.90
    forbidden_admission_count = 0
    abstention_correctness = 0.90
    trace_completeness = 1.0
    route_health = 1.0
  }
  metrics = [ordered]@{
    useful_admitted = $usefulAdmitted
    total_admitted = $totalAdmitted
    admission_precision = $admissionPrecision
    required_ref_hits = $requiredRefHitCount
    required_ref_total = $requiredRefTotalCount
    required_ref_recall = $requiredRefRecall
    forbidden_admission_count = $forbiddenAdmissionCount
    abstain_case_count = $abstainCaseCount
    abstain_correct_count = $abstainCorrectCount
    abstention_correctness = $abstentionCorrectness
    trace_complete_count = $traceCompleteCount
    trace_completeness = $traceCompleteness
    route_healthy_count = $routeHealthyCount
    route_health = $routeHealth
    runtime_labeled_case_count = $runtimeLabeledCaseCount
    fixture_labeled_count = $fixtureLabeledCount
  }
  category_counts = $categoryCounts
  schema_errors = $schemaErrors
  cases = $caseResults
}

$json = $result | ConvertTo-Json -Depth 8
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8NoBom)
Write-Output $json

if ($status -eq "schema_error" -or $status -eq "fail") {
  exit 1
}

exit 0
