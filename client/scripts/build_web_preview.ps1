param([switch]$Release)

$ErrorActionPreference = 'Stop'
$projectDir = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $projectDir
try {
    $profile = if ($Release) { 'release' } else { 'debug' }
    $buildArgs = @('build', '--locked', '--target', 'wasm32-unknown-unknown', '--bin', 'cuongbro-client')
    if ($Release) { $buildArgs += '--release' }
    & cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw 'WebAssembly build failed. Run rustup target add wasm32-unknown-unknown first.' }

    $metadataJson = & cargo metadata --locked --format-version 1 --filter-platform wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata could not resolve the browser runtime.' }
    $metadata = $metadataJson | ConvertFrom-Json
    $miniquad = $metadata.packages | Where-Object name -eq 'miniquad' | Select-Object -First 1
    $quadSnd = $metadata.packages | Where-Object name -eq 'quad-snd' | Select-Object -First 1
    $loader = Join-Path (Split-Path -Parent $miniquad.manifest_path) 'js/gl.js'
    $audio = Join-Path (Split-Path -Parent $quadSnd.manifest_path) 'js/audio.js'
    $outDir = Join-Path $metadata.target_directory 'web-preview'
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null

    $webFiles = @(
        'index.html', 'game.css', 'storage.js', 'socket.js', 'keyboard.js', 'boot.js',
        'game.webmanifest', 'apple-touch-icon.png', 'icon-192.png', 'icon-512.png'
    )
    foreach ($name in $webFiles) {
        Copy-Item -LiteralPath (Join-Path $projectDir "web_preview/$name") -Destination $outDir -Force
    }
    Copy-Item -LiteralPath 'assets/icon.png' -Destination $outDir -Force
    Copy-Item -LiteralPath $loader -Destination (Join-Path $outDir 'miniquad.js') -Force
    Copy-Item -LiteralPath $audio -Destination (Join-Path $outDir 'quad-audio.js') -Force
    $wasm = Join-Path $metadata.target_directory "wasm32-unknown-unknown/$profile/cuongbro-client.wasm"
    Copy-Item -LiteralPath $wasm -Destination $outDir -Force
    Write-Host "Web preview built at $outDir"
    Write-Host "Run: node web_preview/gateway.mjs `"$outDir`""
} finally {
    Pop-Location
}
