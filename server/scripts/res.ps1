# Compatible with Windows PowerShell 5.1. Only res/x1..x4 belong in a public pack.
[CmdletBinding(DefaultParameterSetName='Install')]
param(
    [string]$Source,
    [Parameter(ParameterSetName='Pack', Mandatory)][switch]$Pack,
    [Parameter(ParameterSetName='Verify', Mandatory)][switch]$Verify
)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$data = Join-Path $root 'data'
$target = Join-Path $data 'res'
$zooms = 'x1','x2','x3','x4'
$settings = Join-Path $root 'res-source.local.json'
if (!(Test-Path -LiteralPath $settings)) { $settings = Join-Path $root 'res-source.json' }
$config = Get-Content -LiteralPath $settings -Raw -Encoding UTF8 | ConvertFrom-Json
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Assert-ResFile([string]$Name) {
    if ($Name -cnotmatch '^[A-Za-z0-9_$-]+(?:\.png)?\z' -or
        $Name -match '^(con|prn|aux|nul|com\d|lpt\d)(\.|$)') {
        throw "Unexpected res filename: $Name"
    }
}

function Assert-RegularPath([string]$Path) {
    if ([IO.File]::GetAttributes($Path) -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing to follow a link: $Path"
    }
}

function Get-ResFileHash($Algorithm, [string]$File) {
    $stream = [IO.File]::OpenRead($File)
    try { return [BitConverter]::ToString($Algorithm.ComputeHash($stream)).Replace('-','').ToLowerInvariant() }
    finally { $stream.Dispose() }
}

# Hash the files in ordinal path order. Repacking the same data on a VPS
# changes ZIP timestamps and compression, but must not change this digest.
function Get-ResInfo([string]$Folder) {
    Assert-RegularPath $Folder
    $counts = [ordered]@{}
    $manifest = New-Object Text.StringBuilder
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        foreach ($zoom in $zooms) {
            $dir = Join-Path $Folder $zoom
            Assert-RegularPath $dir
            $files = [IO.Directory]::GetFiles($dir)
            if (!$files.Length -or [IO.Directory]::GetDirectories($dir).Length) {
                throw "Expected a nonempty, flat folder: $dir"
            }
            $counts[$zoom] = $files.Length
            [Array]::Sort($files, [StringComparer]::Ordinal)
            foreach ($file in $files) {
                $name = [IO.Path]::GetFileName($file)
                Assert-ResFile $name
                Assert-RegularPath $file
                $hash = Get-ResFileHash $sha $file
                [void]$manifest.Append("$zoom/$name $hash").Append([char]10)
            }
        }
        $digest = $sha.ComputeHash([Text.Encoding]::ASCII.GetBytes($manifest.ToString()))
        return [ordered]@{ counts=$counts; sha256=[BitConverter]::ToString($digest).Replace('-','').ToLowerInvariant() }
    } finally { $sha.Dispose() }
}

function Test-ResCounts([string]$Folder) {
    foreach ($zoom in $zooms) {
        $dir = Join-Path $Folder $zoom
        if (![IO.Directory]::Exists($dir)) { return $false }
        Assert-RegularPath $dir
        if ([IO.Directory]::GetFiles($dir).Length -ne $config.counts.$zoom) { return $false }
    }
    return $true
}

function Confirm-Res([string]$Folder) {
    if (!(Test-ResCounts $Folder) -or (Get-ResInfo $Folder).sha256 -ne $config.sha256) {
        throw 'Wrong or damaged res pack. Check res-source.json, or restore the matching version. No existing files were overwritten.'
    }
}

function Receive-ResZip([uri]$Url, [string]$File) {
    if ($Url.UserInfo -or $Url.Scheme -notin 'http','https') {
        throw 'Use a public download URL without credentials.'
    }
    # Plain HTTP is only for the configured mirror. Authenticate the complete
    # ZIP against the repository before passing a single byte to the extractor.
    $pinned = $Url.Scheme -eq 'http'
    if ($pinned -and ($Url.AbsoluteUri -cne $config.source -or
        $config.archiveSha256 -notmatch '^[0-9a-f]{64}$' -or
        $config.archiveBytes -le 0 -or $config.archiveBytes -gt 512MB)) {
        throw 'HTTP requires the exact source URL, archiveBytes and archiveSha256 in res-source.json.'
    }
    Write-Host "[Res] Downloading from $($Url.Authority)..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $request = [Net.HttpWebRequest]::Create($Url)
    $request.AllowAutoRedirect = !$pinned
    $request.Timeout = 15000
    $request.ReadWriteTimeout = 30000
    $request.UserAgent = 'NRO-Res/1.0'
    $response = $request.GetResponse()
    try {
        if ([int]$response.StatusCode -ne 200 -or $response.ResponseUri.Scheme -ne $Url.Scheme) {
            throw 'Unexpected download response.'
        }
        if ($pinned -and $response.ContentLength -ne $config.archiveBytes) {
            throw 'Unexpected VPS archive length.'
        }
        $stream = $response.GetResponseStream()
        $out = [IO.File]::Create($File)
        try {
            $buffer = New-Object byte[] 65536
            while (($read = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                if ($out.Position + $read -gt 512MB) { throw 'Res download too large.' }
                $out.Write($buffer, 0, $read)
            }
        } finally { $out.Dispose() }
    } finally { $response.Dispose() }
    if ($pinned) {
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            if ((Get-ResFileHash $sha $File) -ne $config.archiveSha256) {
                throw 'VPS archive SHA-256 mismatch.'
            }
        } finally { $sha.Dispose() }
        Write-Host '[Res] VPS archive SHA-256 verified.'
    }
}

function Expand-Res([string]$Zip, [string]$Folder) {
    $archive = [IO.Compression.ZipFile]::OpenRead($Zip)
    try {
        $size = 0L
        if ($archive.Entries.Count -gt 50000) { throw 'Too many entries in res ZIP.' }
        foreach ($entry in $archive.Entries) {
            if (!$entry.Name) { continue }
            $item = $entry.FullName.Replace('\','/')
            if ($item -cnotmatch '^(?:[a-zA-Z0-9_-]+/)?(x[1-4])/([^/]+)\z') {
                throw "Unexpected entry in res ZIP: $item"
            }
            $zoom = $Matches[1]
            $name = $Matches[2]
            Assert-ResFile $name
            $size += $entry.Length
            if ($size -gt 512MB) { throw 'Res ZIP exceeds expected size.' }
            $file = Join-Path (Join-Path $Folder $zoom) $name
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $file, $false)
        }
    } finally { $archive.Dispose() }
}

function Save-ResPack([string]$Folder) {
    $info = Get-ResInfo $Folder
    $out = Join-Path $root 'downloads'
    [void][IO.Directory]::CreateDirectory($out)
    $zip = Join-Path $out 'res.zip'
    if (Test-Path -LiteralPath $zip) { throw "Move the old ZIP before creating a new one: $zip" }
    $tmp = Join-Path $out ([IO.Path]::GetRandomFileName())
    try {
        $archive = [IO.Compression.ZipFile]::Open($tmp, 'Create')
        try {
            foreach ($zoom in $zooms) {
                foreach ($file in [IO.Directory]::GetFiles((Join-Path $Folder $zoom))) {
                    $name = [IO.Path]::GetFileName($file)
                    Assert-ResFile $name
                    Assert-RegularPath $file
                    [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file, "$zoom/$name")
                }
            }
        } finally { $archive.Dispose() }
        [IO.File]::Move($tmp, $zip)
    } finally { if ([IO.File]::Exists($tmp)) { [IO.File]::Delete($tmp) } }
    $info.archiveBytes = ([IO.FileInfo]$zip).Length
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $info.archiveSha256 = Get-ResFileHash $sha $zip }
    finally { $sha.Dispose() }
    Write-Host "[Res] Created $zip"
    Write-Host '[Res] Set source to your public HTTPS URL in res-source.json. Pack metadata:'
    Write-Host ($info | ConvertTo-Json)
}

if ($Pack) {
    if (!$Source) { $Source = $target }
    Save-ResPack (Resolve-Path -LiteralPath $Source).Path
    return
}
if ($Verify) {
    Confirm-Res $target
    Write-Host '[Res] Verified x1-x4 and SHA-256.'
    return
}
if (Test-Path -LiteralPath $target) {
    Assert-RegularPath $target
    if (Test-ResCounts $target) {
        Confirm-Res $target
        Write-Host '[Res] x1-x4 already present. Skipping download.'
        return
    }
}

if (!$Source) { $Source = $env:NRO_RES_SOURCE }
if (!$Source) { $Source = $config.source }
if (!$Source) { throw 'Set source in res-source.json.' }
$work = Join-Path $data ('.res-' + [Guid]::NewGuid().ToString('N'))
$stage = Join-Path $work 'res'
try {
    foreach ($zoom in $zooms) { [void][IO.Directory]::CreateDirectory((Join-Path $stage $zoom)) }
    if ($Source -match '^https?://') {
        $zip = Join-Path $work 'res.zip'
        try { Receive-ResZip $Source $zip }
        catch {
            if ($Source -cne $config.source -or $config.fallback -notmatch '^https://' -or $Source -eq $config.fallback) { throw }
            Write-Warning "[Res] Primary download failed. Trying HTTPS fallback. $($_.Exception.Message)"
            Receive-ResZip $config.fallback $zip
        }
        Expand-Res $zip $stage
    } elseif ($Source -match '^[a-z]+://') {
        throw 'Use a public HTTPS download link.'
    } elseif (Test-Path -LiteralPath $Source -PathType Container) {
        $local = (Resolve-Path -LiteralPath $Source).Path
        Confirm-Res $local
        foreach ($zoom in $zooms) {
            foreach ($file in [IO.Directory]::GetFiles((Join-Path $local $zoom))) {
                [IO.File]::Copy($file, (Join-Path (Join-Path $stage $zoom) ([IO.Path]::GetFileName($file))))
            }
        }
    } elseif (Test-Path -LiteralPath $Source -PathType Leaf) {
        Expand-Res (Resolve-Path -LiteralPath $Source).Path $stage
    } else {
        throw 'Expected a public HTTPS URL, local ZIP, or a folder containing x1 to x4.'
    }
    Confirm-Res $stage
    if (!(Test-Path -LiteralPath $target)) {
        [IO.Directory]::Move($stage, $target)
    } else {
        # Preflight a partial install before writing. A custom pack on a VPS may
        # have fewer files than the default pack and must not be mixed with it.
        foreach ($zoom in $zooms) {
            $dir = Join-Path $target $zoom
            if (![IO.Directory]::Exists($dir)) { continue }
            Assert-RegularPath $dir
            foreach ($old in [IO.Directory]::GetFiles($dir)) {
                Assert-RegularPath $old
                $new = Join-Path (Join-Path $stage $zoom) ([IO.Path]::GetFileName($old))
                if (![IO.File]::Exists($new) -or ![Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($old), [IO.File]::ReadAllBytes($new))) {
                    throw "Existing file differs from the selected pack: $old. Back up the old res folder before switching versions."
                }
            }
        }
        foreach ($zoom in $zooms) {
            $dir = Join-Path $target $zoom
            [void][IO.Directory]::CreateDirectory($dir)
            Assert-RegularPath $dir
            foreach ($file in [IO.Directory]::GetFiles((Join-Path $stage $zoom))) {
                $dest = Join-Path $dir ([IO.Path]::GetFileName($file))
                if (![IO.File]::Exists($dest)) { [IO.File]::Move($file, $dest) }
            }
        }
        Confirm-Res $target
    }
    Write-Host '[Res] Installed and verified x1-x4.'
} finally {
    if ([IO.Directory]::Exists($work) -and [IO.Path]::GetDirectoryName($work) -eq $data -and
        [IO.Path]::GetFileName($work) -match '^\.res-[a-f0-9]{32}$') {
        Assert-RegularPath $work
        [IO.Directory]::Delete($work, $true)
    }
}
