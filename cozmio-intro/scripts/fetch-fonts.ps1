# Fetch the InterVariable woff2 into public/fonts/.
# Run once; renders are offline after that.
$ErrorActionPreference = "Stop"
$out = "$PSScriptRoot\..\public\fonts"
$dest = Join-Path $out "InterVariable.woff2"
New-Item -ItemType Directory -Path $out -Force | Out-Null
if (Test-Path $dest) {
  Write-Host "already have $dest"
  exit 0
}
Write-Host "downloading InterVariable -> $dest"
Invoke-WebRequest -Uri "https://rsms.me/inter/font-files/InterVariable.woff2" `
  -OutFile $dest -UseBasicParsing -TimeoutSec 60
$size = (Get-Item $dest).Length
Write-Host "  $size bytes"
Write-Host "done."
