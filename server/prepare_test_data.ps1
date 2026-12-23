$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot 'data'
$destination = Join-Path $PSScriptRoot 'data-test'
$marker = Join-Path $destination '.test-mongodb-ready'
$databaseFile = Join-Path $destination '.mongodb-database'
$properties = @{}
Get-Content -LiteralPath (Join-Path $PSScriptRoot 'server.properties') | ForEach-Object { if ($_ -match '^\s*([^#;=]+)=(.*)$') { $properties[$matches[1].Trim()] = $matches[2].Trim() } }
$uri = $env:NRO_MONGODB_URI
if (-not $uri) { $uri = $properties['database.mongodb_uri'] }
$sourceDatabase = $env:NRO_MONGODB_DATABASE
if (-not $sourceDatabase) { $sourceDatabase = $properties['database.mongodb_name'] }
$targetDatabase = $env:NRO_TEST_MONGODB_DATABASE
if (-not $targetDatabase) { $targetDatabase = $sourceDatabase + '_test' }
if ($sourceDatabase -notmatch '^[a-zA-Z0-9_-]+$' -or $targetDatabase -notmatch '^[a-zA-Z0-9_-]+$' -or $sourceDatabase -eq $targetDatabase -or (-not $targetDatabase.EndsWith('_test') -and -not $targetDatabase.StartsWith('nro_test_'))) {
    throw 'Use a separate MongoDB test database ending in _test or starting with nro_test_; never the production database.'
}
& powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'scripts\start_mongodb.ps1')
if ($LASTEXITCODE -ne 0) { throw 'MongoDB startup failed.' }
$env:NRO_TEST_SOURCE_DB = $sourceDatabase
$env:NRO_TEST_TARGET_DB = $targetDatabase
if (Test-Path -LiteralPath $marker -PathType Leaf) {
    if (-not (Test-Path -LiteralPath $databaseFile -PathType Leaf) -or (Get-Content -LiteralPath $databaseFile -Raw).Trim() -ne $targetDatabase) { throw 'Existing test database configuration differs; preserve it and resolve manually.' }
    & mongosh --quiet --norc $uri --eval "const target = db.getSiblingDB(process.env.NRO_TEST_TARGET_DB); if (!target.getCollection('accounts').countDocuments({}) || !target.getCollection('item_template').countDocuments({})) throw new Error('Existing test database is incomplete; refusing reset'); print('Existing MongoDB test progress preserved');"
    if ($LASTEXITCODE -ne 0) { throw 'Existing test MongoDB is unavailable or incomplete.' }
    exit 0
}
if (Test-Path -LiteralPath $destination) { throw 'data-test already exists in the old/partial format. Preserve it; migrate its progress explicitly before using native test mode.' }
$check = @"
const target = db.getSiblingDB(process.env.NRO_TEST_TARGET_DB);
if (target.getCollectionNames().length) throw new Error('Test database already exists; refusing overwrite');
const source = db.getSiblingDB(process.env.NRO_TEST_SOURCE_DB);
if (!source.getCollection('accounts').countDocuments({}) || !source.getCollection('item_template').countDocuments({})) throw new Error('Source MongoDB is incomplete');
"@
& mongosh --quiet --norc $uri --eval $check
if ($LASTEXITCODE -ne 0) { throw 'MongoDB test preflight failed.' }
Write-Host '[TEST] Copying binary assets only; MongoDB files, runtime state and legacy JSON are excluded.'
& robocopy.exe $source $destination /E /COPY:DAT /DCOPY:DAT /R:1 /W:1 /XJ /XD (Join-Path $source 'mongodb') (Join-Path $source 'mongo-runtime') (Join-Path $source 'runtime') /XF .nro-server.lock .nro-admin-mutation.lock server.online admin_token.txt
if ($LASTEXITCODE -ge 8) { throw 'Asset copy failed; partial destination preserved for inspection.' }
New-Item -ItemType Directory -Path (Join-Path $destination 'mongodb'),(Join-Path $destination 'runtime') -Force | Out-Null
$clone = @"
const source = db.getSiblingDB(process.env.NRO_TEST_SOURCE_DB);
const target = db.getSiblingDB(process.env.NRO_TEST_TARGET_DB);
if (target.getName() === source.getName() || target.getCollectionNames().length) throw new Error('Unsafe test database target');
const names = source.getCollectionNames().filter(name => !name.startsWith('system.'));
for (const name of names) target.createCollection(name);
const session = db.getMongo().startSession();
try {
  session.startTransaction({readConcern:{level:'snapshot'},writeConcern:{w:'majority',j:true}});
  const reader = session.getDatabase(source.getName());
  const writer = session.getDatabase(target.getName());
  for (const name of names) {
    const documents = reader.getCollection(name).find().toArray();
    if (documents.length) writer.getCollection(name).insertMany(documents);
  }
  session.commitTransaction();
  print('Native MongoDB test snapshot cloned without modifying production');
} catch (error) { try { session.abortTransaction(); } catch (_) {} throw error; }
finally { session.endSession(); }
"@
& mongosh --quiet --norc $uri --eval $clone
if ($LASTEXITCODE -ne 0) { throw 'Test clone failed. Existing/partial data is preserved; no automatic reset is attempted.' }
[IO.File]::WriteAllText($databaseFile, $targetDatabase)
[IO.File]::WriteAllText($marker, ('Native MongoDB test snapshot created at ' + [DateTimeOffset]::Now.ToString('o')))
Write-Host ('[TEST] Test progress persists only in MongoDB database ' + $targetDatabase)
exit 0
