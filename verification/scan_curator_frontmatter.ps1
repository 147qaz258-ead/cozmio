# scan_curator_frontmatter.ps1 — Static scan for RP-3 A-Mem frontmatter + evolution
# Checks: MdFrontmatter, MdLink, WriteMetadata, update_neighbor_metadata, process_memory_evolution, VALID_LINK_TYPES.

$ErrorActionPreference = 'Stop'
$srcDir = Join-Path $PSScriptRoot '..\cozmio\src-tauri\src\memory_curator'
$fail = 0

Write-Host '=== scan_curator_frontmatter ==='

# 1. MdFrontmatter struct in schema.rs
$schema = Get-Content (Join-Path $srcDir 'schema.rs') -Raw
if ($schema -match 'pub struct MdFrontmatter') {
    Write-Host '[PASS] MdFrontmatter struct found in schema.rs'
} else {
    Write-Host '[FAIL] MdFrontmatter struct NOT found in schema.rs'
    $fail++
}

# 2. MdLink struct in schema.rs
if ($schema -match 'pub struct MdLink') {
    Write-Host '[PASS] MdLink struct found in schema.rs'
} else {
    Write-Host '[FAIL] MdLink struct NOT found in schema.rs'
    $fail++
}

# 3. WriteMetadata struct in schema.rs
if ($schema -match 'pub struct WriteMetadata') {
    Write-Host '[PASS] WriteMetadata struct found in schema.rs'
} else {
    Write-Host '[FAIL] WriteMetadata struct NOT found in schema.rs'
    $fail++
}

# 4. VALID_LINK_TYPES constant in schema.rs
if ($schema -match 'VALID_LINK_TYPES') {
    Write-Host '[PASS] VALID_LINK_TYPES constant found in schema.rs'
} else {
    Write-Host '[FAIL] VALID_LINK_TYPES constant NOT found in schema.rs'
    $fail++
}

# 5. update_neighbor_metadata fn in storage.rs
$storage = Get-Content (Join-Path $srcDir 'storage.rs') -Raw
if ($storage -match 'fn update_neighbor_metadata') {
    Write-Host '[PASS] update_neighbor_metadata function found in storage.rs'
} else {
    Write-Host '[FAIL] update_neighbor_metadata function NOT found in storage.rs'
    $fail++
}

# 6. write_md_with_metadata fn in storage.rs
if ($storage -match 'fn write_md_with_metadata') {
    Write-Host '[PASS] write_md_with_metadata function found in storage.rs'
} else {
    Write-Host '[FAIL] write_md_with_metadata function NOT found in storage.rs'
    $fail++
}

# 7. parse_frontmatter fn in storage.rs
if ($storage -match 'fn parse_frontmatter') {
    Write-Host '[PASS] parse_frontmatter function found in storage.rs'
} else {
    Write-Host '[FAIL] parse_frontmatter function NOT found in storage.rs'
    $fail++
}

# 8. process_memory_evolution fn in reactor.rs
$reactor = Get-Content (Join-Path $srcDir 'reactor.rs') -Raw
if ($reactor -match 'fn process_memory_evolution') {
    Write-Host '[PASS] process_memory_evolution function found in reactor.rs'
} else {
    Write-Host '[FAIL] process_memory_evolution function NOT found in reactor.rs'
    $fail++
}

# 9. evolution_history struct in schema.rs
if ($schema -match 'pub struct EvolutionEntry') {
    Write-Host '[PASS] EvolutionEntry struct found in schema.rs'
} else {
    Write-Host '[FAIL] EvolutionEntry struct NOT found in schema.rs'
    $fail++
}

# 10. serde_yaml dependency in Cargo.toml
$cargo = Get-Content (Join-Path $PSScriptRoot '..\cozmio\src-tauri\Cargo.toml') -Raw
if ($cargo -match 'serde_yaml') {
    Write-Host '[PASS] serde_yaml dependency found in Cargo.toml'
} else {
    Write-Host '[FAIL] serde_yaml dependency NOT found in Cargo.toml'
    $fail++
}

if ($fail -gt 0) {
    Write-Host "`nResult: FAIL ($fail failures)"
    exit 1
} else {
    Write-Host "`nResult: PASS"
    exit 0
}
