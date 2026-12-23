param(
    [ValidateRange(1,256)][int]$Clients = 64,
    [ValidateRange(15,86400)][int]$Seconds = 75,
    [string]$DataDirectory,
    [string]$ReportPath,
    [ValidateRange(0,64)][int]$IoWorkers = 0,
    [ValidateRange(0,64)][int]$HandlerWorkers = 0,
    [switch]$Spread
)
$ErrorActionPreference = 'Stop'
$workspace = Split-Path -Parent $PSScriptRoot
if (-not $DataDirectory) { $DataDirectory = Join-Path $workspace 'data' }
$DataDirectory = (Resolve-Path -LiteralPath $DataDirectory).Path
foreach ($asset in @('mongodb/item_template.json','mongodb/map_template.json','map/tile_map_data')) {
    if (-not (Test-Path -LiteralPath (Join-Path $DataDirectory $asset))) {
        throw "Missing static test asset: $asset. Supply -DataDirectory with exported static catalogs plus map/update_data assets. This test never reads live players from MongoDB."
    }
}
if (-not $ReportPath) { $ReportPath = Join-Path $workspace 'logs/capacity-latest.json' }
$ReportPath = [System.IO.Path]::GetFullPath($ReportPath)
New-Item -ItemType Directory -Path (Split-Path -Parent $ReportPath) -Force | Out-Null
$values = @{
    NRO_CAPACITY_CLIENTS = "$Clients"
    NRO_CAPACITY_SECONDS = "$Seconds"
    NRO_CAPACITY_SPREAD = $(if ($Spread) { '1' } else { '0' })
    NRO_CAPACITY_DATA_DIRECTORY = $DataDirectory
    NRO_CAPACITY_REPORT = $ReportPath
}
if ($IoWorkers -gt 0) { $values.NRO_NETWORK_IO_WORKERS = "$IoWorkers" }
if ($HandlerWorkers -gt 0) { $values.NRO_NETWORK_HANDLER_WORKERS = "$HandlerWorkers" }
$original = @{}
foreach ($name in $values.Keys) {
    $original[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
    [Environment]::SetEnvironmentVariable($name, $values[$name], 'Process')
}
$result = 1
Push-Location -LiteralPath $workspace
try {
    Write-Host "Isolated loopback + memory test: clients=$Clients, seconds=$Seconds. No production server or MongoDB writes."
    & cargo test --release -p nro-server --lib encrypted_tcp_capacity_workload -- --ignored --nocapture --test-threads=1
    $result = $LASTEXITCODE
} finally {
    Pop-Location
    foreach ($name in $values.Keys) {
        [Environment]::SetEnvironmentVariable($name, $original[$name], 'Process')
    }
}
if ($result -ne 0) { throw "Capacity test failed with exit code $result" }
Write-Host "Report: $ReportPath. Synthetic loopback results are not a production CCU guarantee."
