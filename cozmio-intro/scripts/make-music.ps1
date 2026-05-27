# Synthesize a 30s ambient pad locally (no network).
# 4 sine harmonics in a calm minor 7th chord (A2-E3-G3-C4 ≈ Am7),
# slow tremolo, lowpass, gentle reverb, fade in/out.
#
# Output: public/audio/pad.mp3
$ErrorActionPreference = "Stop"
$outDir = "$PSScriptRoot\..\public\audio"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$out = Join-Path $outDir "pad.mp3"

# Notes (Hz): A2=110, E3=164.81, G3=196, C4=261.63
$expr = "0.18*sin(2*PI*110*t) + 0.14*sin(2*PI*164.81*t) + 0.12*sin(2*PI*196*t) + 0.09*sin(2*PI*261.63*t)"

ffmpeg -hide_banner -loglevel error -y `
  -f lavfi -i "aevalsrc=$expr`:s=44100:d=31" `
  -af "tremolo=f=0.25:d=0.35,lowpass=f=2200,aecho=0.6:0.55:600|1100:0.35|0.25,volume=0.55,afade=t=in:st=0:d=2,afade=t=out:st=28:d=2.5" `
  -ac 2 -b:a 192k $out

if (Test-Path $out) {
  $size = (Get-Item $out).Length
  Write-Host "ok: $out ($size bytes)"
} else {
  Write-Error "failed to generate $out"
  exit 1
}
