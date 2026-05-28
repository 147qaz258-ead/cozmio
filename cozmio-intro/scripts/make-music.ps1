# Synthesize a louder, richer ambient pad (~32s + tail).
# Two-layer minor-chord drone (Am9 voicing) + slow detune + soft saturation
# + light reverb + pad fade in/out. Target: mean ~ -16 dB, max -3 dB.
#
# Output: public/audio/pad.mp3
$ErrorActionPreference = "Stop"
$outDir = "$PSScriptRoot\..\public\audio"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$out = Join-Path $outDir "pad.mp3"

# Two-octave Am9 voicing:
#   Root layer:  A2 (110)  + E3 (164.81) + G3 (196)
#   Color layer: B3 (246.94) + C4 (261.63) + E4 (329.63)
$expr = "0.30*sin(2*PI*110*t) + 0.22*sin(2*PI*164.81*t) + 0.18*sin(2*PI*196*t) + 0.13*sin(2*PI*246.94*t) + 0.11*sin(2*PI*261.63*t) + 0.10*sin(2*PI*329.63*t)"

# Slight slow vibrato via two layers detuned, then mixed.
ffmpeg -hide_banner -loglevel error -y `
  -f lavfi -i "aevalsrc=$expr`:s=44100:d=33" `
  -af "asplit=2[a][b];[a]asetrate=44100*1.003,atempo=0.997[ah];[b]asetrate=44100*0.997,atempo=1.003[bh];[ah][bh]amix=inputs=2:duration=longest:normalize=0,tremolo=f=0.18:d=0.20,lowpass=f=2800,aecho=0.55:0.5:480|900:0.32|0.22,acompressor=threshold=0.15:ratio=4:attack=80:release=400:makeup=1.4,alimiter=limit=0.85,volume=1.6,afade=t=in:st=0:d=1.6,afade=t=out:st=30:d=2.6" `
  -ac 2 -ar 44100 -b:a 192k $out

if (-not (Test-Path $out)) { Write-Error "failed to generate $out"; exit 1 }
$size = (Get-Item $out).Length
Write-Host "ok: $out ($size bytes)"

# Sanity-check loudness so we know the pad is at the target level.
$probe = & ffmpeg -hide_banner -nostats -i $out -af volumedetect -f null NUL 2>&1
$probe | Select-String "mean_volume|max_volume" | ForEach-Object { Write-Host $_ }
