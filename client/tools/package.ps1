param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$project = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $SkipBuild) {
    Push-Location $project
    try {
        cargo build --release --bin cuongbro-client
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    } finally {
        Pop-Location
    }
}

$destination = Join-Path $project 'dist/CuongBro-Rust-Client'
New-Item -ItemType Directory -Path $destination -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $project 'target/release/cuongbro-client.exe') -Destination $destination -Force
Copy-Item -LiteralPath (Join-Path $project 'packaging/RunClient.bat') -Destination $destination -Force
Copy-Item -LiteralPath (Join-Path $project 'packaging/README.txt') -Destination $destination -Force
Copy-Item -LiteralPath (Join-Path $project 'assets/fonts/Inter-OFL.txt') -Destination $destination -Force
$files = @('cuongbro-client.exe', 'RunClient.bat', 'README.txt', 'Inter-OFL.txt') | ForEach-Object { Join-Path $destination $_ }
$archive = Join-Path $project 'dist/CuongBro-Rust-Client.zip'
Compress-Archive -LiteralPath $files -DestinationPath $archive -Force
Write-Output "Portable client: $destination"
Write-Output "Archive: $archive"
Write-Output 'Package contents are the executable, launcher, readme, and font license.'
