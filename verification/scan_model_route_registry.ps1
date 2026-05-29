#!/usr/bin/env pwsh
# scan_model_route_registry.ps1 — Static verification for unified model routing.
# Checks:
#   1. config.rs contains providers / model_routes / agent_routes fields
#   2. model_route_registry.rs exists
#   3. agent_model_router.rs exists
#   4. provider.rs contains create_provider_from_snapshot
#   5. session.rs uses create_provider_from_snapshot (not direct create_provider)
#   6. main.rs curator spawn uses AgentModelRouter

$ErrorActionPreference = "Stop"
$repo = Split-Path $PSScriptRoot
$src = Join-Path $repo "cozmio\src-tauri\src"

$fail = 0

function Check($name, $condition) {
    if ($condition) {
        Write-Host "PASS: $name" -ForegroundColor Green
    } else {
        Write-Host "FAIL: $name" -ForegroundColor Red
        $script:fail++
    }
}

# 1. config.rs has new fields
$configContent = Get-Content (Join-Path $src "config.rs") -Raw
Check "config.rs has providers field" ($configContent -match "pub providers.*HashMap")
Check "config.rs has model_routes field" ($configContent -match "pub model_routes.*HashMap")
Check "config.rs has agent_routes field" ($configContent -match "pub agent_routes.*AgentRoutesConfig")

# 2. model_route_registry.rs exists
Check "model_route_registry.rs exists" (Test-Path (Join-Path $src "model_route_registry.rs"))

# 3. agent_model_router.rs exists
Check "agent_model_router.rs exists" (Test-Path (Join-Path $src "agent_model_router.rs"))

# 4. provider.rs has create_provider_from_snapshot
$providerContent = Get-Content (Join-Path $src "recall_agent\provider.rs") -Raw
Check "provider.rs has create_provider_from_snapshot" ($providerContent -match "pub fn create_provider_from_snapshot")

# 5. session.rs uses create_provider_from_snapshot
$sessionContent = Get-Content (Join-Path $src "recall_agent\session.rs") -Raw
Check "session.rs imports create_provider_from_snapshot" ($sessionContent -match "create_provider_from_snapshot")
Check "session.rs calls create_provider_from_snapshot" ($sessionContent -match "create_provider_from_snapshot\(&snapshot")

# 6. main.rs curator spawn uses AgentModelRouter
$mainContent = Get-Content (Join-Path $src "main.rs") -Raw
Check "main.rs curator uses AgentModelRouter" ($mainContent -match "AgentModelRouter::new")
Check "main.rs curator logs [model_route]" ($mainContent -match 'router\.log_route\("memory_curator"\)')

# 7. lib.rs declares both modules
$libContent = Get-Content (Join-Path $src "lib.rs") -Raw
Check "lib.rs declares model_route_registry" ($libContent -match "pub mod model_route_registry")
Check "lib.rs declares agent_model_router" ($libContent -match "pub mod agent_model_router")

if ($fail -gt 0) {
    Write-Host "`n$fail check(s) FAILED" -ForegroundColor Red
    exit 1
} else {
    Write-Host "`nAll checks PASSED" -ForegroundColor Green
    exit 0
}
