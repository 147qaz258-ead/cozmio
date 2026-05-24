[CmdletBinding()]
param(
    [string]$EnvName = "cozmio-ocr-gpu",
    [string]$PythonVersion = "3.12",
    [string]$PaddleVersion = "3.2.2",
    [string]$PaddleCudaIndex = "cu126",
    [string]$PaddleOcrPackage = "paddleocr",
    [switch]$SkipInstall,
    [switch]$VerifyOnly,
    [switch]$PreferMamba
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir
$VerificationDir = Join-Path $RepoRoot "verification\ocr_runtime"
$ResultPath = Join-Path $VerificationDir "gpu_install_result.json"
$PythonPathFile = Join-Path $VerificationDir "gpu_python_path.txt"
$NoInstall = [bool]($SkipInstall -or $VerifyOnly)

$CommandsAttempted = New-Object System.Collections.Generic.List[object]
$InstalledAnything = $false

function ConvertTo-CommandLine {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$ArgumentList = @()
    )

    $parts = @($FilePath) + $ArgumentList
    return ($parts | ForEach-Object {
        if ($_ -match '[\s"`]') {
            '"' + ($_ -replace '"', '\"') + '"'
        } else {
            $_
        }
    }) -join " "
}

function Get-TailText {
    param(
        [object[]]$Lines,
        [int]$MaxChars = 1200
    )

    $text = ($Lines | ForEach-Object { [string]$_ }) -join "`n"
    if ($text.Length -le $MaxChars) {
        return $text
    }
    return $text.Substring($text.Length - $MaxChars)
}

function Invoke-LoggedCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$ArgumentList = @(),
        [switch]$AllowFailure
    )

    $commandLine = ConvertTo-CommandLine -FilePath $FilePath -ArgumentList $ArgumentList
    $output = @()
    $exitCode = $null

    try {
        $output = & $FilePath @ArgumentList 2>&1
        if ($null -eq $LASTEXITCODE) {
            $exitCode = 0
        } else {
            $exitCode = [int]$LASTEXITCODE
        }
    } catch {
        $output += $_.Exception.Message
        if ($null -eq $LASTEXITCODE) {
            $exitCode = 1
        } else {
            $exitCode = [int]$LASTEXITCODE
        }
    }

    $record = [ordered]@{
        command = $commandLine
        exit_code = $exitCode
        output_tail = Get-TailText -Lines $output
    }
    $CommandsAttempted.Add([pscustomobject]$record) | Out-Null

    if (($exitCode -ne 0) -and (-not $AllowFailure)) {
        throw "Command failed with exit code ${exitCode}: ${commandLine}`n$(Get-TailText -Lines $output)"
    }

    return [pscustomobject]@{
        ExitCode = $exitCode
        Output = (($output | ForEach-Object { [string]$_ }) -join "`n")
    }
}

function Find-EnvManager {
    $candidateNames = if ($PreferMamba) { @("mamba", "conda") } else { @("conda", "mamba") }

    foreach ($name in $candidateNames) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if ($null -ne $cmd) {
            return [pscustomobject]@{
                Name = $name
                Path = $cmd.Source
            }
        }
    }

    $candidatePaths = @(
        $env:CONDA_EXE,
        "D:\app\Anaconda\Scripts\conda.exe",
        "D:\app\Anaconda\condabin\conda.bat",
        (Join-Path $env:USERPROFILE "anaconda3\Scripts\conda.exe"),
        (Join-Path $env:USERPROFILE "miniconda3\Scripts\conda.exe"),
        (Join-Path $env:USERPROFILE "mambaforge\Scripts\mamba.exe")
    ) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }

    foreach ($path in $candidatePaths) {
        if (Test-Path -LiteralPath $path) {
            return [pscustomobject]@{
                Name = if ((Split-Path -Leaf $path) -match "mamba") { "mamba" } else { "conda" }
                Path = $path
            }
        }
    }

    return $null
}

function Get-ExistingVenvPythonPath {
    $candidatePaths = @()

    if (Test-Path -LiteralPath $PythonPathFile) {
        $raw = (Get-Content -LiteralPath $PythonPathFile -Raw).Trim()
        if (-not [string]::IsNullOrWhiteSpace($raw)) {
            $candidatePaths += $raw
        }
    }

    $candidatePaths += @(
        (Join-Path $VerificationDir "venv-gpu\Scripts\python.exe"),
        (Join-Path $RepoRoot ".venv-ocr-gpu\Scripts\python.exe")
    )

    foreach ($path in $candidatePaths) {
        if ((-not [string]::IsNullOrWhiteSpace($path)) -and (Test-Path -LiteralPath $path)) {
            return (Resolve-Path -LiteralPath $path).Path
        }
    }

    return $null
}

function Write-Result {
    param(
        [Parameter(Mandatory = $true)][string]$Status,
        [object]$PythonPath = $null,
        [object]$CompiledWithCuda = $null,
        [object]$CudaDeviceCount = $null,
        [object]$ErrorSummary = $null,
        [object]$Extra = $null
    )

    New-Item -ItemType Directory -Force -Path $VerificationDir | Out-Null

    $result = [ordered]@{
        status = $Status
        env_name = $EnvName
        python_path = if ($null -eq $PythonPath) { $null } else { [string]$PythonPath }
        compiled_with_cuda = $CompiledWithCuda
        cuda_device_count = $CudaDeviceCount
        commands_attempted = @($CommandsAttempted.ToArray())
        error_summary = if ($null -eq $ErrorSummary) { $null } else { [string]$ErrorSummary }
        installed_anything = $InstalledAnything
        verify_only = [bool]$VerifyOnly
        skip_install = [bool]$SkipInstall
        official_install = [ordered]@{
            python_version = $PythonVersion
            paddle_package = "paddlepaddle-gpu==$PaddleVersion"
            paddle_cuda_index = $PaddleCudaIndex
            paddle_index_url = "https://www.paddlepaddle.org.cn/packages/stable/$PaddleCudaIndex/"
            paddleocr_package = $PaddleOcrPackage
            notes = "Default uses PaddlePaddle Windows GPU pip guidance for the cu126 stable wheel. PaddleOCR is installed from PyPI as documented by PaddleOCR."
            sources = @(
                "https://www.paddlepaddle.org.cn/documentation/docs/en/install/pip/windows-pip_en.html",
                "https://www.paddleocr.ai/latest/en/version3.x/installation.html"
            )
        }
        generated_at = (Get-Date).ToUniversalTime().ToString("o")
    }

    if ($null -ne $Extra) {
        $result.extra = $Extra
    }

    $json = $result | ConvertTo-Json -Depth 8
    Set-Content -LiteralPath $ResultPath -Value $json -Encoding UTF8
}

function Get-CondaEnvPythonPath {
    param(
        [Parameter(Mandatory = $true)]$Manager
    )

    $info = Invoke-LoggedCommand -FilePath $Manager.Path -ArgumentList @("env", "list", "--json")
    $parsed = $info.Output | ConvertFrom-Json

    foreach ($envPath in $parsed.envs) {
        if ((Split-Path -Leaf $envPath) -eq $EnvName) {
            $python = Join-Path $envPath "python.exe"
            if (Test-Path -LiteralPath $python) {
                return $python
            }
        }
    }

    return $null
}

function Test-BaseEnvironment {
    param(
        [Parameter(Mandatory = $true)]$Manager,
        [Parameter(Mandatory = $true)][string]$PythonPath
    )

    $baseInfo = Invoke-LoggedCommand -FilePath $Manager.Path -ArgumentList @("info", "--base") -AllowFailure
    if ($baseInfo.ExitCode -ne 0) {
        return
    }

    $basePath = ($baseInfo.Output -split "`r?`n" | Select-Object -First 1).Trim()
    if ([string]::IsNullOrWhiteSpace($basePath)) {
        return
    }

    $basePython = Join-Path $basePath "python.exe"
    if ((Test-Path -LiteralPath $basePython) -and ((Resolve-Path -LiteralPath $basePython).Path -eq (Resolve-Path -LiteralPath $PythonPath).Path)) {
        throw "Refusing to use base Anaconda Python for OCR GPU verification: $PythonPath"
    }
}

function Ensure-GpuEnvironment {
    param(
        [Parameter(Mandatory = $true)]$Manager
    )

    $python = Get-CondaEnvPythonPath -Manager $Manager
    if ($null -eq $python) {
        if ($NoInstall) {
            throw "Environment '$EnvName' does not exist and install is disabled by -VerifyOnly/-SkipInstall."
        }

        Invoke-LoggedCommand -FilePath $Manager.Path -ArgumentList @(
            "create",
            "-y",
            "-n",
            $EnvName,
            "python=$PythonVersion",
            "pip"
        ) | Out-Null
        $script:InstalledAnything = $true
        $python = Get-CondaEnvPythonPath -Manager $Manager
    }

    if ($null -eq $python) {
        throw "Unable to resolve Python path for environment '$EnvName'."
    }

    Test-BaseEnvironment -Manager $Manager -PythonPath $python
    return $python
}

function Install-GpuPackages {
    param(
        [Parameter(Mandatory = $true)][string]$PythonPath
    )

    if ($NoInstall) {
        return
    }

    Invoke-LoggedCommand -FilePath $PythonPath -ArgumentList @(
        "-m",
        "pip",
        "install",
        "--upgrade",
        "pip",
        "setuptools",
        "wheel"
    ) | Out-Null

    Invoke-LoggedCommand -FilePath $PythonPath -ArgumentList @(
        "-m",
        "pip",
        "install",
        "--upgrade",
        "paddlepaddle-gpu==$PaddleVersion",
        "-i",
        "https://www.paddlepaddle.org.cn/packages/stable/$PaddleCudaIndex/"
    ) | Out-Null

    Invoke-LoggedCommand -FilePath $PythonPath -ArgumentList @(
        "-m",
        "pip",
        "install",
        "--upgrade",
        $PaddleOcrPackage
    ) | Out-Null

    $script:InstalledAnything = $true
}

function Invoke-GpuVerification {
    param(
        [Parameter(Mandatory = $true)][string]$PythonPath
    )

    $verifyCode = @'
import json
import traceback
import sys

result = {
    "import_paddle": False,
    "paddle_version": None,
    "compiled_with_cuda": None,
    "cuda_device_count": None,
    "ocr_init_ok": False,
    "error": None,
}

try:
    with __import__("contextlib").redirect_stdout(sys.stderr):
        import paddle
    result["import_paddle"] = True
    result["paddle_version"] = getattr(paddle, "__version__", None)
    result["compiled_with_cuda"] = bool(paddle.device.is_compiled_with_cuda())
    result["cuda_device_count"] = int(paddle.device.cuda.device_count())
    try:
        with __import__("contextlib").redirect_stdout(sys.stderr):
            from paddleocr import PaddleOCR
            PaddleOCR(use_angle_cls=True, lang="ch", use_gpu=True, show_log=False)
        result["ocr_init_ok"] = True
    except Exception:
        result["error"] = "PaddleOCR GPU init failed:\n" + traceback.format_exc()
except Exception:
    result["error"] = "paddle import or CUDA probe failed:\n" + traceback.format_exc()

print("COZMIO_GPU_VERIFY_JSON_START")
print(json.dumps(result, ensure_ascii=False))
print("COZMIO_GPU_VERIFY_JSON_END")

if not result["import_paddle"] or not result["compiled_with_cuda"] or result["cuda_device_count"] < 1 or not result["ocr_init_ok"]:
    raise SystemExit(2)
'@

    $verifyScript = Join-Path $VerificationDir ".gpu_verify_tmp.py"
    Set-Content -LiteralPath $verifyScript -Value $verifyCode -Encoding UTF8
    try {
        $probe = Invoke-LoggedCommand -FilePath $PythonPath -ArgumentList @($verifyScript) -AllowFailure
    } finally {
        Remove-Item -LiteralPath $verifyScript -Force -ErrorAction SilentlyContinue
    }
    $match = [regex]::Match($probe.Output, "COZMIO_GPU_VERIFY_JSON_START\s*(\{.*?\})\s*COZMIO_GPU_VERIFY_JSON_END", [System.Text.RegularExpressions.RegexOptions]::Singleline)

    if (-not $match.Success) {
        throw "GPU verification did not emit parseable JSON. Output tail: $(Get-TailText -Lines @($probe.Output))"
    }

    $parsed = $match.Groups[1].Value | ConvertFrom-Json
    return [pscustomobject]@{
        ExitCode = $probe.ExitCode
        ImportPaddle = [bool]$parsed.import_paddle
        PaddleVersion = $parsed.paddle_version
        CompiledWithCuda = [bool]$parsed.compiled_with_cuda
        CudaDeviceCount = [int]$parsed.cuda_device_count
        OcrInitOk = [bool]$parsed.ocr_init_ok
        Error = $parsed.error
    }
}

try {
    New-Item -ItemType Directory -Force -Path $VerificationDir | Out-Null

    if (Test-Path -LiteralPath $PythonPathFile) {
        Remove-Item -LiteralPath $PythonPathFile -Force
    }

    $existingPython = Get-ExistingVenvPythonPath
    if ($null -ne $existingPython) {
        $pythonPath = $existingPython
        $manager = [pscustomobject]@{
            Name = "existing-venv"
            Path = $null
        }
    } else {
        $manager = Find-EnvManager
        if ($null -eq $manager) {
            Write-Result -Status "error" -ErrorSummary "Neither conda/mamba nor verification\ocr_runtime\venv-gpu was found. Install Anaconda/Miniconda/Mambaforge, or create the local uv venv first."
            exit 1
        }

        Invoke-LoggedCommand -FilePath $manager.Path -ArgumentList @("--version") -AllowFailure | Out-Null
        $pythonPath = Ensure-GpuEnvironment -Manager $manager
    }

    Install-GpuPackages -PythonPath $pythonPath
    $verification = Invoke-GpuVerification -PythonPath $pythonPath

    if ($verification.ExitCode -eq 0 -and $verification.CompiledWithCuda -and $verification.CudaDeviceCount -ge 1 -and $verification.OcrInitOk) {
        Set-Content -LiteralPath $PythonPathFile -Value $pythonPath -Encoding ASCII
        Write-Result `
            -Status "success" `
            -PythonPath $pythonPath `
            -CompiledWithCuda $verification.CompiledWithCuda `
            -CudaDeviceCount $verification.CudaDeviceCount `
            -Extra ([ordered]@{
                paddle_version = $verification.PaddleVersion
                ocr_init_ok = $verification.OcrInitOk
                env_manager = $manager.Name
            })
        Write-Host "GPU PaddleOCR environment verified: $pythonPath"
        exit 0
    }

    $summary = "GPU verification failed."
    if (-not [string]::IsNullOrWhiteSpace($verification.Error)) {
        $summary = $verification.Error
    } elseif (-not $verification.CompiledWithCuda) {
        $summary = "Paddle imported, but paddle.device.is_compiled_with_cuda() returned false."
    } elseif ($verification.CudaDeviceCount -lt 1) {
        $summary = "Paddle is CUDA-compiled, but CUDA device count is less than 1."
    } elseif (-not $verification.OcrInitOk) {
        $summary = "PaddleOCR GPU init failed (could not allocate GPU memory or model download failed)."
    }

    Write-Result `
        -Status "error" `
        -PythonPath $pythonPath `
        -CompiledWithCuda $verification.CompiledWithCuda `
        -CudaDeviceCount $verification.CudaDeviceCount `
        -ErrorSummary $summary `
        -Extra ([ordered]@{
            paddle_version = $verification.PaddleVersion
            ocr_init_ok = $verification.OcrInitOk
            env_manager = $manager.Name
        })
    exit 2
} catch {
    $pythonPathForResult = $null
    if (Get-Variable -Name pythonPath -Scope Local -ErrorAction SilentlyContinue) {
        $pythonPathForResult = $pythonPath
    }

    Write-Result `
        -Status "error" `
        -PythonPath $pythonPathForResult `
        -ErrorSummary $_.Exception.Message
    Write-Error $_.Exception.Message
    exit 1
}
