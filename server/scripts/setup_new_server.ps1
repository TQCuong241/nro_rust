param(
    [switch]$Auto,
    [string]$PublicIp = '',
    [int]$GamePort = 0,
    [int]$WebPort = 0,
    [string]$BackupFile = '',
    [string]$MongodPath = '',
    [string]$MongoshPath = '',
    [switch]$ForceRestore,
    [switch]$UpdateGameData,
    [switch]$WithBuildTools,
    [switch]$OpenAdminPort,
    [switch]$SkipFirewall,
    [switch]$RegisterAutostart,
    [switch]$StartServer,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
if ($ForceRestore -and $UpdateGameData) {
    throw 'Chon --update-game-data hoac --force-restore.'
}
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Set-Location -LiteralPath $root
if ($UpdateGameData -and
    ([string]::IsNullOrWhiteSpace($BackupFile) -or -not (Test-Path -LiteralPath $BackupFile -PathType Leaf))) {
    throw '--update-game-data can --backup tro den snapshot EJSON cua ban game can nap.'
}

. (Join-Path $PSScriptRoot 'mongo_locate.ps1')

# Ensure TLS 1.2+ on Windows PowerShell 5.1 / Windows Server 2019+
$tlsProto = [Net.SecurityProtocolType]::Tls12
try {
    $tlsProto = $tlsProto -bor [Net.SecurityProtocolType]::Tls13
} catch {
}
[Net.ServicePointManager]::SecurityProtocol = $tlsProto

# Tat che do QuickEdit cua console: tren VPS/RDP chi can lo click chuot vao cua so
# la Windows se "dong bang" script (khong chay tiep) cho toi khi bam phim.
try {
    if (-not ('NroConsoleMode' -as [type])) {
        Add-Type -Namespace '' -Name 'NroConsoleMode' -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError = true)] public static extern IntPtr GetStdHandle(int nStdHandle);
[DllImport("kernel32.dll", SetLastError = true)] public static extern bool GetConsoleMode(IntPtr hConsoleHandle, out uint lpMode);
[DllImport("kernel32.dll", SetLastError = true)] public static extern bool SetConsoleMode(IntPtr hConsoleHandle, uint dwMode);
'@ -ErrorAction Stop
    }
    $hIn = [NroConsoleMode]::GetStdHandle(-10)
    $mode = [uint32]0
    if ([NroConsoleMode]::GetConsoleMode($hIn, [ref]$mode)) {
        # ENABLE_EXTENDED_FLAGS (0x80) bat buoc, bo ENABLE_QUICK_EDIT_MODE (0x40)
        [void][NroConsoleMode]::SetConsoleMode($hIn, (($mode -bor 0x80) -band (-bnot 0x40)))
    }
} catch {
}

try { Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction Stop } catch { }

$script:Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$script:Warnings = New-Object System.Collections.Generic.List[string]
$script:ExitCode = 0

function Write-Section {
    param([string]$Title)
    Write-Host ''
    Write-Host '===================================================================='
    Write-Host ('  ' + $Title)
    Write-Host '===================================================================='
}

function Write-Info {
    param([string]$Message)
    Write-Host ('[*] ' + $Message)
}

function Write-Ok {
    param([string]$Message)
    Write-Host ('[+] ' + $Message) -ForegroundColor Green
}

function Write-Warn {
    param([string]$Message)
    Write-Host ('[!] ' + $Message) -ForegroundColor Yellow
    $script:Warnings.Add($Message)
}

function Write-Err {
    param([string]$Message)
    Write-Host ('[X] ' + $Message) -ForegroundColor Red
}

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Add-PathEntry {
    param([string]$Dir)
    if ([string]::IsNullOrWhiteSpace($Dir) -or -not (Test-Path -LiteralPath $Dir -PathType Container)) {
        return
    }
    $parts = $env:PATH -split ';'
    if ($parts -notcontains $Dir) {
        $env:PATH = $Dir + ';' + $env:PATH
    }
}

function Invoke-DownloadFile {
    param(
        [string]$Url,
        [string]$OutFile,
        [string]$Label
    )
    $outDir = Split-Path -Parent $OutFile
    if ($outDir -and -not (Test-Path -LiteralPath $outDir -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    }
    $tmpFile = $OutFile + '.part'
    if (Test-Path -LiteralPath $tmpFile) {
        Remove-Item -LiteralPath $tmpFile -Force -ErrorAction SilentlyContinue
    }
    Write-Info ("Dang tai $Label ...")
    Write-Info ("URL: $Url")
    $downloaded = $false
    try {
        $wc = New-Object System.Net.WebClient
        $wc.Headers.Add('User-Agent', 'NroChill-Setup/1.0')
        try {
            $wc.DownloadFile($Url, $tmpFile)
            $downloaded = $true
        } finally {
            $wc.Dispose()
        }
    } catch {
        Write-Info ('WebClient loi (' + $_.Exception.Message + '), thu lai bang Invoke-WebRequest...')
    }
    if (-not $downloaded) {
        $oldProgress = $ProgressPreference
        $ProgressPreference = 'SilentlyContinue'
        try {
            $headers = @{ 'User-Agent' = 'NroChill-Setup/1.0' }
            Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $tmpFile -Headers $headers -TimeoutSec 600
        } finally {
            $ProgressPreference = $oldProgress
        }
    }
    if (-not (Test-Path -LiteralPath $tmpFile -PathType Leaf) -or (Get-Item -LiteralPath $tmpFile).Length -lt 1024) {
        throw "Tai $Label that bai hoac file bi loi."
    }
    Move-Item -LiteralPath $tmpFile -Destination $OutFile -Force
    $sizeMb = [Math]::Round((Get-Item -LiteralPath $OutFile).Length / 1MB, 1)
    Write-Ok ("Da tai $Label ($sizeMb MB).")
}

# Chay trinh cai dat va CHI cho tien trinh chinh ket thuc.
# (Start-Process -Wait cua PowerShell 5.1 cho ca tien trinh con chay nen -> VC++ / VS Build Tools
#  de lai tien trinh nen nen script bi treo vinh vien du da cai xong.)
function Invoke-InstallerAndWait {
    param(
        [string]$FilePath,
        [string[]]$ArgumentList,
        [string]$Label,
        [int]$TimeoutMinutes = 30,
        [scriptblock]$DoneCheck = $null
    )
    $proc = Start-Process -FilePath $FilePath -ArgumentList $ArgumentList -PassThru
    try { $null = $proc.Handle } catch { }
    $start = [DateTime]::UtcNow
    $deadline = $start.AddMinutes($TimeoutMinutes)
    $lastBeat = $start
    while (-not $proc.WaitForExit(2000)) {
        $now = [DateTime]::UtcNow
        if ($DoneCheck -and (& $DoneCheck)) {
            # Da cai xong nhung installer chua thoat (dang don dep / cho reboot) -> di tiep
            Start-Sleep -Seconds 5
            if (-not $proc.HasExited) {
                Write-Info "$Label da cai xong (installer van chay nen) -> tiep tuc."
                return 0
            }
            break
        }
        if ($now -gt $deadline) {
            Write-Warn "$Label chay qua $TimeoutMinutes phut -> bo qua cho doi va tiep tuc."
            return 0
        }
        if (($now - $lastBeat).TotalSeconds -ge 20) {
            $lastBeat = $now
            Write-Info ("  ... dang cai $Label (" + [int]($now - $start).TotalSeconds + 's)')
        }
    }
    $proc.WaitForExit()
    $code = 0
    try { $code = $proc.ExitCode } catch { $code = 0 }
    if ($null -eq $code) { $code = 0 }
    return [int]$code
}

# Giai nen ZIP nhanh bang .NET (Expand-Archive cua PS 5.1 rat cham voi goi MongoDB lon,
# nhin nhu bi treo). Bo qua file .pdb (debug symbol) vi server khong can.
function Expand-ZipFast {
    param(
        [string]$ZipPath,
        [string]$Destination,
        [string]$Label
    )
    if (-not (Test-Path -LiteralPath $Destination -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    }
    $destFull = [IO.Path]::GetFullPath($Destination).TrimEnd('\') + '\'
    $zip = $null
    try {
        $zip = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    } catch {
        Write-Info ('Khong mo duoc ZIP bang .NET, dung Expand-Archive: ' + $_.Exception.Message)
        $oldProgress = $ProgressPreference
        $ProgressPreference = 'SilentlyContinue'
        try { Expand-Archive -LiteralPath $ZipPath -DestinationPath $Destination -Force } finally { $ProgressPreference = $oldProgress }
        return
    }
    try {
        $entries = @($zip.Entries)
        $total = $entries.Count
        $i = 0
        $lastBeat = [DateTime]::UtcNow
        foreach ($entry in $entries) {
            $i++
            if ([string]::IsNullOrEmpty($entry.Name)) { continue }
            if ($entry.FullName -match '\.pdb$') { continue }
            $target = [IO.Path]::GetFullPath((Join-Path $Destination $entry.FullName))
            if (-not $target.StartsWith($destFull, [StringComparison]::OrdinalIgnoreCase)) { continue }
            $dir = Split-Path -Parent $target
            if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
                New-Item -ItemType Directory -Force -Path $dir | Out-Null
            }
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
            if (([DateTime]::UtcNow - $lastBeat).TotalSeconds -ge 5) {
                $lastBeat = [DateTime]::UtcNow
                Write-Info ("  ... giai nen $Label $i/$total file")
            }
        }
    } finally {
        $zip.Dispose()
    }
    Write-Ok "Da giai nen $Label."
}

function Find-MongodPath {
    if (-not [string]::IsNullOrWhiteSpace($MongodPath)) {
        $custom = Resolve-ExeFromUserInput -InputPath $MongodPath -ExeName 'mongod.exe'
        if ($custom) { return $custom }
        throw "Khong tim thay mongod.exe tai duong dan da chi dinh: $MongodPath"
    }
    return (Find-MongodExecutable -RootDir $root)
}

function Find-MongoshPath {
    param([string]$DetectedMongod = '')
    if (-not [string]::IsNullOrWhiteSpace($MongoshPath)) {
        $custom = Resolve-ExeFromUserInput -InputPath $MongoshPath -ExeName 'mongosh.exe'
        if ($custom) { return $custom }
        throw "Khong tim thay mongosh.exe tai duong dan da chi dinh: $MongoshPath"
    }
    return (Find-MongoshExecutable -RootDir $root -MongodPath $DetectedMongod)
}

function Get-LatestMongoDbZipUrl {
    $fallback = 'https://fastdl.mongodb.org/windows/mongodb-windows-x86_64-9.0.8.zip'
    try {
        $oldProgress = $ProgressPreference
        $ProgressPreference = 'SilentlyContinue'
        try {
            $resp = Invoke-RestMethod -Uri 'https://downloads.mongodb.org/current.json' -TimeoutSec 20 -Headers @{ 'User-Agent' = 'NroChill-Setup/1.0' }
        } finally {
            $ProgressPreference = $oldProgress
        }
        if ($resp -and $resp.versions) {
            $ver = $resp.versions | Where-Object { $_.production_release -eq $true } | Select-Object -First 1
            if ($ver -and $ver.downloads) {
                $dl = $ver.downloads | Where-Object {
                    $_.target -eq 'windows' -and $_.arch -eq 'x86_64' -and $_.edition -eq 'base'
                } | Select-Object -First 1
                if ($dl -and $dl.archive -and $dl.archive.url) {
                    return [string]$dl.archive.url
                }
            }
        }
    } catch {
        Write-Warn ('Khong doc duoc danh sach phien ban MongoDB moi nhat, dung ban du phong: ' + $_.Exception.Message)
    }
    return $fallback
}

function Get-LatestMongoshZipUrl {
    $fallback = 'https://github.com/mongodb-js/mongosh/releases/download/v2.14.3/mongosh-2.14.3-win32-x64.zip'
    try {
        $oldProgress = $ProgressPreference
        $ProgressPreference = 'SilentlyContinue'
        try {
            $resp = Invoke-RestMethod -Uri 'https://api.github.com/repos/mongodb-js/mongosh/releases/latest' -TimeoutSec 20 -Headers @{ 'User-Agent' = 'NroChill-Setup/1.0' }
        } finally {
            $ProgressPreference = $oldProgress
        }
        if ($resp -and $resp.assets) {
            $asset = $resp.assets | Where-Object { $_.name -match 'win32-x64\.zip$' } | Select-Object -First 1
            if ($asset -and $asset.browser_download_url) {
                return [string]$asset.browser_download_url
            }
        }
    } catch {
        Write-Warn ('Khong doc duoc phien ban mongosh moi nhat tu GitHub, dung ban du phong: ' + $_.Exception.Message)
    }
    return $fallback
}

function Install-VcRedist {
    $regPath = 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64'
    $installed = $false
    if (Test-Path -LiteralPath $regPath) {
        try {
            $props = Get-ItemProperty -LiteralPath $regPath -ErrorAction Stop
            if ($props.Installed -eq 1) {
                $installed = $true
            }
        } catch {
        }
    }
    $dll1 = Join-Path $env:SystemRoot 'System32\vcruntime140.dll'
    $dll2 = Join-Path $env:SystemRoot 'System32\msvcp140.dll'
    if ($installed -and (Test-Path -LiteralPath $dll1) -and (Test-Path -LiteralPath $dll2)) {
        Write-Ok 'Visual C++ 2015-2022 Redistributable (x64) da duoc cai dat.'
        return
    }
    if (-not (Test-IsAdmin)) {
        Write-Warn 'Thieu Visual C++ Redistributable x64 nhung khong co quyen Administrator de tu cai. Hay chay SetupNewServer.bat bang quyen Administrator.'
        return
    }
    $installer = Join-Path $root 'runtime\downloads\vc_redist.x64.exe'
    Invoke-DownloadFile -Url 'https://aka.ms/vs/17/release/vc_redist.x64.exe' -OutFile $installer -Label 'Visual C++ Redistributable x64'
    Write-Info 'Dang cai dat Visual C++ Redistributable x64 (che do im lang)...'
    $vcDone = {
        (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\vcruntime140.dll')) -and
        (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\msvcp140.dll')) -and
        ((Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64' -ErrorAction SilentlyContinue).Installed -eq 1)
    }
    $vcCode = Invoke-InstallerAndWait -FilePath $installer -ArgumentList @('/install', '/quiet', '/norestart') -Label 'Visual C++ Redistributable x64' -TimeoutMinutes 10 -DoneCheck $vcDone
    if ($vcCode -eq 0 -or $vcCode -eq 1638) {
        Write-Ok 'Da cai dat Visual C++ Redistributable x64 thanh cong.'
    } elseif ($vcCode -eq 3010) {
        Write-Ok 'Da cai dat Visual C++ Redistributable x64 (Windows khuyen nghi khoi dong lai sau khi hoan tat).'
    } elseif (& $vcDone) {
        Write-Ok ('Visual C++ Redistributable x64 da co tren may (installer tra ma ' + $vcCode + ').')
    } else {
        throw ('Cai dat Visual C++ Redistributable that bai voi ma loi: ' + $vcCode)
    }
    Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue
}

function Install-PortableMongoDb {
    $existing = Find-MongodPath
    if ($existing) {
        Write-Ok ("Da tim thay MongoDB Server: $existing")
        Save-MongoPaths -RootDir $root -MongodPath $existing
        $env:NRO_MONGOD_PATH = $existing
        return $existing
    }

    if (-not $Auto) {
        Write-Host ''
        Write-Info 'Khong tu tim thay mongod.exe trong Program Files, Services, PATH hay cac o cung.'
        Write-Host '  - Neu may DA CAI MongoDB o thu muc khac, dan duong dan thu muc (hoac file mongod.exe) vao day.'
        Write-Host '  - Neu CHUA CAI, nhan Enter de tu dong tai MongoDB Portable.'
        $manual = (Read-Host '  Duong dan MongoDB (Enter = tu tai)').Trim()
        if (-not [string]::IsNullOrWhiteSpace($manual)) {
            $resolved = Resolve-ExeFromUserInput -InputPath $manual -ExeName 'mongod.exe'
            if ($resolved) {
                Write-Ok ("Su dung MongoDB co san: $resolved")
                Save-MongoPaths -RootDir $root -MongodPath $resolved
                $env:NRO_MONGOD_PATH = $resolved
                return $resolved
            }
            Write-Warn "Khong tim thay mongod.exe tai '$manual' -> chuyen sang tai MongoDB Portable."
        }
    }

    $url = Get-LatestMongoDbZipUrl
    $zipPath = Join-Path $root 'runtime\downloads\mongodb.zip'
    $tmpDir = Join-Path $root 'runtime\_tmp_mongodb'
    $targetDir = Join-Path $root 'runtime\mongodb'

    Invoke-DownloadFile -Url $url -OutFile $zipPath -Label 'MongoDB Community Server (Portable ZIP)'
    if (Test-Path -LiteralPath $tmpDir) {
        Remove-Item -LiteralPath $tmpDir -Recurse -Force
    }
    Write-Info 'Dang giai nen MongoDB vao runtime\mongodb ...'
    Expand-ZipFast -ZipPath $zipPath -Destination $tmpDir -Label 'MongoDB'

    $mongodFile = Get-ChildItem -LiteralPath $tmpDir -Filter 'mongod.exe' -Recurse -File | Select-Object -First 1
    if (-not $mongodFile) {
        throw 'Khong tim thay mongod.exe trong goi ZIP MongoDB vua tai.'
    }
    $binDir = $mongodFile.Directory.FullName
    $extractedRoot = Split-Path -Parent $binDir

    if (Test-Path -LiteralPath $targetDir) {
        Remove-Item -LiteralPath $targetDir -Recurse -Force
    }
    Move-Item -LiteralPath $extractedRoot -Destination $targetDir -Force
    Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue

    $finalPath = Join-Path $targetDir 'bin\mongod.exe'
    if (-not (Test-Path -LiteralPath $finalPath -PathType Leaf)) {
        throw "Giai nen MongoDB xong nhung khong tim thay: $finalPath"
    }
    Write-Ok ("Da cai dat MongoDB Portable thanh cong: $finalPath")
    Save-MongoPaths -RootDir $root -MongodPath $finalPath
    $env:NRO_MONGOD_PATH = $finalPath
    return $finalPath
}

function Install-PortableMongosh {
    param([string]$DetectedMongod = '')
    $existing = Find-MongoshPath -DetectedMongod $DetectedMongod
    if ($existing) {
        Write-Ok ("Da tim thay mongosh: $existing")
        Save-MongoPaths -RootDir $root -MongoshPath $existing
        $env:NRO_MONGOSH_PATH = $existing
        return $existing
    }

    Write-Info "May da co MongoDB Server, nhung chua tim thay cong cu dong lenh 'mongosh' (bo cai MongoDB MSI mac dinh khong kem mongosh)."
    if (-not $Auto) {
        $manual = (Read-Host '  Neu da co mongosh o thu muc khac, dan duong dan vao day (Enter = tu tai mongosh ~40 MB)').Trim()
        if (-not [string]::IsNullOrWhiteSpace($manual)) {
            $resolved = Resolve-ExeFromUserInput -InputPath $manual -ExeName 'mongosh.exe'
            if ($resolved) {
                Write-Ok ("Su dung mongosh co san: $resolved")
                Save-MongoPaths -RootDir $root -MongoshPath $resolved
                $env:NRO_MONGOSH_PATH = $resolved
                return $resolved
            }
            Write-Warn "Khong tim thay mongosh.exe tai '$manual' -> chuyen sang tai mongosh Portable."
        }
    }

    $url = Get-LatestMongoshZipUrl
    $zipPath = Join-Path $root 'runtime\downloads\mongosh.zip'
    $tmpDir = Join-Path $root 'runtime\_tmp_mongosh'
    $targetDir = Join-Path $root 'runtime\mongosh'

    Invoke-DownloadFile -Url $url -OutFile $zipPath -Label 'MongoDB Shell mongosh (Portable ZIP)'
    if (Test-Path -LiteralPath $tmpDir) {
        Remove-Item -LiteralPath $tmpDir -Recurse -Force
    }
    Write-Info 'Dang giai nen mongosh vao runtime\mongosh ...'
    Expand-ZipFast -ZipPath $zipPath -Destination $tmpDir -Label 'mongosh'

    $shellFile = Get-ChildItem -LiteralPath $tmpDir -Filter 'mongosh.exe' -Recurse -File | Select-Object -First 1
    if (-not $shellFile) {
        throw 'Khong tim thay mongosh.exe trong goi ZIP vua tai.'
    }
    $shellParent = $shellFile.Directory.FullName
    if (Test-Path -LiteralPath $targetDir) {
        Remove-Item -LiteralPath $targetDir -Recurse -Force
    }
    if ((Split-Path -Leaf $shellParent) -ieq 'bin') {
        $extractedRoot = Split-Path -Parent $shellParent
        Move-Item -LiteralPath $extractedRoot -Destination $targetDir -Force
    } else {
        New-Item -ItemType Directory -Force -Path (Join-Path $targetDir 'bin') | Out-Null
        Copy-Item -Path (Join-Path $shellParent '*') -Destination (Join-Path $targetDir 'bin') -Recurse -Force
    }
    Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue

    $finalPath = Join-Path $targetDir 'bin\mongosh.exe'
    if (-not (Test-Path -LiteralPath $finalPath -PathType Leaf)) {
        throw "Giai nen mongosh xong nhung khong tim thay: $finalPath"
    }
    Write-Ok ("Da cai dat mongosh Portable thanh cong: $finalPath")
    Save-MongoPaths -RootDir $root -MongoshPath $finalPath
    $env:NRO_MONGOSH_PATH = $finalPath
    return $finalPath
}

function Get-PinnedRustChannel {
    $tcPath = Join-Path $root 'rust-toolchain.toml'
    if (Test-Path -LiteralPath $tcPath -PathType Leaf) {
        $match = Get-Content -LiteralPath $tcPath | Where-Object { $_ -match '^\s*channel\s*=\s*"([^"]+)"' } | Select-Object -First 1
        if ($match -and $match -match '"([^"]+)"') {
            return $matches[1]
        }
    }
    return '1.97.1'
}

function Find-VsDevCmd {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if ($installPath) {
            $cmdPath = Join-Path $installPath 'Common7\Tools\VsDevCmd.bat'
            if (Test-Path -LiteralPath $cmdPath -PathType Leaf) {
                return $cmdPath
            }
        }
    }
    return $null
}

function Install-RustAndBuildWorkspace {
    Add-PathEntry (Join-Path $env:USERPROFILE '.cargo\bin')
    Add-PathEntry (Join-Path $env:ALLUSERSPROFILE '.cargo\bin')

    $channel = Get-PinnedRustChannel
    if (-not (Get-Command cargo.exe -ErrorAction SilentlyContinue)) {
        $rustupExe = Join-Path $root 'runtime\downloads\rustup-init.exe'
        Invoke-DownloadFile -Url 'https://win.rustup.rs/x86_64' -OutFile $rustupExe -Label "Rustup Toolchain ($channel)"
        Write-Info ("Dang cai dat Rust $channel ...")
        $rustCode = Invoke-InstallerAndWait -FilePath $rustupExe -ArgumentList @('-y', '--default-toolchain', $channel, '--profile', 'minimal') -Label "Rust $channel" -TimeoutMinutes 30 -DoneCheck $null
        if ($rustCode -ne 0) {
            throw ('Cai dat Rust that bai voi ma loi: ' + $rustCode)
        }
        Remove-Item -LiteralPath $rustupExe -Force -ErrorAction SilentlyContinue
        Add-PathEntry (Join-Path $env:USERPROFILE '.cargo\bin')
        Write-Ok ("Da cai dat Rust $channel.")
    } else {
        Write-Ok ('Da tim thay Cargo: ' + (Get-Command cargo.exe).Source)
    }

    $hasLinker = $null -ne (Get-Command link.exe -ErrorAction SilentlyContinue)
    $vsDevCmd = Find-VsDevCmd
    if (-not $hasLinker -and -not $vsDevCmd) {
        if (-not (Test-IsAdmin)) {
            throw 'Can quyen Administrator de tu dong cai Visual Studio C++ Build Tools.'
        }
        $vsInstaller = Join-Path $root 'runtime\downloads\vs_BuildTools.exe'
        Invoke-DownloadFile -Url 'https://aka.ms/vs/17/release/vs_BuildTools.exe' -OutFile $vsInstaller -Label 'Visual Studio C++ Build Tools 2022'
        Write-Info 'Dang cai dat Visual Studio C++ Build Tools (co the mat 5-15 phut)...'
        $vsArgs = @(
            '--quiet', '--wait', '--norestart', '--nocache',
            '--add', 'Microsoft.VisualStudio.Workload.VCTools',
            '--includeRecommended'
        )
        $vsCode = Invoke-InstallerAndWait -FilePath $vsInstaller -ArgumentList $vsArgs -Label 'Visual Studio C++ Build Tools' -TimeoutMinutes 60 -DoneCheck { $null -ne (Find-VsDevCmd) }
        if ($vsCode -ne 0 -and $vsCode -ne 3010 -and -not (Find-VsDevCmd)) {
            throw ('Cai dat Visual Studio C++ Build Tools that bai voi ma loi: ' + $vsCode)
        }
        Remove-Item -LiteralPath $vsInstaller -Force -ErrorAction SilentlyContinue
        $vsDevCmd = Find-VsDevCmd
        Write-Ok 'Da cai dat Visual Studio C++ Build Tools.'
    }

    Write-Info 'Dang bien dich toan bo binary Release (nro-server, admin_web, account_web, migrate_mongodb)...'
    $buildCmd = 'cargo build --release --workspace --locked'
    if (-not (Test-Path -LiteralPath (Join-Path $root 'Cargo.lock') -PathType Leaf)) {
        $buildCmd = 'cargo build --release --workspace'
    }
    if ($vsDevCmd -and -not $hasLinker) {
        & cmd.exe /c ('call "' + $vsDevCmd + '" -arch=x64 -host_arch=x64 >nul && ' + $buildCmd)
    } else {
        & cmd.exe /c $buildCmd
    }
    if ($LASTEXITCODE -ne 0) {
        throw 'Bien dich workspace Rust that bai.'
    }
    Write-Ok 'Bien dich toan bo binary Release thanh cong.'
}

function Read-ServerProperties {
    $props = @{}
    $path = Join-Path $root 'server.properties'
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        Get-Content -LiteralPath $path -Encoding UTF8 | ForEach-Object {
            if ($_ -match '^\s*([^#;=]+)=(.*)$') {
                $props[$matches[1].Trim()] = $matches[2].Trim()
            }
        }
    }
    return $props
}

function Update-ServerProperty {
    param(
        [string]$Path,
        [hashtable]$Updates
    )
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        return
    }
    $lines = Get-Content -LiteralPath $Path -Encoding UTF8
    $seen = @{}
    $output = New-Object System.Collections.Generic.List[string]
    foreach ($line in $lines) {
        if ($line -match '^\s*([^#;=]+)=(.*)$') {
            $key = $matches[1].Trim()
            if ($Updates.ContainsKey($key)) {
                $output.Add($key + '=' + $Updates[$key])
                $seen[$key] = $true
                continue
            }
        }
        $output.Add($line)
    }
    foreach ($entry in $Updates.GetEnumerator()) {
        if (-not $seen.ContainsKey($entry.Key)) {
            $output.Add($entry.Key + '=' + $entry.Value)
        }
    }
    $content = ($output -join "`r`n") + "`r`n"
    [System.IO.File]::WriteAllText($Path, $content, $script:Utf8NoBom)
}

function Get-DetectedLanIp {
    try {
        $ips = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction Stop | Where-Object {
            $_.IPAddress -ne '127.0.0.1' -and
            $_.IPAddress -notlike '169.254.*' -and
            $_.InterfaceAlias -notmatch 'vEthernet|Loopback|WSL|Docker|Tailscale|ZeroTier' -and
            $_.PrefixOrigin -ne 'WellKnown'
        } | Sort-Object InterfaceMetric
        $first = $ips | Select-Object -First 1
        if ($first) { return [string]$first.IPAddress }
    } catch {
    }
    return ''
}

function Get-DetectedPublicIp {
    $endpoints = @('https://api.ipify.org', 'https://ifconfig.me/ip')
    $oldProgress = $ProgressPreference
    $ProgressPreference = 'SilentlyContinue'
    try {
        foreach ($ep in $endpoints) {
            try {
                $ip = (Invoke-RestMethod -Uri $ep -TimeoutSec 3 -Headers @{ 'User-Agent' = 'NroChill-Setup/1.0' }).ToString().Trim()
                if ($ip -match '^[0-9]{1,3}(\.[0-9]{1,3}){3}$') {
                    return $ip
                }
            } catch {
            }
        }
    } finally {
        $ProgressPreference = $oldProgress
    }
    return ''
}

function Get-GithubServerEndpoint {
    param([string]$Url = 'https://raw.githubusercontent.com/TQCuong241/raw-ip-nro/main/ip.txt')
    $oldProgress = $ProgressPreference
    $ProgressPreference = 'SilentlyContinue'
    try {
        $resp = Invoke-WebRequest -UseBasicParsing -Uri $Url -TimeoutSec 5 -Headers @{ 'User-Agent' = 'NroChill-Setup/1.0' }
        $raw = ([string]$resp.Content).TrimStart([char]0xFEFF)
        foreach ($line in ($raw -split "`r?`n")) {
            $trimmed = $line.Trim()
            if ([string]::IsNullOrWhiteSpace($trimmed) -or $trimmed.StartsWith('#') -or $trimmed.StartsWith('//')) { continue }
            foreach ($token in ($trimmed -split ',')) {
                $tok = $token.Trim()
                if ([string]::IsNullOrWhiteSpace($tok)) { continue }
                $parts = $tok -split ':'
                if ($parts.Count -ge 3) {
                    $name = $parts[0].Trim()
                    $h = $parts[1].Trim()
                    $pStr = $parts[2].Trim()
                    if ((Test-ValidHost $h) -and $pStr -match '^[0-9]+$') {
                        $p = [int]$pStr
                        if ($p -ge 1 -and $p -le 65535) {
                            return @{ Name = $name; Host = $h; Port = $p; Raw = $trimmed }
                        }
                    }
                } elseif ($parts.Count -eq 2) {
                    $h = $parts[0].Trim()
                    $pStr = $parts[1].Trim()
                    if ((Test-ValidHost $h) -and $pStr -match '^[0-9]+$') {
                        $p = [int]$pStr
                        if ($p -ge 1 -and $p -le 65535) {
                            return @{ Name = 'Ngoc Rong Chill'; Host = $h; Port = $p; Raw = $trimmed }
                        }
                    }
                } elseif ($parts.Count -eq 1 -and $tok.Contains('.') -and (Test-ValidHost $tok)) {
                    return @{ Name = 'Ngoc Rong Chill'; Host = $tok; Port = 14445; Raw = $trimmed }
                }
            }
        }
    } catch {
    } finally {
        $ProgressPreference = $oldProgress
    }
    return $null
}

function Test-ValidHost {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value) -or $Value.Length -gt 253) { return $false }
    if ($Value -notmatch '^[a-zA-Z0-9](?:[a-zA-Z0-9.-]*[a-zA-Z0-9])?$') { return $false }
    foreach ($label in $Value.Split('.')) {
        if ($label.Length -lt 1 -or $label.Length -gt 63 -or $label -notmatch '^[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?$') {
            return $false
        }
    }
    return $true
}

function Get-MongoCollectionCount {
    param(
        [string]$ShellPath,
        [string]$Uri,
        [string]$Database
    )
    $evalJs = "const d = db.getSiblingDB('$Database'); const names = d.getCollectionNames().filter(n => !n.startsWith('system.')); print('__NRO_COLL_COUNT__=' + names.length);"
    $out = & $ShellPath --quiet --norc $Uri --eval $evalJs 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw ('Khong truy van duoc database MongoDB: ' + ($out -join ' '))
    }
    foreach ($line in $out) {
        if ($line -match '__NRO_COLL_COUNT__=([0-9]+)') {
            return [int]$matches[1]
        }
    }
    return 0
}

function Set-FirewallRules {
    param(
        [int]$PortGame,
        [int]$PortWeb,
        [bool]$AllowAdmin
    )
    if (-not (Test-IsAdmin)) {
        Write-Warn "Khong co quyen Administrator -> bo qua mo cong Firewall ($PortGame, $PortWeb). Chay lai bang 'Run as administrator' neu VPS bi chan cong."
        return $false
    }
    $rules = @(
        @{ Name = 'NRO-Chill-Game'; Display = "NRO Chill Game Server (TCP $PortGame)"; Port = $PortGame },
        @{ Name = 'NRO-Chill-AccountWeb'; Display = "NRO Chill Account Web (TCP $PortWeb)"; Port = $PortWeb }
    )
    if ($AllowAdmin) {
        $rules += @{ Name = 'NRO-Chill-AdminWeb'; Display = 'NRO Chill Admin Web (TCP 8080)'; Port = 8080 }
    }
    foreach ($r in $rules) {
        $existing = Get-NetFirewallRule -Name $r.Name -ErrorAction SilentlyContinue
        if ($existing) {
            Remove-NetFirewallRule -Name $r.Name -ErrorAction SilentlyContinue
        }
        New-NetFirewallRule `
            -Name $r.Name `
            -DisplayName $r.Display `
            -Direction Inbound `
            -Action Allow `
            -Enabled True `
            -Profile Any `
            -Protocol TCP `
            -LocalPort $r.Port | Out-Null
        Write-Ok ("Da mo Firewall Inbound TCP cong " + $r.Port + " (" + $r.Name + ").")
    }
    if (-not $AllowAdmin) {
        Write-Info 'Cong MongoDB (27018) va Admin Web (8080) duoc giu noi bo an toan.'
    }
    return $true
}

function Register-AutoStartTask {
    if (-not (Test-IsAdmin)) {
        Write-Warn 'Can quyen Administrator de dang ky khoi dong tu dong cung Windows.'
        return $false
    }
    $taskName = 'NRO-Chill-Server'
    $batPath = Join-Path $root 'NroChill.bat'
    $action = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument ('/c ""' + $batPath + '" vps"') -WorkingDirectory $root
    $trigger = New-ScheduledTaskTrigger -AtStartup
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Days 0) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
    $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force | Out-Null
    Write-Ok ("Da dang ky Windows Scheduled Task '$taskName' (tu chay server khi VPS khoi dong lai).")
    return $true
}

try {
    Write-Section 'NGOC RONG CHILL - CAI DAT TU DONG CHO SERVER MOI (1-CLICK)'
    $osCaption = 'Windows'
    try {
        $osInfo = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
        $osCaption = $osInfo.Caption
        $ramGb = [Math]::Round($osInfo.TotalVisibleMemorySize / 1MB, 1)
        Write-Info ("He dieu hanh : $osCaption | CPU: " + $env:NUMBER_OF_PROCESSORS + " luong | RAM: $ramGb GB")
    } catch {
        Write-Info ("CPU: " + $env:NUMBER_OF_PROCESSORS + ' luong')
    }
    Write-Info ("Thu muc goc  : $root")
    Write-Info ("Quyen Admin  : " + $(if (Test-IsAdmin) { 'Co (Administrator)' } else { 'Khong (User thuong)' }))

    # =========================================================================
    # [1/8] THU MUC & TAI NGUYEN GAME
    # =========================================================================
    Write-Section '[1/8] Kiem tra thu muc & tai nguyen game'
    $dirs = @(
        (Join-Path $root 'logs'),
        (Join-Path $root 'backups'),
        (Join-Path $root 'downloads'),
        (Join-Path $root 'runtime'),
        (Join-Path $root 'data\mongo-runtime'),
        (Join-Path $root 'data\mongodb'),
        (Join-Path $root 'data\runtime')
    )
    foreach ($d in $dirs) {
        if (-not (Test-Path -LiteralPath $d -PathType Container)) {
            New-Item -ItemType Directory -Force -Path $d | Out-Null
        }
    }
    $dataDir = Join-Path $root 'data'
    $hasResources = (Test-Path -LiteralPath (Join-Path $dataDir 'res') -PathType Container) -or
                    (Test-Path -LiteralPath (Join-Path $dataDir 'x1') -PathType Container) -or
                    ((Get-ChildItem -LiteralPath $dataDir -ErrorAction SilentlyContinue | Measure-Object).Count -ge 5)
    if ($hasResources) {
        Write-Ok "Thu muc tai nguyen 'data' san sang."
    } else {
        Write-Warn "Thu muc 'data' trong hoac thieu tai nguyen game. Hay copy day du thu muc 'data' tu may cu sang!"
    }

    # =========================================================================
    # [2/8] VISUAL C++ REDISTRIBUTABLE X64
    # =========================================================================
    Write-Section '[2/8] Kiem tra & cai dat Visual C++ Redistributable (x64)'
    Install-VcRedist

    # =========================================================================
    # [3/8] MONGODB SERVER & MONGOSH PORTABLE
    # =========================================================================
    Write-Section '[3/8] Kiem tra & cai dat MongoDB Server + mongosh'
    $mongodPath = Install-PortableMongoDb
    $mongoshPath = Install-PortableMongosh -DetectedMongod $mongodPath

    # =========================================================================
    # [4/8] SERVER RELEASE BINARIES (+ RUST/BUILD TOOLS NEU CAN)
    # =========================================================================
    Write-Section '[4/8] Kiem tra file chay Release (nro-server, admin_web, account_web)'
    $coreBins = @('nro-server.exe', 'admin_web.exe', 'account_web.exe')
    $missingCore = @()
    foreach ($bin in $coreBins) {
        if (-not (Test-Path -LiteralPath (Join-Path $root ('target\release\' + $bin)) -PathType Leaf)) {
            $missingCore += $bin
        }
    }
    $missingMigrate = -not (Test-Path -LiteralPath (Join-Path $root 'target\release\migrate_mongodb.exe') -PathType Leaf)

    if ($WithBuildTools) {
        Install-RustAndBuildWorkspace
    } elseif ($missingCore.Count -gt 0) {
        Write-Warn ('Thieu binary Release: ' + ($missingCore -join ', '))
        $doBuild = $false
        if ($Auto) {
            $doBuild = $true
        } else {
            $ans = Read-Host 'Ban co muon tu dong cai Rust + C++ Build Tools va bien dich ngay khong? (Y/N, mac dinh Y)'
            if ([string]::IsNullOrWhiteSpace($ans) -or $ans -match '^[Yy]') {
                $doBuild = $true
            }
        }
        if ($doBuild) {
            Install-RustAndBuildWorkspace
        } else {
            throw ('Thieu file chay trong target\release\: ' + ($missingCore -join ', ') + '. Copy tu may cu hoac chay lai voi --with-build-tools.')
        }
    } else {
        Write-Ok 'Tat ca binary Release chinh da co san (khong can cai Rust/Build Tools tren VPS).'
        if ($missingMigrate) {
            Write-Info 'Luu y: target\release\migrate_mongodb.exe chua co (chi can neu nhap JSON cu; EJSON restore dung mongosh).'
        }
    }

    # =========================================================================
    # [5/8] CAU HINH IP & CONG (config.json + server.properties)
    # =========================================================================
    Write-Section '[5/8] Cau hinh IP & cong mang (config.json + server.properties)'
    $configPath = Join-Path $root 'config.json'
    $propPath = Join-Path $root 'server.properties'
    $props = Read-ServerProperties

    $configObj = $null
    if (Test-Path -LiteralPath $configPath -PathType Leaf) {
        $configObj = Get-Content -LiteralPath $configPath -Raw -Encoding UTF8 | ConvertFrom-Json
    }

    $curIp = if ($configObj -and $configObj.ip) { [string]$configObj.ip } elseif ($props['server.advertised_host']) { $props['server.advertised_host'] } else { '127.0.0.1' }
    $curGamePort = if ($configObj -and $configObj.game_port) { [int]$configObj.game_port } elseif ($props['server.port']) { [int]$props['server.port'] } else { 14445 }
    $curWebBind = if ($configObj -and $configObj.account_web_bind) { [string]$configObj.account_web_bind } elseif ($props['server.account_web_bind']) { $props['server.account_web_bind'] } else { '0.0.0.0:80' }
    $curWebPort = 80
    if ($curWebBind -match ':([0-9]+)$') {
        $curWebPort = [int]$matches[1]
    }

    $lanIp = Get-DetectedLanIp
    $pubIp = Get-DetectedPublicIp
    $ghEp = Get-GithubServerEndpoint
    Write-Info ("IP hien tai trong config.json : $curIp (Game port: $curGamePort, Web port: $curWebPort)")
    if ($ghEp) { Write-Info ("IP tu GitHub (ip.txt)         : " + $ghEp.Host + ":" + $ghEp.Port) }
    if ($pubIp) { Write-Info ("IP Public phat hien duoc      : $pubIp") }
    if ($lanIp) { Write-Info ("IP LAN noi bo phat hien duoc  : $lanIp") }

    $newIp = $curIp
    $newGamePort = $curGamePort
    $newWebPort = $curWebPort

    if (-not [string]::IsNullOrWhiteSpace($PublicIp)) {
        $newIp = $PublicIp.Trim()
    } elseif ($Auto) {
        if ($ghEp) {
            $newIp = $ghEp.Host
            if ($GamePort -le 0) { $newGamePort = $ghEp.Port }
            Write-Ok ("Tu dong lay IP/Port tu GitHub ip.txt: ${newIp}:${newGamePort}")
        }
    } else {
        $defaultIp = if ($ghEp) { $ghEp.Host } else { $curIp }
        Write-Host ''
        Write-Host '  Nhap IP/Domain cho Client ket noi:'
        if ($ghEp) {
            Write-Host ("    - Nhan Enter de dung IP tu GitHub ip.txt: " + $ghEp.Host)
            Write-Host ("    - Go 'keep'   de giu IP cu              : $curIp")
        } else {
            Write-Host ("    - Nhan Enter de giu nguyen: $curIp")
        }
        if ($pubIp) { Write-Host ("    - Go 'public' de dung IP Public: $pubIp") }
        if ($lanIp) { Write-Host ("    - Go 'lan'    de dung IP LAN   : $lanIp") }
        $inIp = (Read-Host '  IP/Domain').Trim()
        if ([string]::IsNullOrWhiteSpace($inIp)) {
            $newIp = $defaultIp
        } elseif ($inIp -ieq 'keep') {
            $newIp = $curIp
        } elseif ($inIp -ieq 'github' -and $ghEp) {
            $newIp = $ghEp.Host
        } elseif ($inIp -ieq 'public' -and $pubIp) {
            $newIp = $pubIp
        } elseif ($inIp -ieq 'lan' -and $lanIp) {
            $newIp = $lanIp
        } else {
            $newIp = $inIp
        }
    }

    if ($GamePort -gt 0) {
        $newGamePort = $GamePort
    } elseif (-not $Auto) {
        $defaultGamePort = if ($ghEp) { $ghEp.Port } else { $curGamePort }
        $inGamePort = (Read-Host "  Cong Game Server (Enter = $defaultGamePort)").Trim()
        if ($inGamePort -match '^[0-9]+$') {
            $newGamePort = [int]$inGamePort
        } else {
            $newGamePort = $defaultGamePort
        }
    }

    if ($WebPort -gt 0) {
        $newWebPort = $WebPort
    } elseif (-not $Auto) {
        $inWebPort = (Read-Host "  Cong Account Web (Enter de giu $curWebPort)").Trim()
        if ($inWebPort -match '^[0-9]+$') {
            $newWebPort = [int]$inWebPort
        }
    }

    if (-not (Test-ValidHost $newIp)) {
        throw "IP/Domain khong hop le: $newIp"
    }
    if ($newGamePort -lt 1 -or $newGamePort -gt 65535) {
        throw "Cong Game khong hop le: $newGamePort"
    }
    if ($newWebPort -lt 1 -or $newWebPort -gt 65535) {
        throw "Cong Web khong hop le: $newWebPort"
    }

    $newWebBind = "0.0.0.0:$newWebPort"
    $networkChanged = ($newIp -ne $curIp) -or ($newGamePort -ne $curGamePort) -or ($newWebBind -ne $curWebBind)

    if ($networkChanged -or -not (Test-Path -LiteralPath $configPath -PathType Leaf)) {
        if (-not $configObj) {
            $configObj = [ordered]@{
                ip = $newIp
                bind_ip = '0.0.0.0'
                game_port = $newGamePort
                account_web_bind = $newWebBind
            }
        } else {
            $configObj.ip = $newIp
            $configObj.game_port = $newGamePort
            $configObj.account_web_bind = $newWebBind
        }
        $jsonText = ($configObj | ConvertTo-Json -Depth 16) + "`r`n"
        [System.IO.File]::WriteAllText($configPath, $jsonText, $script:Utf8NoBom)
        Update-ServerProperty -Path $propPath -Updates @{
            'server.advertised_host' = $newIp
            'server.port' = [string]$newGamePort
            'server.account_web_bind' = $newWebBind
        }
        Write-Ok ("Da cap nhat config.json & server.properties -> IP=$newIp, Game=$newGamePort, Web=$newWebBind")
    } else {
        Write-Ok ("Giu nguyen cau hinh mang: IP=$curIp, Game=$curGamePort, Web=$curWebBind")
    }

    # Validate config.json via existing load_config.ps1
    $global:LASTEXITCODE = 0
    $cfgCheck = & (Join-Path $root 'load_config.ps1') 2>&1
    if (($LASTEXITCODE -and $LASTEXITCODE -ne 0) -or (($cfgCheck -join "`n") -match 'NRO_CONFIG_ERROR=1')) {
        throw ('config.json khong hop le: ' + ($cfgCheck -join ' '))
    }

    # =========================================================================
    # [6/8] KHOI DONG MONGODB REPLICA SET & KHOI PHUC DATABASE
    # =========================================================================
    Write-Section '[6/8] Khoi dong MongoDB Replica Set (nro-rs) & Khoi tao Database'
    $global:LASTEXITCODE = 0
    & (Join-Path $PSScriptRoot 'start_mongodb.ps1')
    if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) {
        throw 'Khoi dong MongoDB Replica Set that bai.'
    }

    $props = Read-ServerProperties
    $mongoUri = if ($env:NRO_MONGODB_URI) { $env:NRO_MONGODB_URI } elseif ($props['database.mongodb_uri']) { $props['database.mongodb_uri'] } else { 'mongodb://127.0.0.1:27018/?replicaSet=nro-rs' }
    $mongoDb = if ($env:NRO_MONGODB_DATABASE) { $env:NRO_MONGODB_DATABASE } elseif ($props['database.mongodb_name']) { $props['database.mongodb_name'] } else { 'nrochill' }

    $collCount = Get-MongoCollectionCount -ShellPath $mongoshPath -Uri $mongoUri -Database $mongoDb
    Write-Info ("Database '$mongoDb' hien co $collCount collections.")

    $resolvedBackup = $BackupFile
    if ([string]::IsNullOrWhiteSpace($resolvedBackup)) {
        $backupDir = Join-Path $root 'backups'
        if (Test-Path -LiteralPath $backupDir -PathType Container) {
            $latest = Get-ChildItem -LiteralPath $backupDir -Filter 'mongodb-*.ejson' -File -ErrorAction SilentlyContinue |
                Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
            if ($latest) { $resolvedBackup = $latest.FullName }
        }
    }

    $gameDataBackup = if ($UpdateGameData) {
        if (-not [string]::IsNullOrWhiteSpace($BackupFile)) { $BackupFile } else { $resolvedBackup }
    } else { '' }
    if ($UpdateGameData -and [string]::IsNullOrWhiteSpace($gameDataBackup)) {
        throw 'Da bat -UpdateGameData nhung khong tim thay file backups\mongodb-*.ejson.'
    }
    if ($collCount -gt 0 -and -not ($ForceRestore -or $UpdateGameData -or $Auto)) {
        Write-Host '  [1] Giu nguyen database VPS (mac dinh).'
        Write-Host '  [2] Cap nhat item, map, skill... Giu du lieu nguoi choi.'
        $importMode = (Read-Host 'Chon [1/2]').Trim()
        if ($importMode -eq '2') {
            $gameDataBackup = $BackupFile
            if ([string]::IsNullOrWhiteSpace($gameDataBackup)) {
                if (-not [string]::IsNullOrWhiteSpace($resolvedBackup)) {
                    Write-Host ("  Snapshot moi nhat trong backups: " + (Split-Path -Leaf $resolvedBackup))
                    $inSnap = (Read-Host '  Dan duong dan snapshot EJSON (Enter = dung file moi nhat tren, go 0 = huy)').Trim().Trim('"')
                    if ($inSnap -ne '0' -and $inSnap -ine 'huy') {
                        $gameDataBackup = if ([string]::IsNullOrWhiteSpace($inSnap)) { $resolvedBackup } else { $inSnap }
                    }
                } else {
                    $gameDataBackup = (Read-Host 'Dan duong dan snapshot EJSON tu ban game can nap (Enter = huy cap nhat)').Trim().Trim('"')
                }
            }
        } elseif ($importMode -and $importMode -ne '1') {
            throw 'Che do import khong hop le.'
        }
    }

    if (-not [string]::IsNullOrWhiteSpace($gameDataBackup)) {
        if ($collCount -eq 0) {
            throw 'Database chua co du lieu. Nap snapshot day du bang --backup, bo --update-game-data.'
        }
        & (Join-Path $PSScriptRoot 'restore_mongodb.ps1') -BackupFile $gameDataBackup -GameDataOnly
        $collCount = Get-MongoCollectionCount -ShellPath $mongoshPath -Uri $mongoUri -Database $mongoDb
        Write-Ok "Da cap nhat du lieu game trong '$mongoDb'."
    } elseif ($ForceRestore) {
        if ([string]::IsNullOrWhiteSpace($resolvedBackup) -or -not (Test-Path -LiteralPath $resolvedBackup -PathType Leaf)) {
            throw 'Da bat -ForceRestore nhung khong tim thay file backup backups\mongodb-*.ejson.'
        }
        Write-Info ("Dang ghi de toan bo database '$mongoDb' tu snapshot: $resolvedBackup")
        $global:LASTEXITCODE = 0
        & (Join-Path $PSScriptRoot 'restore_mongodb.ps1') -BackupFile $resolvedBackup -Force
        if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw 'Khoi phuc snapshot EJSON that bai.' }
        $collCount = Get-MongoCollectionCount -ShellPath $mongoshPath -Uri $mongoUri -Database $mongoDb
        Write-Ok ("Da khoi phuc thanh cong $collCount collections vao '$mongoDb'.")
    } elseif ($collCount -gt 0) {
        Write-Ok ("Database '$mongoDb' da co san du lieu ($collCount collections) -> giu nguyen an toan.")
    } elseif (-not [string]::IsNullOrWhiteSpace($resolvedBackup) -and (Test-Path -LiteralPath $resolvedBackup -PathType Leaf)) {
        Write-Info ("Database trong -> tu dong nap snapshot moi nhat: $resolvedBackup")
        $global:LASTEXITCODE = 0
        & (Join-Path $PSScriptRoot 'restore_mongodb.ps1') -BackupFile $resolvedBackup
        if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw 'Tu dong nap snapshot EJSON that bai.' }
        $collCount = Get-MongoCollectionCount -ShellPath $mongoshPath -Uri $mongoUri -Database $mongoDb
        Write-Ok ("Da nap xong database tu snapshot: $collCount collections.")
    } else {
        $legacyDir = Join-Path $root 'data\mongodb'
        $legacyJsons = Get-ChildItem -LiteralPath $legacyDir -Filter '*.json' -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -ine 'drop_rules.json' }
        $migrateBin = Join-Path $root 'target\release\migrate_mongodb.exe'
        if (($legacyJsons | Measure-Object).Count -ge 3 -and (Test-Path -LiteralPath $migrateBin -PathType Leaf)) {
            Write-Info 'Database trong -> tim thay du lieu JSON cu trong data\mongodb, dang chay migrate_mongodb...'
            & $migrateBin --source $legacyDir --database $mongoDb --uri $mongoUri --import
            if ($LASTEXITCODE -ne 0) { throw 'migrate_mongodb --import that bai.' }
            & $migrateBin --source $legacyDir --database $mongoDb --uri $mongoUri --verify
            $collCount = Get-MongoCollectionCount -ShellPath $mongoshPath -Uri $mongoUri -Database $mongoDb
            Write-Ok ("Da nhap xong du lieu JSON cu: $collCount collections.")
        } else {
            Write-Warn "Database '$mongoDb' dang TRONG va chua co file backups\mongodb-*.ejson. Hay chay BackupForNewServer.bat o may cu, copy thu muc backups\ (hoac data\mongo-runtime\) sang day roi chay lai SetupNewServer.bat."
        }
    }

    # =========================================================================
    # [7/8] MO FIREWALL & DANG KY KHOI DONG TU DONG (TUY CHON)
    # =========================================================================
    Write-Section '[7/8] Cau hinh Windows Firewall & Tu khoi dong'
    $firewallOk = $false
    if ($SkipFirewall) {
        Write-Info 'Da bo qua buoc Firewall theo tham so --skip-firewall.'
    } else {
        $firewallOk = Set-FirewallRules -PortGame $newGamePort -PortWeb $newWebPort -AllowAdmin ([bool]$OpenAdminPort)
    }

    $autostartOk = $false
    if ($RegisterAutostart) {
        $autostartOk = Register-AutoStartTask
    } elseif (-not $Auto -and (Test-IsAdmin)) {
        $autoAns = Read-Host 'Dang ky tu dong chay server khi VPS khoi dong lai? (y/N)'
        if ($autoAns -match '^[Yy]') {
            $autostartOk = Register-AutoStartTask
        }
    }

    # =========================================================================
    # [8/8] KIEM TRA TOAN VEN HE THONG (nro-server.exe --check)
    # =========================================================================
    Write-Section '[8/8] Kiem tra toan ven du lieu (nro-server.exe --check)'
    $nroServerExe = Join-Path $root 'target\release\nro-server.exe'
    $oldEnv = @{
        NRO_USE_MONGODB = $env:NRO_USE_MONGODB
        NRO_MONGODB_URI = $env:NRO_MONGODB_URI
        NRO_MONGODB_DATABASE = $env:NRO_MONGODB_DATABASE
        NRO_DATA_DIR = $env:NRO_DATA_DIR
        NRO_LOG_FILE = $env:NRO_LOG_FILE
        NRO_LOG_CONSOLE = $env:NRO_LOG_CONSOLE
    }
    try {
        $env:NRO_USE_MONGODB = 'true'
        $env:NRO_MONGODB_URI = $mongoUri
        $env:NRO_MONGODB_DATABASE = $mongoDb
        $env:NRO_DATA_DIR = Join-Path $root 'data'
        $env:NRO_LOG_FILE = Join-Path $root 'logs\nro-server.log'
        $env:NRO_LOG_CONSOLE = 'true'
        & $nroServerExe --check
        if ($LASTEXITCODE -ne 0) {
            throw 'nro-server.exe --check bao loi. Kiem tra log o tren hoac logs\nro-server.log.'
        }
        Write-Ok 'nro-server.exe --check thanh cong 100%!'
    } finally {
        foreach ($kv in $oldEnv.GetEnumerator()) {
            if ($null -eq $kv.Value) {
                Remove-Item -Path ('Env:' + $kv.Key) -ErrorAction SilentlyContinue
            } else {
                Set-Item -Path ('Env:' + $kv.Key) -Value $kv.Value
            }
        }
    }

    # =========================================================================
    # TONG KET
    # =========================================================================
    Write-Section 'HOAN TAT CAI DAT SERVER MOI!'
    Write-Host ("  - MongoDB     : $mongodPath")
    Write-Host ("  - mongosh     : $mongoshPath")
    Write-Host ("  - Database    : $mongoDb ($collCount collections, replicaSet=nro-rs)")
    Write-Host ("  - Game Server : ${newIp}:${newGamePort}")
    Write-Host ("  - Account Web : http://${newIp}:${newWebPort}/")
    Write-Host ("  - Admin Web   : http://127.0.0.1:8080/ (chi dung noi bo)")
    Write-Host ("  - Firewall    : " + $(if ($SkipFirewall) { 'Bo qua' } elseif ($firewallOk) { "Da mo TCP $newGamePort, $newWebPort" } else { 'Chua mo (chay lai bang Admin)' }))
    if ($autostartOk) {
        Write-Host '  - Auto-Start  : Da bat (Scheduled Task: NRO-Chill-Server)'
    }
    if ($script:Warnings.Count -gt 0) {
        Write-Host ''
        Write-Host '  CANH BAO CAN LUU Y:' -ForegroundColor Yellow
        foreach ($w in $script:Warnings) {
            Write-Host ('    - ' + $w) -ForegroundColor Yellow
        }
    }
    Write-Host ''
    Write-Host '  De chay server ngay: chay lenh "NroChill.bat vps" (hoac mo NroChill.bat chon [2]).'
    Write-Host '===================================================================='

    $launchNow = [bool]$StartServer
    if (-not $launchNow -and -not $Auto) {
        $startAns = Read-Host 'Khoi dong server ngay bay gio (NroChill.bat vps)? (y/N)'
        if ($startAns -match '^[Yy]') {
            $launchNow = $true
        }
    }
    if ($launchNow) {
        Write-Info 'Dang khoi dong server (NroChill.bat vps)...'
        & cmd.exe /c ('"' + (Join-Path $root 'NroChill.bat') + '" vps')
        $script:ExitCode = $LASTEXITCODE
    }
} catch {
    $script:ExitCode = 1
    Write-Host ''
    Write-Err ('CAI DAT GAP LOI: ' + $_.Exception.Message)
    Write-Host '  Xem chi tiet o tren. Ban co the chay lai SetupNewServer.bat sau khi khac phuc.'
}

if (-not $NoPause -and -not $Auto) {
    Write-Host ''
    Read-Host 'Nhan Enter de dong cua so nay' | Out-Null
}
exit $script:ExitCode
