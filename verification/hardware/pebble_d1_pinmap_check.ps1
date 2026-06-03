<#
.SYNOPSIS
  Verify pinmap consistency across pinmap.md, wiring_table_d1.md, and pebble_pins.h.
.DESCRIPTION
  Checks:
  1. Required GPIOs appear in all three files.
  2. Strapping pins (GPIO0/3/45/46) are NOT assigned to peripherals.
  3. RGB LED is GPIO38 in docs and firmware.
  4. I2S pins (12/13/14) are consistent.
  5. SPI pins (10/11/15/16) are consistent.
.NOTES
  Exit 0 = PASS, Exit 1 = FAIL.
#>

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Resolve-Path (Join-Path $scriptDir "..\..")

$pinmapPath    = Join-Path $repoRoot "hardware\cozmio-pebble\pinmap.md"
$wiringPath    = Join-Path $repoRoot "hardware\cozmio-pebble\wiring_table_d1.md"
$pinsHeaderPath = Join-Path $repoRoot "hardware\cozmio-pebble\firmware\pebble-d1\include\pebble_pins.h"

$failures = @()

function Check-FileExists($path, $label) {
    if (-not (Test-Path $path)) {
        $script:failures += "MISSING: $label at $path"
        return $false
    }
    return $true
}

$ok1 = Check-FileExists $pinmapPath "pinmap.md"
$ok2 = Check-FileExists $wiringPath "wiring_table_d1.md"
$ok3 = Check-FileExists $pinsHeaderPath "pebble_pins.h"

if (-not ($ok1 -and $ok2 -and $ok3)) {
    Write-Host "FAIL pinmap_check"
    $failures | ForEach-Object { Write-Host "  [ERROR] $_" }
    exit 1
}

$pinmapContent = Get-Content $pinmapPath -Raw
$wiringContent = Get-Content $wiringPath -Raw
$pinsContent   = Get-Content $pinsHeaderPath -Raw

# --- Check 1: Required GPIOs present in all three files ---
$requiredGpios = @(4, 5, 38, 17, 1, 2, 21, 12, 13, 14, 10, 11, 15, 16)

foreach ($gpio in $requiredGpios) {
    $pattern = "GPIO$gpio\b"
    $inPinmap  = $pinmapContent  -match $pattern
    $inWiring  = $wiringContent  -match $pattern
    # For firmware header, check #define with value = gpio number
    $fwPattern = "#define\s+PIN_\w+\s+$gpio\b"
    $inFirmware = $pinsContent -match $fwPattern

    if (-not $inPinmap)  { $failures += "GPIO$gpio missing in pinmap.md" }
    if (-not $inWiring)  { $failures += "GPIO$gpio missing in wiring_table_d1.md" }
    if (-not $inFirmware){ $failures += "GPIO$gpio missing in pebble_pins.h" }
}

# --- Check 2: Strapping pins NOT used ---
$strappingPins = @(0, 3, 45, 46)
foreach ($gpio in $strappingPins) {
    # In pebble_pins.h, a #define with value matching the strapping pin is a violation
    $fwPattern = "#define\s+PIN_\w+\s+$gpio\b"
    if ($pinsContent -match $fwPattern) {
        $failures += "Strapping GPIO$gpio is assigned in pebble_pins.h (must not be used)"
    }
}

# --- Check 3: RGB is GPIO38 ---
$rgbInPinmap = $pinmapContent -match "RGB.*GPIO38|GPIO38.*RGB"
$rgbInWiring = $wiringContent -match "GPIO38"
$rgbInFw     = $pinsContent -match "#define\s+PIN_RGB_LED\s+38\b"

if (-not $rgbInPinmap) { $failures += "RGB LED not GPIO38 in pinmap.md" }
if (-not $rgbInWiring) { $failures += "RGB LED not GPIO38 in wiring_table_d1.md" }
if (-not $rgbInFw)     { $failures += "RGB LED not GPIO38 in pebble_pins.h" }

# --- Check 4: GPIO18 must NOT appear (old RGB pin) ---
if ($pinmapContent -match "GPIO18" -and $pinmapContent -match "RGB.*GPIO18|GPIO18.*RGB") {
    $failures += "GPIO18 still referenced as RGB pin in pinmap.md (should be GPIO38)"
}
if ($pinsContent -match "PIN_RGB_LED\s+18\b") {
    $failures += "PIN_RGB_LED is 18 in pebble_pins.h (should be 38)"
}

# --- Output ---
if ($failures.Count -eq 0) {
    Write-Host "PASS pinmap_consistent"
    Write-Host "  Checked $($requiredGpios.Count) required GPIOs across 3 files"
    Write-Host "  Strapping pins (0/3/45/46): clean"
    Write-Host "  RGB LED: GPIO38 confirmed"
    exit 0
} else {
    Write-Host "FAIL pinmap_check ($($failures.Count) issues)"
    $failures | ForEach-Object { Write-Host "  [ERROR] $_" }
    exit 1
}
