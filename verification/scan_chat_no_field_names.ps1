# scan_chat_no_field_names.ps1
# Verifies Chat.js does not expose backend field names as UI labels.
# Checks textContent/innerHTML assignments for forbidden strings.

$ErrorActionPreference = 'Stop'
$chatPath = Join-Path $PSScriptRoot '..\cozmio\src-tauri\src\components\Chat.js'
if (-not (Test-Path $chatPath)) {
    Write-Host '[FAIL] Chat.js not found at expected path'
    exit 1
}

$content = Get-Content $chatPath -Raw

# Forbidden strings that must not appear as UI-visible text labels
# These are backend protocol field names / enum tags
$forbidden = @(
    'provider_ended',
    'error_kind',
    'thinking_delta',
    'content_delta',
    'tool_call_started',
    'tool_call_returned',
    'provider_raw_line',
    '[DONE]'
)

$failures = 0

# Check 1: These strings must not appear in textContent or innerHTML template literals
# We look for patterns like: .textContent = '...provider_ended...' or innerHTML = '...error_kind...'
foreach ($word in $forbidden) {
    # Look for the word appearing as a visible label in innerHTML or textContent assignments
    # Exclude: variable names (chunk.error_kind), comments, and the word only in dispatch logic
    $pattern = "(?:textContent|innerHTML)\s*=\s*[^;]*$([regex]::Escape($word))"
    $matches = [regex]::Matches($content, $pattern)
    if ($matches.Count -gt 0) {
        Write-Host "[FAIL] '$word' found in textContent/innerHTML assignment"
        $failures++
    }
}

# Check 2: Verify registries are imported
if ($content -notmatch 'import \{ getToolRenderer \}') {
    Write-Host '[FAIL] getToolRenderer not imported'
    $failures++
}
if ($content -notmatch 'import \{ getErrorRenderer \}') {
    Write-Host '[FAIL] getErrorRenderer not imported'
    $failures++
}

# Check 3: Verify displayMode exists
if ($content -notmatch 'displayMode') {
    Write-Host '[FAIL] displayMode variable not found'
    $failures++
}

# Check 4: Verify thinkingMode exists
if ($content -notmatch 'thinkingMode') {
    Write-Host '[FAIL] thinkingMode variable not found'
    $failures++
}

# Check 5: Verify ∴ is used (not ※)
if ($content -match '※') {
    Write-Host '[FAIL] Legacy thinking symbol ※ found (should be ∴)'
    $failures++
}
if ($content -notmatch '∴') {
    Write-Host '[FAIL] Thinking symbol ∴ not found'
    $failures++
}

# Check 6: Verify renderMarkdown exists
if ($content -notmatch 'function renderMarkdown') {
    Write-Host '[FAIL] renderMarkdown function not found'
    $failures++
}

if ($failures -eq 0) {
    Write-Host '[PASS] scan_chat_no_field_names: all 6 checks passed'
    exit 0
} else {
    Write-Host "[FAIL] scan_chat_no_field_names: $failures check(s) failed"
    exit 1
}
