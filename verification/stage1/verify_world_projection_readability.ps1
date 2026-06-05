# Compatibility wrapper.
# The old RP-3 readability check rewarded ref-only world files. The canonical
# check is now content-contract based: read/grep/glob must see OCR facts directly.

$script = Join-Path $PSScriptRoot "verify_world_projection_content_contract.ps1"
& $script
exit $LASTEXITCODE
