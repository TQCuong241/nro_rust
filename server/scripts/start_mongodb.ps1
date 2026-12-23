$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $PSScriptRoot 'mongo_locate.ps1')
$uri = $env:NRO_MONGODB_URI
if ([string]::IsNullOrWhiteSpace($uri)) {
    $line = Get-Content -LiteralPath (Join-Path $root 'server.properties') | Where-Object { $_ -match '^\s*database.mongodb_uri\s*=' } | Select-Object -Last 1
    if ($line) { $uri = ($line -split '=', 2)[1].Trim() }
}
if ([string]::IsNullOrWhiteSpace($uri)) { throw 'Configure database.mongodb_uri before starting MongoDB.' }
if ($uri -notmatch '^mongodb://127\.0\.0\.1:27018/\?replicaSet=nro-rs$') {
    Write-Host '[MongoDB] Custom endpoint: startup is managed externally; the application verifies it.'
    exit 0
}
$mongod = Find-MongodExecutable -RootDir $root
$shell = Find-MongoshExecutable -RootDir $root -MongodPath $mongod
if (-not $shell) { throw 'Install mongosh or run SetupNewServer.bat first.' }
function Test-MongoPort {
    $client = New-Object Net.Sockets.TcpClient
    try { return $client.ConnectAsync('127.0.0.1', 27018).Wait(500) -and $client.Connected } catch { return $false } finally { $client.Dispose() }
}
if (-not (Test-MongoPort)) {
    if (-not $mongod) { throw 'Install MongoDB Server, set NRO_MONGOD_PATH, or run SetupNewServer.bat.' }
    $data = Join-Path $root 'data\mongo-runtime'
    $logs = Join-Path $root 'logs'
    New-Item -ItemType Directory -Force -Path $data, $logs | Out-Null
    $arguments = @('--dbpath', ('"' + $data + '"'), '--logpath', ('"' + (Join-Path $logs 'mongodb.log') + '"'), '--logappend', '--replSet', 'nro-rs', '--bind_ip', '127.0.0.1', '--port', '27018', '--wiredTigerCacheSizeGB', '0.5')
    $process = Start-Process -FilePath $mongod -ArgumentList $arguments -WindowStyle Hidden -PassThru
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    while (-not (Test-MongoPort)) {
        if ($process.HasExited) { throw 'mongod exited; inspect logs\mongodb.log.' }
        if ([DateTime]::UtcNow -gt $deadline) { throw 'MongoDB did not open port 27018 in time.' }
        Start-Sleep -Milliseconds 200
    }
}
$script = @'
const admin = db.getSiblingDB('admin');
const hello = admin.runCommand({hello:1});
if (hello.setName && hello.setName !== 'nro-rs') throw new Error('Unexpected replica set on port 27018');
try { admin.runCommand({replSetGetStatus:1}); }
catch (error) {
  if (error.code !== 94) throw error;
  const result = admin.runCommand({replSetInitiate:{_id:'nro-rs',members:[{_id:0,host:'127.0.0.1:27018'}]}});
  if (!result.ok) throw new Error('Replica initialization failed');
}
const deadline = Date.now() + 30000;
while (true) {
  const status = admin.runCommand({hello:1});
  if (status.setName === 'nro-rs' && status.isWritablePrimary) break;
  if (Date.now() > deadline) throw new Error('MongoDB primary election timed out');
  sleep(200);
}
print('[MongoDB] Replica set nro-rs ready on 127.0.0.1:27018');
'@
& $shell --quiet --norc 'mongodb://127.0.0.1:27018/?directConnection=true&serverSelectionTimeoutMS=5000' --eval $script
if ($LASTEXITCODE -ne 0) { throw 'MongoDB replica set validation failed.' }
