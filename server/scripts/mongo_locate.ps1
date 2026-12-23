# Shared MongoDB (mongod.exe) & MongoDB Shell (mongosh.exe) discovery helper
# Compatible with Windows PowerShell 5.1+ (Windows 10/11 & Windows Server 2019/2022/2025)

function Refresh-ProcessPathFromRegistry {
    try {
        $machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $currentParts = New-Object System.Collections.Generic.List[string]
        $seen = @{}
        foreach ($segment in (($env:PATH + ';' + $machinePath + ';' + $userPath) -split ';')) {
            $trimmed = $segment.Trim()
            if ([string]::IsNullOrWhiteSpace($trimmed)) { continue }
            $key = $trimmed.ToLowerInvariant()
            if (-not $seen.ContainsKey($key)) {
                $seen[$key] = $true
                $currentParts.Add($trimmed)
            }
        }
        $env:PATH = $currentParts -join ';'
    } catch {
    }
}

function Get-SavedMongoPaths {
    param([string]$RootDir)
    $cacheFile = Join-Path $RootDir 'runtime\mongo_paths.json'
    if (Test-Path -LiteralPath $cacheFile -PathType Leaf) {
        try {
            return (Get-Content -LiteralPath $cacheFile -Raw -Encoding UTF8 | ConvertFrom-Json)
        } catch {
        }
    }
    return $null
}

function Save-MongoPaths {
    param(
        [string]$RootDir,
        [string]$MongodPath = '',
        [string]$MongoshPath = ''
    )
    try {
        $runtimeDir = Join-Path $RootDir 'runtime'
        if (-not (Test-Path -LiteralPath $runtimeDir -PathType Container)) {
            New-Item -ItemType Directory -Force -Path $runtimeDir | Out-Null
        }
        $existing = Get-SavedMongoPaths -RootDir $RootDir
        $obj = [ordered]@{
            mongod = if (-not [string]::IsNullOrWhiteSpace($MongodPath)) { $MongodPath } elseif ($existing -and $existing.mongod) { [string]$existing.mongod } else { '' }
            mongosh = if (-not [string]::IsNullOrWhiteSpace($MongoshPath)) { $MongoshPath } elseif ($existing -and $existing.mongosh) { [string]$existing.mongosh } else { '' }
        }
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText((Join-Path $runtimeDir 'mongo_paths.json'), (($obj | ConvertTo-Json -Depth 4) + "`r`n"), $utf8NoBom)
    } catch {
    }
}

function Extract-ExePathFromCommandLine {
    param(
        [string]$CommandLine,
        [string]$ExeName
    )
    if ([string]::IsNullOrWhiteSpace($CommandLine)) { return $null }
    $escaped = [regex]::Escape($ExeName)
    if ($CommandLine -match ('"([^"]*' + $escaped + ')"')) {
        $cand = $matches[1].Trim()
        if (Test-Path -LiteralPath $cand -PathType Leaf) { return $cand }
    }
    if ($CommandLine -match ('([a-zA-Z]:\\[^\s"]*' + $escaped + ')')) {
        $cand = $matches[1].Trim()
        if (Test-Path -LiteralPath $cand -PathType Leaf) { return $cand }
    }
    return $null
}

function Get-AllProgramFilesDirs {
    $dirs = New-Object System.Collections.Generic.List[string]
    $seen = @{}
    foreach ($d in @($env:ProgramW6432, $env:ProgramFiles, ${env:ProgramFiles(x86)})) {
        if (-not [string]::IsNullOrWhiteSpace($d) -and (Test-Path -LiteralPath $d -PathType Container)) {
            $k = $d.ToLowerInvariant()
            if (-not $seen.ContainsKey($k)) {
                $seen[$k] = $true
                $dirs.Add($d)
            }
        }
    }
    return $dirs
}

function Get-FixedDriveRoots {
    $roots = New-Object System.Collections.Generic.List[string]
    try {
        foreach ($drive in [System.IO.DriveInfo]::GetDrives()) {
            if ($drive.DriveType -eq [System.IO.DriveType]::Fixed -and $drive.IsReady) {
                $roots.Add($drive.RootDirectory.FullName.TrimEnd('\'))
            }
        }
    } catch {
        $roots.Add('C:')
    }
    return $roots
}

function Resolve-ExeFromUserInput {
    param(
        [string]$InputPath,
        [string]$ExeName
    )
    if ([string]::IsNullOrWhiteSpace($InputPath)) { return $null }
    $p = $InputPath.Trim().Trim('"')
    if (Test-Path -LiteralPath $p -PathType Leaf) {
        if ((Split-Path -Leaf $p) -ieq $ExeName) { return [IO.Path]::GetFullPath($p) }
    }
    if (Test-Path -LiteralPath $p -PathType Container) {
        foreach ($sub in @($ExeName, ("bin\$ExeName"))) {
            $cand = Join-Path $p $sub
            if (Test-Path -LiteralPath $cand -PathType Leaf) { return [IO.Path]::GetFullPath($cand) }
        }
        $found = Get-ChildItem -LiteralPath $p -Filter $ExeName -Recurse -File -Depth 4 -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

function Find-MongodExecutable {
    param([string]$RootDir)

    Refresh-ProcessPathFromRegistry

    # 1. Explicit env override
    if (-not [string]::IsNullOrWhiteSpace($env:NRO_MONGOD_PATH)) {
        $resolved = Resolve-ExeFromUserInput -InputPath $env:NRO_MONGOD_PATH -ExeName 'mongod.exe'
        if ($resolved) { return $resolved }
    }

    # 2. Portable bundle inside server\runtime\mongodb
    if (-not [string]::IsNullOrWhiteSpace($RootDir)) {
        $portable = Join-Path $RootDir 'runtime\mongodb\bin\mongod.exe'
        if (Test-Path -LiteralPath $portable -PathType Leaf) { return $portable }
        $portableRoot = Join-Path $RootDir 'runtime\mongodb'
        if (Test-Path -LiteralPath $portableRoot -PathType Container) {
            $found = Get-ChildItem -LiteralPath $portableRoot -Filter 'mongod.exe' -Recurse -File -Depth 3 -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($found) { return $found.FullName }
        }
        # 3. Cached path from previous setup
        $saved = Get-SavedMongoPaths -RootDir $RootDir
        if ($saved -and $saved.mongod -and (Test-Path -LiteralPath $saved.mongod -PathType Leaf)) {
            return [string]$saved.mongod
        }
    }

    # 4. PATH lookup (after refreshing Machine + User PATH)
    $cmd = Get-Command mongod.exe -ErrorAction SilentlyContinue
    if ($cmd -and (Test-Path -LiteralPath $cmd.Source -PathType Leaf)) {
        return $cmd.Source
    }

    # 5. Running mongod.exe process
    try {
        $procs = Get-CimInstance Win32_Process -Filter "Name='mongod.exe'" -ErrorAction Stop
        foreach ($pr in $procs) {
            if ($pr.ExecutablePath -and (Test-Path -LiteralPath $pr.ExecutablePath -PathType Leaf)) {
                return [string]$pr.ExecutablePath
            }
            $ex = Extract-ExePathFromCommandLine -CommandLine $pr.CommandLine -ExeName 'mongod.exe'
            if ($ex) { return $ex }
        }
    } catch {
    }

    # 6. Installed Windows Service (catches MSI installs on ANY drive/folder!)
    try {
        $svcs = Get-CimInstance Win32_Service -Filter "Name LIKE '%mongo%' OR PathName LIKE '%mongod%'" -ErrorAction Stop
        foreach ($svc in $svcs) {
            $ex = Extract-ExePathFromCommandLine -CommandLine $svc.PathName -ExeName 'mongod.exe'
            if ($ex) { return $ex }
        }
    } catch {
    }

    # 7. Standard Program Files (64-bit ProgramW6432 + ProgramFiles + x86)
    foreach ($pf in (Get-AllProgramFilesDirs)) {
        $patterns = @(
            "$pf\MongoDB\Server\*\bin\mongod.exe",
            "$pf\MongoDB\bin\mongod.exe",
            "$pf\MongoDB\*\bin\mongod.exe"
        )
        foreach ($pat in $patterns) {
            $hit = Get-ChildItem -Path $pat -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
            if ($hit) { return $hit.FullName }
        }
    }

    # 8. Registry Uninstall entries (HKLM / WOW6432Node / HKCU)
    $regRoots = @(
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($rr in $regRoots) {
        try {
            $items = Get-ItemProperty -Path $rr -ErrorAction SilentlyContinue | Where-Object {
                $_.DisplayName -match 'MongoDB' -and $_.DisplayName -notmatch 'Compass|Shell|mongosh|Database Tools'
            }
            foreach ($it in $items) {
                foreach ($prop in @($it.InstallLocation, $it.DisplayIcon)) {
                    if ([string]::IsNullOrWhiteSpace($prop)) { continue }
                    $clean = ($prop -split ',')[0].Trim().Trim('"')
                    $res = Resolve-ExeFromUserInput -InputPath $clean -ExeName 'mongod.exe'
                    if ($res) { return $res }
                }
            }
        } catch {
        }
    }

    # 9. Common custom / portable / package-manager folders across all fixed drives
    foreach ($drv in (Get-FixedDriveRoots)) {
        $drivePatterns = @(
            "$drv\MongoDB\Server\*\bin\mongod.exe",
            "$drv\MongoDB\bin\mongod.exe",
            "$drv\MongoDB\*\bin\mongod.exe",
            "$drv\mongodb-*\bin\mongod.exe",
            "$drv\Program Files\MongoDB\Server\*\bin\mongod.exe",
            "$drv\ProgramData\chocolatey\bin\mongod.exe",
            "$drv\ProgramData\chocolatey\lib\mongodb*\tools\*\bin\mongod.exe",
            "$drv\Tools\MongoDB\*\bin\mongod.exe",
            "$drv\Users\*\scoop\apps\mongodb\current\bin\mongod.exe",
            "$drv\Users\*\AppData\Local\Programs\MongoDB\*\bin\mongod.exe"
        )
        foreach ($pat in $drivePatterns) {
            $hit = Get-ChildItem -Path $pat -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
            if ($hit) { return $hit.FullName }
        }
    }

    return $null
}

function Find-MongoshExecutable {
    param(
        [string]$RootDir,
        [string]$MongodPath = ''
    )

    Refresh-ProcessPathFromRegistry

    # 1. Explicit env override
    if (-not [string]::IsNullOrWhiteSpace($env:NRO_MONGOSH_PATH)) {
        $resolved = Resolve-ExeFromUserInput -InputPath $env:NRO_MONGOSH_PATH -ExeName 'mongosh.exe'
        if ($resolved) { return $resolved }
    }

    # 2. Portable bundle inside server\runtime\mongosh
    if (-not [string]::IsNullOrWhiteSpace($RootDir)) {
        foreach ($sub in @('runtime\mongosh\bin\mongosh.exe', 'runtime\mongosh\mongosh.exe')) {
            $portable = Join-Path $RootDir $sub
            if (Test-Path -LiteralPath $portable -PathType Leaf) { return $portable }
        }
        # 3. Cached path from previous setup
        $saved = Get-SavedMongoPaths -RootDir $RootDir
        if ($saved -and $saved.mongosh -and (Test-Path -LiteralPath $saved.mongosh -PathType Leaf)) {
            return [string]$saved.mongosh
        }
    }

    # 4. PATH lookup (after refreshing Machine + User PATH)
    $cmd = Get-Command mongosh.exe -ErrorAction SilentlyContinue
    if ($cmd -and (Test-Path -LiteralPath $cmd.Source -PathType Leaf)) {
        return $cmd.Source
    }

    # 5. Sibling to detected mongod.exe (some packages bundle mongosh beside mongod)
    if (-not [string]::IsNullOrWhiteSpace($MongodPath) -and (Test-Path -LiteralPath $MongodPath -PathType Leaf)) {
        $mongodDir = Split-Path -Parent $MongodPath
        $sibling = Join-Path $mongodDir 'mongosh.exe'
        if (Test-Path -LiteralPath $sibling -PathType Leaf) { return $sibling }
    }

    # 6. Current user LocalAppData + ALL user profiles (crucial when UAC elevates to a different Admin account!)
    $userCandidates = @(
        "$env:LOCALAPPDATA\Programs\mongosh\mongosh.exe",
        "$env:LOCALAPPDATA\Programs\mongosh\bin\mongosh.exe",
        "$env:LOCALAPPDATA\Microsoft\WinGet\Links\mongosh.exe"
    )
    foreach ($c in $userCandidates) {
        if (Test-Path -LiteralPath $c -PathType Leaf) { return $c }
    }

    $sysDrive = if ($env:SystemDrive) { $env:SystemDrive } else { 'C:' }
    $allUserPatterns = @(
        "$sysDrive\Users\*\AppData\Local\Programs\mongosh\mongosh.exe",
        "$sysDrive\Users\*\AppData\Local\Programs\mongosh\bin\mongosh.exe",
        "$sysDrive\Users\*\AppData\Local\Microsoft\WinGet\Links\mongosh.exe",
        "$sysDrive\Users\*\AppData\Local\Microsoft\WinGet\Packages\*mongosh*\*\bin\mongosh.exe",
        "$sysDrive\Users\*\AppData\Local\Microsoft\WinGet\Packages\*mongosh*\*\mongosh.exe",
        "$sysDrive\Users\*\scoop\shims\mongosh.exe",
        "$sysDrive\Users\*\scoop\apps\mongosh\current\bin\mongosh.exe",
        "$sysDrive\Users\*\scoop\apps\mongosh\current\mongosh.exe"
    )
    foreach ($pat in $allUserPatterns) {
        $hit = Get-ChildItem -Path $pat -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
        if ($hit) { return $hit.FullName }
    }

    # 7. Standard Program Files
    foreach ($pf in (Get-AllProgramFilesDirs)) {
        $patterns = @(
            "$pf\mongosh\mongosh.exe",
            "$pf\mongosh\bin\mongosh.exe",
            "$pf\MongoDB\mongosh*\mongosh.exe",
            "$pf\MongoDB\mongosh*\bin\mongosh.exe",
            "$pf\MongoDB\Server\*\bin\mongosh.exe"
        )
        foreach ($pat in $patterns) {
            $hit = Get-ChildItem -Path $pat -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
            if ($hit) { return $hit.FullName }
        }
    }

    # 8. Registry Uninstall entries (HKLM / WOW6432Node / HKCU)
    $regRoots = @(
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($rr in $regRoots) {
        try {
            $items = Get-ItemProperty -Path $rr -ErrorAction SilentlyContinue | Where-Object {
                $_.DisplayName -match 'MongoDB Shell|mongosh'
            }
            foreach ($it in $items) {
                foreach ($prop in @($it.InstallLocation, $it.DisplayIcon)) {
                    if ([string]::IsNullOrWhiteSpace($prop)) { continue }
                    $clean = ($prop -split ',')[0].Trim().Trim('"')
                    $res = Resolve-ExeFromUserInput -InputPath $clean -ExeName 'mongosh.exe'
                    if ($res) { return $res }
                }
            }
        } catch {
        }
    }

    # 9. Common custom / portable / package-manager folders across all fixed drives
    foreach ($drv in (Get-FixedDriveRoots)) {
        $drivePatterns = @(
            "$drv\mongosh\mongosh.exe",
            "$drv\mongosh\bin\mongosh.exe",
            "$drv\mongosh-*\bin\mongosh.exe",
            "$drv\MongoDB\mongosh*\bin\mongosh.exe",
            "$drv\ProgramData\chocolatey\bin\mongosh.exe"
        )
        foreach ($pat in $drivePatterns) {
            $hit = Get-ChildItem -Path $pat -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
            if ($hit) { return $hit.FullName }
        }
    }

    return $null
}
