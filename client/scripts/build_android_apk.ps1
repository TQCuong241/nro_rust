param(
    [switch]$Release,
    [switch]$Install,
    [string]$ServerHost = '127.0.0.1',
    [int]$ServerPort = 14445,
    [string]$ServerName = 'Ngoc Rong Chill',
    [string]$WebsiteUrl = '',
    [string]$OutApk = ''
)

$ErrorActionPreference = 'Stop'
$projectDir = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $projectDir

if (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe") {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

function Find-AndroidToolchain {
    $sdk = $env:ANDROID_HOME
    if (-not $sdk) { $sdk = $env:ANDROID_SDK_ROOT }
    $ndk = $env:ANDROID_NDK_HOME
    $jdk = $env:JAVA_HOME

    # Auto-detect standard Android Studio SDK
    if (-not $sdk) {
        $cand = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
        if (Test-Path -LiteralPath $cand -PathType Container) { $sdk = $cand }
    }
    if ($sdk -and -not $ndk) {
        $ndkRoot = Join-Path $sdk 'ndk'
        if (Test-Path -LiteralPath $ndkRoot -PathType Container) {
            $latest = Get-ChildItem -LiteralPath $ndkRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
            if ($latest) { $ndk = $latest.FullName }
        }
    }

    # Auto-detect Unity Editor bundled AndroidPlayer (SDK + NDK + OpenJDK)
    if (-not $sdk -or -not $ndk -or -not $jdk) {
        $unityEditors = Get-ChildItem 'C:\Program Files\Unity\Hub\Editor' -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending
        foreach ($ed in $unityEditors) {
            $ap = Join-Path $ed.FullName 'Editor\Data\PlaybackEngines\AndroidPlayer'
            if (-not (Test-Path -LiteralPath $ap -PathType Container)) { continue }
            if (-not $sdk -and (Test-Path -LiteralPath (Join-Path $ap 'SDK') -PathType Container)) {
                $sdk = Join-Path $ap 'SDK'
            }
            if (-not $ndk -and (Test-Path -LiteralPath (Join-Path $ap 'NDK') -PathType Container)) {
                $ndk = Join-Path $ap 'NDK'
            }
            if (-not $jdk -and (Test-Path -LiteralPath (Join-Path $ap 'OpenJDK\bin\javac.exe') -PathType Leaf)) {
                $jdk = Join-Path $ap 'OpenJDK'
            }
        }
    }

    if (-not $sdk -or -not $ndk) {
        throw 'Missing Android SDK or NDK. Install Android Studio / Unity Android Build Support and set ANDROID_HOME & ANDROID_NDK_HOME.'
    }
    if (-not $jdk -or -not (Test-Path -LiteralPath (Join-Path $jdk 'bin\javac.exe') -PathType Leaf)) {
        $javacCmd = Get-Command javac.exe -ErrorAction SilentlyContinue
        if ($javacCmd) { $jdk = Split-Path -Parent (Split-Path -Parent $javacCmd.Source) }
    }
    if (-not $jdk -or -not (Test-Path -LiteralPath (Join-Path $jdk 'bin\javac.exe') -PathType Leaf)) {
        throw 'Missing JDK (javac.exe / keytool.exe). Install OpenJDK 17+ and set JAVA_HOME.'
    }

    $buildTools = Get-ChildItem -LiteralPath (Join-Path $sdk 'build-tools') -Directory | Sort-Object Name -Descending | Select-Object -First 1
    if (-not $buildTools) { throw "No Android build-tools found under $sdk\build-tools" }

    $platformDir = Join-Path $sdk 'platforms\android-34'
    if (-not (Test-Path -LiteralPath (Join-Path $platformDir 'android.jar') -PathType Leaf)) {
        $platformDir = (Get-ChildItem -LiteralPath (Join-Path $sdk 'platforms') -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
    }
    $androidJar = Join-Path $platformDir 'android.jar'
    if (-not (Test-Path -LiteralPath $androidJar -PathType Leaf)) {
        throw "android.jar not found under $sdk\platforms"
    }

    return @{
        Sdk = $sdk
        Ndk = $ndk
        Jdk = $jdk
        BuildTools = $buildTools.FullName
        AndroidJar = $androidJar
        NdkBin = Join-Path $ndk 'toolchains\llvm\prebuilt\windows-x86_64\bin'
    }
}

$tc = Find-AndroidToolchain
Write-Host ("ANDROID_SDK = " + $tc.Sdk) -ForegroundColor Green
Write-Host ("ANDROID_NDK = " + $tc.Ndk) -ForegroundColor Green
Write-Host ("JAVA_HOME   = " + $tc.Jdk) -ForegroundColor Green
Write-Host ("BUILD_TOOLS = " + $tc.BuildTools) -ForegroundColor Green

$env:JAVA_HOME = $tc.Jdk
$env:PATH = $tc.Jdk + '\bin;' + $tc.BuildTools + ';' + $tc.NdkBin + ';' + $env:PATH

# 1. Ensure Rust Android target
$targets = rustup target list --installed
if (-not ($targets -contains 'aarch64-linux-android')) {
    Write-Host '[*] Adding Rust target aarch64-linux-android...' -ForegroundColor Yellow
    rustup target add aarch64-linux-android
}

# 2. Build libcuongbro_client_rust.so (arm64-v8a) with all miniquad JNI symbols exported
$clangCmd = Join-Path $tc.NdkBin 'aarch64-linux-android23-clang.cmd'
if (-not (Test-Path -LiteralPath $clangCmd -PathType Leaf)) {
    $clangCmd = (Get-ChildItem -LiteralPath $tc.NdkBin -Filter 'aarch64-linux-android*-clang.cmd' | Sort-Object Name | Select-Object -First 1).FullName
}
$clangExe = Join-Path $tc.NdkBin 'clang.exe'
$targetTriple = ([IO.Path]::GetFileNameWithoutExtension($clangCmd) -replace '-clang$', '')
# Use clang.exe directly as the Rust linker to avoid Windows cmd.exe quote/comma mangling
# in NDK r26+ *-clang.cmd wrappers when rustc passes "-Wl,--version-script=...".
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = if (Test-Path -LiteralPath $clangExe -PathType Leaf) { $clangExe } else { $clangCmd }
$env:CC_aarch64_linux_android = $clangCmd
$env:AR_aarch64_linux_android = Join-Path $tc.NdkBin 'llvm-ar.exe'

$jniSyms = @(
    'JNI_OnLoad',
    'quad_main',
    'Java_quad_1native_QuadNative_activityOnCreate',
    'Java_quad_1native_QuadNative_activityOnResume',
    'Java_quad_1native_QuadNative_activityOnPause',
    'Java_quad_1native_QuadNative_activityOnDestroy',
    'Java_quad_1native_QuadNative_surfaceOnSurfaceCreated',
    'Java_quad_1native_QuadNative_surfaceOnSurfaceDestroyed',
    'Java_quad_1native_QuadNative_surfaceOnSurfaceChanged',
    'Java_quad_1native_QuadNative_surfaceOnTouch',
    'Java_quad_1native_QuadNative_surfaceOnKeyDown',
    'Java_quad_1native_QuadNative_surfaceOnKeyUp',
    'Java_quad_1native_QuadNative_surfaceOnCharacter'
)
$targetFlag = if (Test-Path -LiteralPath $clangExe -PathType Leaf) { "-C link-arg=--target=$targetTriple " } else { '' }
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = $targetFlag + (($jniSyms | ForEach-Object { "-C link-arg=-Wl,--export-dynamic-symbol=$_ -C link-arg=-Wl,-u,$_" }) -join ' ')

$profile = if ($Release) { 'release' } else { 'debug' }
$cargoArgs = @('build', '--lib', '--target', 'aarch64-linux-android')
if ($Release) { $cargoArgs += '--release' }

Write-Host ("==> Compiling Rust Android shared library ($profile)...") -ForegroundColor Cyan
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { throw 'cargo build for Android failed.' }

$soPath = Join-Path $projectDir "target\aarch64-linux-android\$profile\libcuongbro_client_rust.so"
if (-not (Test-Path -LiteralPath $soPath -PathType Leaf)) {
    throw "Expected shared library not found: $soPath"
}

# Verify exported JNI symbols
$nmOut = & (Join-Path $tc.NdkBin 'llvm-nm.exe') -D $soPath
foreach ($requiredSymbol in @(
    'Java_quad_1native_QuadNative_activityOnCreate',
    'Java_com_cuongbro_nrochill_QuadSurface_nativeImeMode',
    'Java_com_cuongbro_nrochill_MainActivity_nativeSetSafeInsets',
    'Java_com_cuongbro_nrochill_MainActivity_nativeImeDismissed',
    'quad_main'
)) {
    if (-not ($nmOut -match "T $requiredSymbol$")) {
        throw "Missing entry symbol $requiredSymbol in libcuongbro_client_rust.so."
    }
}
Write-Host ("[OK] Built libcuongbro_client_rust.so (" + [Math]::Round((Get-Item $soPath).Length / 1MB, 2) + ' MB, JNI symbols verified)') -ForegroundColor Green

# 3. Locate miniquad Java glue files in cargo registry
$miniquadDir = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src" -Recurse -Directory -Filter 'miniquad-*' -Depth 2 |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'java\MainActivity.java') -PathType Leaf } |
    Sort-Object Name -Descending | Select-Object -First 1
if (-not $miniquadDir) {
    throw 'Could not locate miniquad java templates in Cargo registry.'
}

# 4. Prepare Android APK build workspace
$workDir = Join-Path $projectDir "target\android-artifacts\$profile\work"
$apkOutDir = Join-Path $projectDir "target\android-artifacts\$profile\apk"
if (Test-Path -LiteralPath $workDir) { Remove-Item -LiteralPath $workDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path `
    $workDir, `
    $apkOutDir, `
    "$workDir\build\gen", `
    "$workDir\build\obj", `
    "$workDir\build\dex", `
    "$workDir\res\layout", `
    "$workDir\res\mipmap-xxhdpi", `
    "$workDir\assets", `
    "$workDir\java\com\cuongbro\nrochill", `
    "$workDir\java\quad_native", `
    "$workDir\lib\arm64-v8a" | Out-Null

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# App icon (reuse icon.png from legacy Unity project if available)
$hasIcon = $false
$iconCandidates = @(
    (Join-Path $projectDir 'assets\icon.png'),
    (Join-Path $projectDir 'legacy\CuongBro_Client\icon.png')
)
foreach ($ic in $iconCandidates) {
    if (Test-Path -LiteralPath $ic -PathType Leaf) {
        Copy-Item -LiteralPath $ic -Destination "$workDir\res\mipmap-xxhdpi\ic_launcher.png" -Force
        $hasIcon = $true
        break
    }
}
$iconAttr = if ($hasIcon) { ' android:icon="@mipmap/ic_launcher"' } else { '' }

# Write AndroidManifest.xml (Android 6.0 - Android 15+ compatible, android:exported="true")
$manifestXml = @"
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.cuongbro.nrochill"
    android:versionCode="1"
    android:versionName="1.0.0">
    <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="34" />
    <uses-feature android:glEsVersion="0x00020000" android:required="true" />
    <uses-permission android:name="android.permission.INTERNET" />
    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
    <application
        android:hasCode="true"
        android:label="$ServerName"$iconAttr
        android:usesCleartextTraffic="true"
        android:theme="@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen">
        <activity
            android:name=".MainActivity"
            android:label="$ServerName"
            android:exported="true"
            android:screenOrientation="sensorLandscape"
            android:windowSoftInputMode="adjustNothing|stateHidden"
            android:configChanges="orientation|keyboardHidden|screenSize|screenLayout|smallestScreenSize">
            <meta-data android:name="android.app.lib_name" android:value="cuongbro_client_rust" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"@
[System.IO.File]::WriteAllText("$workDir\AndroidManifest.xml", $manifestXml, $utf8NoBom)

# Layout xml
$layoutXml = @'
<?xml version="1.0" encoding="utf-8"?>
<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:orientation="vertical"
    android:layout_width="fill_parent"
    android:layout_height="fill_parent" />
'@
[System.IO.File]::WriteAllText("$workDir\res\layout\main.xml", $layoutXml, $utf8NoBom)

# Remove any legacy assets/client-config.json so neither the remote server list URL
# nor server IP is shipped in plaintext inside APK assets (pinned directly in Rust code).
$legacyCfgPath = "$workDir\assets\client-config.json"
if (Test-Path -LiteralPath $legacyCfgPath) {
    Remove-Item -LiteralPath $legacyCfgPath -Force
}

# Prepare Java sources: use custom MainActivity.java with full Android IME InputConnection
# (fixes Gboard/Samsung/Laban Key dropping characters after the first keypress).
$customMainAct = Join-Path $projectDir 'android\java\com\cuongbro\nrochill\MainActivity.java'
if (Test-Path -LiteralPath $customMainAct -PathType Leaf) {
    Copy-Item -LiteralPath $customMainAct -Destination "$workDir\java\com\cuongbro\nrochill\MainActivity.java" -Force
} else {
    $mainActSrc = Get-Content -LiteralPath (Join-Path $miniquadDir.FullName 'java\MainActivity.java') -Raw -Encoding UTF8
    $mainActSrc = $mainActSrc.Replace('TARGET_PACKAGE_NAME', 'com.cuongbro.nrochill').Replace('LIBRARY_NAME', 'cuongbro_client_rust')
    $mainActSrc = [regex]::Replace($mainActSrc, '(?m)^\s*//%.*$', '')
    [System.IO.File]::WriteAllText("$workDir\java\com\cuongbro\nrochill\MainActivity.java", $mainActSrc, $utf8NoBom)
}
Copy-Item -LiteralPath (Join-Path $miniquadDir.FullName 'java\QuadNative.java') -Destination "$workDir\java\quad_native\QuadNative.java" -Force

# 5. Package resources & assets with aapt
$aapt = Join-Path $tc.BuildTools 'aapt.exe'
$d8Jar = Join-Path $tc.BuildTools 'lib\d8.jar'
$zipalign = Join-Path $tc.BuildTools 'zipalign.exe'
$apksignerJar = Join-Path $tc.BuildTools 'lib\apksigner.jar'
$java = Join-Path $tc.Jdk 'bin\java.exe'
$javac = Join-Path $tc.Jdk 'bin\javac.exe'
$keytool = Join-Path $tc.Jdk 'bin\keytool.exe'

Push-Location -LiteralPath $workDir
try {
    Write-Host '==> Packaging Android resources (aapt)...' -ForegroundColor Cyan
    & $aapt package -f -F unaligned.apk -m -J build/gen -M AndroidManifest.xml -S res -A assets -I $tc.AndroidJar
    if ($LASTEXITCODE -ne 0) { throw 'aapt package failed.' }

    Write-Host '==> Compiling Java glue (javac -> d8)...' -ForegroundColor Cyan
    & $javac --release 8 -classpath $tc.AndroidJar -d build/obj `
        build/gen/com/cuongbro/nrochill/R.java `
        java/quad_native/QuadNative.java `
        java/com/cuongbro/nrochill/MainActivity.java
    if ($LASTEXITCODE -ne 0) { throw 'javac failed.' }

    $classFiles = @(Get-ChildItem -LiteralPath "$workDir\build\obj" -Recurse -Filter '*.class' -File | ForEach-Object { $_.FullName })
    & $java -cp $d8Jar com.android.tools.r8.D8 --min-api 23 --lib $tc.AndroidJar --output "$workDir\build\dex" @classFiles
    if ($LASTEXITCODE -ne 0) { throw 'd8 dexing failed.' }

    Copy-Item -LiteralPath "$workDir\build\dex\classes.dex" -Destination "$workDir\classes.dex" -Force
    & $aapt add unaligned.apk classes.dex | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'aapt add classes.dex failed.' }

    Copy-Item -LiteralPath $soPath -Destination "$workDir\lib\arm64-v8a\libcuongbro_client_rust.so" -Force
    & $aapt add unaligned.apk lib/arm64-v8a/libcuongbro_client_rust.so | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'aapt add native .so failed.' }

    $finalApk = if ([string]::IsNullOrWhiteSpace($OutApk)) {
        Join-Path $apkOutDir 'NroChill.apk'
    } else {
        [IO.Path]::GetFullPath($OutApk)
    }
    $finalDir = Split-Path -Parent $finalApk
    if ($finalDir -and -not (Test-Path -LiteralPath $finalDir)) {
        New-Item -ItemType Directory -Force -Path $finalDir | Out-Null
    }

    Write-Host '==> Aligning APK (zipalign)...' -ForegroundColor Cyan
    & $zipalign -f -p 4 unaligned.apk $finalApk
    if ($LASTEXITCODE -ne 0) { throw 'zipalign failed.' }

    # Keystore for signing
    $ksDir = Join-Path $env:USERPROFILE '.android'
    New-Item -ItemType Directory -Force -Path $ksDir | Out-Null
    $ksPath = Join-Path $ksDir 'nrochill_android.keystore'
    # Without the environment variable, keytool and apksigner prompt interactively.
    $keytoolPasswordArgs = @()
    $signerPasswordArgs = @()
    if ($env:NRO_ANDROID_KEYSTORE_PASSWORD) {
        $keytoolPasswordArgs = @('-storepass:env', 'NRO_ANDROID_KEYSTORE_PASSWORD', '-keypass:env', 'NRO_ANDROID_KEYSTORE_PASSWORD')
        $signerPasswordArgs = @('--ks-pass', 'env:NRO_ANDROID_KEYSTORE_PASSWORD', '--key-pass', 'env:NRO_ANDROID_KEYSTORE_PASSWORD')
    }
    if (-not (Test-Path -LiteralPath $ksPath -PathType Leaf)) {
        Write-Host '==> Generating signing keystore (~/.android/nrochill_android.keystore)...' -ForegroundColor Yellow
        & $keytool -genkeypair -v -keystore $ksPath -alias nrochill @keytoolPasswordArgs -dname 'CN=Ngoc Rong Chill,O=CuongBro,C=VN' -keyalg RSA -keysize 2048 -validity 10000
        if ($LASTEXITCODE -ne 0) { throw 'keytool failed.' }
    }

    Write-Host '==> Signing APK (apksigner v1+v2+v3)...' -ForegroundColor Cyan
    & $java -jar $apksignerJar sign --ks $ksPath --ks-key-alias nrochill @signerPasswordArgs --v1-signing-enabled true --v2-signing-enabled true --v3-signing-enabled true $finalApk
    if ($LASTEXITCODE -ne 0) { throw 'apksigner sign failed.' }

    Write-Host '==> Verifying APK signature...' -ForegroundColor Cyan
    & $java -jar $apksignerJar verify --print-certs $finalApk
    if ($LASTEXITCODE -ne 0) { throw 'apksigner verify failed.' }

    $apkSizeMb = [Math]::Round((Get-Item -LiteralPath $finalApk).Length / 1MB, 2)
    Write-Host "[OK] Build complete! APK: $finalApk ($apkSizeMb MB)" -ForegroundColor Green

    if ($Install) {
        Write-Host '==> Installing APK via adb...' -ForegroundColor Cyan
        & adb install -r $finalApk
    }
} finally {
    Pop-Location
}
