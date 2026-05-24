# Repro script for RP-2: list_segments parse_failed investigation
# Runs against the live cozmio screen_memory HTTP server.

$tokenFile = "$env:LOCALAPPDATA\cozmio\api_token"
$endpointFile = "$env:LOCALAPPDATA\cozmio\api_endpoint"

if (-not (Test-Path $tokenFile)) { Write-Error "FAIL: $tokenFile not found"; exit 1 }
if (-not (Test-Path $endpointFile)) { Write-Error "FAIL: $endpointFile not found"; exit 1 }

$token = (Get-Content $tokenFile -Raw).Trim()
$endpoint = (Get-Content $endpointFile -Raw).Trim()

# Exact parameters from the production trace
$from_ts = 1701800600000
$to_ts = 1701800600000
$limit = 10
$url = "http://$endpoint/tools/list_segments?from_ts=$from_ts&to_ts=$to_ts&limit=$limit"

Write-Output "=== RP-2 Repro: list_segments parse_failed ==="
Write-Output "URL: $url"
Write-Output "Token prefix: $($token.Substring(0, [Math]::Min(8, $token.Length)))..."
Write-Output ""

try {
    $resp = Invoke-WebRequest -Uri $url `
        -Headers @{Authorization="Bearer $token"} `
        -TimeoutSec 10 `
        -UseBasicParsing `
        -SkipHttpErrorCheck

    Write-Output "STATUS: $($resp.StatusCode)"
    Write-Output "CONTENT-TYPE: $($resp.Headers['Content-Type'])"
    Write-Output "LENGTH: $($resp.RawContentLength)"
    Write-Output ""
    Write-Output "BODY-EXCERPT (first 500 chars):"
    $body = $resp.Content
    if ($body.Length -gt 500) { $body = $body.Substring(0, 500) }
    Write-Output $body
} catch {
    Write-Output "ERROR: $($_.Exception.Message)"
    Write-Output "TYPE: $($_.Exception.GetType().Name)"
}
