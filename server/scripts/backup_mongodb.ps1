$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $PSScriptRoot 'mongo_locate.ps1')
$properties = @{}
Get-Content -LiteralPath (Join-Path $root 'server.properties') | ForEach-Object { if ($_ -match '^\s*([^#;=]+)=(.*)$') { $properties[$matches[1].Trim()] = $matches[2].Trim() } }
$uri = $env:NRO_MONGODB_URI
if (-not $uri) { $uri = $properties['database.mongodb_uri'] }
$database = $env:NRO_MONGODB_DATABASE
if (-not $database) { $database = $properties['database.mongodb_name'] }
if (-not $uri -or $database -notmatch '^[a-zA-Z0-9_-]+$') { throw 'Invalid MongoDB connection configuration.' }
$folder = Join-Path $root 'backups'
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$env:NRO_MONGODB_BACKUP_PATH = Join-Path $folder ('mongodb-' + (Get-Date -Format 'yyyyMMdd-HHmmss-ffff') + '.ejson')
$shell = Find-MongoshExecutable -RootDir $root
if (-not $shell) { throw 'mongosh.exe not found. Run SetupNewServer.bat first.' }
& $shell --quiet --norc $uri --eval "db = db.getSiblingDB('$database')" --file (Join-Path $PSScriptRoot 'mongodb_snapshot.js')
if ($LASTEXITCODE -ne 0) { throw 'MongoDB backup failed.' }
Write-Host "[Backup] Saved snapshot: $env:NRO_MONGODB_BACKUP_PATH"
