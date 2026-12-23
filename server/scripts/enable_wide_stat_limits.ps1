$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$properties = @{}
Get-Content -LiteralPath (Join-Path $root 'server.properties') | ForEach-Object {
    if ($_ -match '^\s*([^#;=]+)=(.*)$') { $properties[$matches[1].Trim()] = $matches[2].Trim() }
}
$uri = $env:NRO_MONGODB_URI
if (-not $uri) { $uri = $properties['database.mongodb_uri'] }
$database = $env:NRO_MONGODB_DATABASE
if (-not $database) { $database = $properties['database.mongodb_name'] }
if (-not $uri -or $database -notmatch '^[a-zA-Z0-9_-]+$') { throw 'Invalid MongoDB configuration.' }
$shell = Get-Command mongosh.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $shell) { $shell = Join-Path $env:LOCALAPPDATA 'Programs\mongosh\mongosh.exe' }
$previousDatabase = $env:NRO_MONGODB_DATABASE
$folder = Join-Path $root 'backups'
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$env:NRO_MONGODB_DATABASE = $database
$env:NRO_APPLY_WIDE_STATS = '1'
$env:NRO_WIDE_STATS_BACKUP_PATH = Join-Path $folder ('power-limit-before-2T-' + (Get-Date -Format 'yyyyMMdd-HHmmss-ffff') + '.ejson')
try {
    & $shell --quiet --norc $uri --file (Join-Path $PSScriptRoot 'set_wide_stat_limits.js')
    if ($LASTEXITCODE -ne 0) { throw 'Stat-limit migration failed; inspect the backup and MongoDB state.' }
    Write-Host 'HP, KI and attack limits are 2,000,000,000,000 at every power level. Restart the game server to reload the catalog.'
} finally {
    $env:NRO_MONGODB_DATABASE = $previousDatabase
    Remove-Item Env:NRO_APPLY_WIDE_STATS -ErrorAction SilentlyContinue
    Remove-Item Env:NRO_WIDE_STATS_BACKUP_PATH -ErrorAction SilentlyContinue
}
