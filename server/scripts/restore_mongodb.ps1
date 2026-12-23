param(
    [string]$BackupFile = '',
    [switch]$Force,
    [switch]$GameDataOnly,
    [switch]$ChooseMode
)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $PSScriptRoot 'mongo_locate.ps1')

$properties = @{}
$propPath = Join-Path $root 'server.properties'
if (Test-Path -LiteralPath $propPath -PathType Leaf) {
    Get-Content -LiteralPath $propPath | ForEach-Object {
        if ($_ -match '^\s*([^#;=]+)=(.*)$') {
            $properties[$matches[1].Trim()] = $matches[2].Trim()
        }
    }
}

$uri = $env:NRO_MONGODB_URI
if (-not $uri) { $uri = $properties['database.mongodb_uri'] }
if (-not $uri) { $uri = 'mongodb://127.0.0.1:27018/?replicaSet=nro-rs' }

$database = $env:NRO_MONGODB_DATABASE
if (-not $database) { $database = $properties['database.mongodb_name'] }
if (-not $database) { $database = 'nrochill' }
if ($database -notmatch '^[a-zA-Z0-9_-]+$') {
    throw "Invalid MongoDB database name: $database"
}

if ($ChooseMode) {
    Write-Host "Database dich: $database"
    Write-Host '  [1] Cap nhat item, map, skill... Giu du lieu nguoi choi.'
    Write-Host '  [2] Nap toan bo snapshot cho database moi, chua co du lieu.'
    Write-Host '  [0] Huy.'
    switch ((Read-Host 'Chon che do import [1/2/0]').Trim()) {
        '1' { $GameDataOnly = $true }
        '2' { $GameDataOnly = $false }
        '0' { return }
        '' { return }
        default { throw 'Che do import khong hop le.' }
    }
}

if ($Force -and ($GameDataOnly -or $ChooseMode)) {
    throw 'Khong the ghi de database khi cap nhat du lieu game hoac chon che do import.'
}

if ($GameDataOnly -and [string]::IsNullOrWhiteSpace($BackupFile)) {
    if (-not $ChooseMode) { throw 'Cap nhat du lieu game can chi dinh file snapshot EJSON.' }
    $latestHint = Get-ChildItem -LiteralPath (Join-Path $root 'backups') -Filter 'mongodb-*.ejson' -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if ($latestHint) {
        Write-Host ("Snapshot moi nhat trong backups: " + $latestHint.Name)
        $inputPath = (Read-Host 'Dan duong dan snapshot EJSON (Enter = dung file moi nhat tren, go 0 = huy)').Trim().Trim('"')
        if ($inputPath -eq '0' -or $inputPath -ieq 'huy') { return }
        $BackupFile = if ([string]::IsNullOrWhiteSpace($inputPath)) { $latestHint.FullName } else { $inputPath }
    } else {
        $BackupFile = (Read-Host 'Dan duong dan snapshot EJSON tu ban game can nap (Enter = huy)').Trim().Trim('"')
        if (-not $BackupFile) { return }
    }
}
if ($ChooseMode -and -not $GameDataOnly -and [string]::IsNullOrWhiteSpace($BackupFile)) {
    $BackupFile = (Read-Host 'Dan duong dan snapshot EJSON (Enter = dung file moi nhat trong backups)').Trim().Trim('"')
}

if ([string]::IsNullOrWhiteSpace($BackupFile)) {
    $backupDir = Join-Path $root 'backups'
    if (Test-Path -LiteralPath $backupDir -PathType Container) {
        $latest = Get-ChildItem -LiteralPath $backupDir -Filter 'mongodb-*.ejson' -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTimeUtc -Descending |
            Select-Object -First 1
        if ($latest) { $BackupFile = $latest.FullName }
    }
}
if ([string]::IsNullOrWhiteSpace($BackupFile) -or -not (Test-Path -LiteralPath $BackupFile -PathType Leaf)) {
    throw "Backup EJSON file not found: $BackupFile"
}

$shell = Find-MongoshExecutable -RootDir $root
if (-not $shell) {
    throw 'mongosh.exe not found. Run SetupNewServer.bat first.'
}

$env:NRO_MONGODB_RESTORE_PATH = [IO.Path]::GetFullPath($BackupFile)
$env:NRO_MONGODB_RESTORE_FORCE = if ($Force) { '1' } else { '0' }
$env:NRO_MONGODB_RESTORE_GAME_DATA = if ($GameDataOnly) { '1' } else { '0' }
$env:NRO_MONGODB_RESTORE_REQUIRE_EMPTY = if ($ChooseMode -and -not $GameDataOnly) { '1' } else { '0' }

try {
    Write-Host "[Restore] Importing snapshot: $env:NRO_MONGODB_RESTORE_PATH -> $database"
    & $shell --quiet --norc $uri --eval "db = db.getSiblingDB('$database')" --file (Join-Path $PSScriptRoot 'mongodb_restore.js')
    if ($LASTEXITCODE -ne 0) { throw 'MongoDB restore failed.' }
} finally {
    Remove-Item Env:NRO_MONGODB_RESTORE_PATH,Env:NRO_MONGODB_RESTORE_FORCE,Env:NRO_MONGODB_RESTORE_GAME_DATA,Env:NRO_MONGODB_RESTORE_REQUIRE_EMPTY
}
