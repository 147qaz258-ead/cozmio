param(
  [string]$TraceDir = (Join-Path $env:LOCALAPPDATA "cozmio\memory\recall_traces"),
  [string]$OutputPath = (Join-Path $PSScriptRoot "runtime_trace_audit_latest.json"),
  [int]$Limit = 200,
  [int]$LabeledCaseCount = 0,
  [int]$MinimumRealCaseCountFor98Claim = 50
)

$ErrorActionPreference = "Stop"

function Read-JsonFile {
  param([string]$Path)
  try {
    return [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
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

function Add-Count {
  param(
    [hashtable]$Table,
    [string]$Key
  )
  if ([string]::IsNullOrWhiteSpace($Key)) {
    return
  }
  if (-not $Table.ContainsKey($Key)) {
    $Table[$Key] = 0
  }
  $Table[$Key] += 1
}

$traceFiles = @()
if (Test-Path -LiteralPath $TraceDir -PathType Container) {
  $traceFiles = @(
    Get-ChildItem -LiteralPath $TraceDir -Filter "runtime-recall-*.json" -File |
      Sort-Object LastWriteTime -Descending |
      Select-Object -First $Limit
  )
}

$traceCount = 0
$routeCount = 0
$routeFallbackOrErrorCount = 0
$vectorUnavailableRouteCount = 0
$admittedCount = 0
$tracesWithAdmissions = 0
$traceParseErrors = @()
$fallbackCounts = @{}
$routeNameCounts = @{}
$sourceTableCounts = @{}
$suspectedTestPollution = 0
$memoryDbUnavailableOnly = 0

foreach ($file in $traceFiles) {
  try {
    $trace = Read-JsonFile -Path $file.FullName
  } catch {
    $traceParseErrors += [ordered]@{
      file = $file.FullName
      error = $_.Exception.Message
    }
    continue
  }

  $traceCount += 1
  $routes = @(As-Array $trace.routes)
  $admitted = @(As-Array $trace.admitted)
  $routeCount += $routes.Count
  $admittedCount += $admitted.Count
  if ($admitted.Count -gt 0) {
    $tracesWithAdmissions += 1
  }

  $hasOnlyMemoryDbUnavailableRoutes = ($routes.Count -gt 0)
  $hasMemoryEventsUnavailable = $false
  foreach ($route in $routes) {
    $routeName = [string]$route.route_name
    $sourceTable = [string]$route.source_table
    $fallbackReason = [string]$route.fallback_reason

    Add-Count -Table $routeNameCounts -Key $routeName
    Add-Count -Table $sourceTableCounts -Key $sourceTable

    if (-not [string]::IsNullOrWhiteSpace($fallbackReason)) {
      $routeFallbackOrErrorCount += 1
      Add-Count -Table $fallbackCounts -Key $fallbackReason
    }
    if ($route.vector_available -eq $false) {
      $vectorUnavailableRouteCount += 1
    }
    if ($routeName -eq "memory_events_unavailable" -and $fallbackReason -eq "memory_db_unavailable") {
      $hasMemoryEventsUnavailable = $true
    }
    if ($fallbackReason -ne "memory_db_unavailable") {
      $hasOnlyMemoryDbUnavailableRoutes = $false
    }
  }

  if ($hasOnlyMemoryDbUnavailableRoutes) {
    $memoryDbUnavailableOnly += 1
  }

  # Mechanical heuristic only: tests often called prompt-context builders with db=None,
  # producing a memory_events_unavailable route and no admitted candidates.
  if ($hasMemoryEventsUnavailable -and $admitted.Count -eq 0) {
    $suspectedTestPollution += 1
  }
}

$topFallbacks = @(
  $fallbackCounts.GetEnumerator() |
    Sort-Object Value -Descending |
    ForEach-Object {
      [ordered]@{
        reason = $_.Key
        count = $_.Value
      }
    }
)

$routeNames = @(
  $routeNameCounts.GetEnumerator() |
    Sort-Object Value -Descending |
    ForEach-Object {
      [ordered]@{
        route_name = $_.Key
        count = $_.Value
      }
    }
)

$sourceTables = @(
  $sourceTableCounts.GetEnumerator() |
    Sort-Object Value -Descending |
    ForEach-Object {
      [ordered]@{
        source_table = $_.Key
        count = $_.Value
      }
    }
)

$activeRouteErrorFree = ($routeFallbackOrErrorCount -eq 0 -and $traceParseErrors.Count -eq 0)
$canClaim98 = ($LabeledCaseCount -ge $MinimumRealCaseCountFor98Claim -and $activeRouteErrorFree)

$result = [ordered]@{
  audit_name = "runtime_recall_trace_audit"
  generated_at = (Get-Date).ToString("o")
  trace_source_dir = $TraceDir
  output_path = $OutputPath
  sample = [ordered]@{
    trace_count = $traceCount
    route_count = $routeCount
    route_fallback_or_error_count = $routeFallbackOrErrorCount
    vector_unavailable_route_count = $vectorUnavailableRouteCount
    admitted_count = $admittedCount
    traces_with_admissions = $tracesWithAdmissions
    suspected_test_pollution_count = $suspectedTestPollution
    memory_db_unavailable_only_trace_count = $memoryDbUnavailableOnly
    trace_parse_error_count = $traceParseErrors.Count
  }
  top_fallbacks = $topFallbacks
  route_names = $routeNames
  source_tables = $sourceTables
  suspected_test_pollution = [ordered]@{
    count = $suspectedTestPollution
    heuristic = "memory_events_unavailable + fallback_reason=memory_db_unavailable + admitted_count=0"
    interpretation = "mechanical suspicion only; not a semantic judgment"
  }
  quality_claim = [ordered]@{
    can_claim_98_percent = $canClaim98
    labeled_case_count = $LabeledCaseCount
    minimum_real_case_count_for_98_claim = $MinimumRealCaseCountFor98Claim
    active_route_error_free = $activeRouteErrorFree
    reason = if ($canClaim98) {
      "Route health is clean and labeled case count meets the configured minimum; semantic precision must still come from the labeled admission eval."
    } else {
      "Cannot claim 98% from route-health audit alone. Need enough labeled runtime cases and no active-source route errors."
    }
  }
  parse_errors = $traceParseErrors
}

$json = $result | ConvertTo-Json -Depth 8
$parent = Split-Path -Parent $OutputPath
if (-not [string]::IsNullOrWhiteSpace($parent)) {
  New-Item -ItemType Directory -Force -Path $parent | Out-Null
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($OutputPath, $json + [Environment]::NewLine, $utf8NoBom)
Write-Output $json
