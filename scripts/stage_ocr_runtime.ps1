param(
    [string]$SourceRuntime = "verification/ocr_runtime/venv-gpu",
    [string]$TargetRuntime = "cozmio/src-tauri/resources/ocr-runtime",
    [switch]$ProbeOnly,
    [switch]$Clean
)

$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
if ([System.IO.Path]::IsPathRooted($SourceRuntime)) {
    $source = Resolve-Path $SourceRuntime
} else {
    $source = Resolve-Path (Join-Path $repoRoot $SourceRuntime)
}
if ([System.IO.Path]::IsPathRooted($TargetRuntime)) {
    $target = $TargetRuntime
} else {
    $target = Join-Path $repoRoot $TargetRuntime
}
$daemon = Resolve-Path (Join-Path $repoRoot "scripts/paddle_ocr_daemon.py")

$python = Join-Path $source "Scripts/python.exe"
if (!(Test-Path -LiteralPath $python)) {
    throw "Python runtime not found at $python"
}

$probeArgs = @(
    "-u",
    $daemon,
    "--probe",
    "--json",
    "--backend-id",
    "paddle_gpu_736",
    "--device",
    "gpu:0",
    "--enable-mkldnn",
    "false",
    "--enable-hpi",
    "false",
    "--det-limit-side-len",
    "736"
)

Write-Host "Probing OCR runtime: $python"
& $python @probeArgs
if ($LASTEXITCODE -ne 0) {
    throw "OCR runtime probe failed with exit code $LASTEXITCODE"
}

if ($ProbeOnly) {
    Write-Host "ProbeOnly requested; not staging files."
    exit 0
}

if ($Clean -and (Test-Path -LiteralPath $target)) {
    $resolvedTarget = Resolve-Path -LiteralPath $target
    $resolvedRepo = Resolve-Path -LiteralPath $repoRoot
    if (!$resolvedTarget.Path.StartsWith($resolvedRepo.Path, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to delete target outside repo: $resolvedTarget"
    }
    Remove-Item -LiteralPath $resolvedTarget -Recurse -Force
}

New-Item -ItemType Directory -Force -Path $target | Out-Null
Set-Content -Path (Join-Path $target ".gitignore") -Encoding ASCII -Value @(
    "*",
    "!.gitignore",
    "!README.md"
)
Set-Content -Path (Join-Path $target "README.md") -Encoding ASCII -Value @(
    "# Cozmio OCR Runtime",
    "",
    "This directory is the product OCR runtime slot bundled by Tauri.",
    "",
    "The application looks here first in packaged builds, and expects:",
    "",
    "- `python.exe` or `Scripts/python.exe` on Windows",
    "- `python` or `bin/python` on Unix-like systems",
    "- `paddle_ocr_daemon.py`",
    "- the Python `Lib/site-packages` and native DLLs needed by PaddleOCR",
    "- any model cache required for offline startup",
    "",
    "The checked-in README keeps the resource directory present. Large runtime",
    "artifacts are staged locally for release builds and are not committed."
)

Write-Host "Staging OCR runtime from $source to $target"
robocopy $source $target /E /XD "__pycache__" ".pytest_cache" /XF "*.pyc" | Out-Host
$robocopyExit = $LASTEXITCODE
if ($robocopyExit -gt 7) {
    throw "robocopy failed with exit code $robocopyExit"
}

Copy-Item -LiteralPath $daemon -Destination (Join-Path $target "paddle_ocr_daemon.py") -Force

$manifest = [ordered]@{
    staged_at = (Get-Date).ToString("o")
    source_runtime = $source.Path
    python = "Scripts/python.exe"
    daemon = "paddle_ocr_daemon.py"
    backend_id = "paddle_gpu_736"
    device = "gpu:0"
}
$manifest | ConvertTo-Json -Depth 4 | Set-Content -Path (Join-Path $target "runtime_manifest.json") -Encoding UTF8

Write-Host "OCR runtime staged. Tauri bundle will include $TargetRuntime."
