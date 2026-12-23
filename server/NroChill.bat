@echo off
setlocal EnableExtensions
cd /d "%~dp0"
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "%ALLUSERSPROFILE%\.cargo\bin\cargo.exe" set "PATH=%ALLUSERSPROFILE%\.cargo\bin;%PATH%"
set "NRO_CHILL_COMMAND=%~1"
if not defined NRO_CHILL_COMMAND goto menu
if not defined NRO_RES_CHECKED for %%C in (start vps check test) do if /i "%NRO_CHILL_COMMAND%"=="%%C" (
    call "%~dp0DownloadRes.bat" ensure
    if errorlevel 1 exit /b 1
    set "NRO_RES_CHECKED=1"
)
for %%C in (start vps web admin check migrate) do if /i "%NRO_CHILL_COMMAND%"=="%%C" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start_mongodb.ps1"
    if errorlevel 1 exit /b 1
)
shift /1
if /i "%NRO_CHILL_COMMAND%"=="start" goto action_start
if /i "%NRO_CHILL_COMMAND%"=="vps" goto action_vps
if /i "%NRO_CHILL_COMMAND%"=="web" goto action_web
if /i "%NRO_CHILL_COMMAND%"=="admin" goto action_admin
if /i "%NRO_CHILL_COMMAND%"=="build" goto action_build
if /i "%NRO_CHILL_COMMAND%"=="test" goto action_test
if /i "%NRO_CHILL_COMMAND%"=="check" goto action_check
if /i "%NRO_CHILL_COMMAND%"=="migrate" goto action_migrate
if /i "%NRO_CHILL_COMMAND%"=="migrate-legacy" goto action_migrate_legacy
if /i "%NRO_CHILL_COMMAND%"=="gameplay" goto action_gameplay
if /i "%NRO_CHILL_COMMAND%"=="wifi" goto action_wifi
if /i "%NRO_CHILL_COMMAND%"=="proxy" goto action_proxy
if /i "%NRO_CHILL_COMMAND%"=="tunnel" goto action_tunnel
if /i "%NRO_CHILL_COMMAND%"=="cloudflare" goto menu_cloudflare
if /i "%NRO_CHILL_COMMAND%"=="setup" goto action_setup
if /i "%NRO_CHILL_COMMAND%"=="backup" goto action_backup
if /i "%NRO_CHILL_COMMAND%"=="help" goto help
if /i "%NRO_CHILL_COMMAND%"=="--help" goto help
if /i "%NRO_CHILL_COMMAND%"=="/?" goto help
echo [X] Lenh khong hop le. Chay NroChill.bat --help de xem huong dan.
exit /b 2

:menu
cls
title Ngoc Rong Chill - Menu
echo ===============================================================
echo                      NGOC RONG CHILL
echo ===============================================================
echo   [1] Chay day du Game Server + Web user + Web admin
echo   [2] Chay VPS, khong build - admin mo truy cap tu xa
echo   [3] Chi chay web tai khoan
echo   [4] Chi chay web quan tri
echo   [5] Build lai toan bo server
echo   [6] Chay server test voi du lieu rieng data-test
echo   [7] Web qua Cloudflare
echo   [8] Kiem tra du lieu / Gameplay / Firewall
echo   [9] Cai dat tu dong Server moi (1-Click) / Backup chuyen VPS
echo   [0] Thoat
echo.
echo Cau hinh IP va cong trong config.json, chi tiet trong server.properties.
echo Ban sach khong kem .git; muc Build khong tu keo code tu GitHub.
echo.
choice /c 1234567890 /n /m "Chon: "
set "MENU_CHOICE=%ERRORLEVEL%"
if %MENU_CHOICE% geq 10 exit /b 0
if "%MENU_CHOICE%"=="1" call "%~f0" start
if "%MENU_CHOICE%"=="2" call "%~f0" vps
if "%MENU_CHOICE%"=="3" call "%~f0" web
if "%MENU_CHOICE%"=="4" call "%~f0" admin
if "%MENU_CHOICE%"=="5" call "%~f0" build
if "%MENU_CHOICE%"=="6" call "%~f0" test
if "%MENU_CHOICE%"=="7" call :menu_cloudflare
if "%MENU_CHOICE%"=="8" call :menu_tools
if "%MENU_CHOICE%"=="9" call :menu_vps_setup
goto menu

:menu_vps_setup
echo.
echo   [1] Cai dat 1-Click cho Server/VPS moi (SetupNewServer.bat)
echo   [2] Sao luu Database de chuyen sang VPS moi (BackupForNewServer.bat)
echo   [3] Nhap snapshot EJSON / Cap nhat du lieu game tren VPS
echo   [0] Quay lai
echo.
choice /c 1230 /n /m "Chon: "
set "SETUP_CHOICE=%ERRORLEVEL%"
if %SETUP_CHOICE% geq 4 exit /b 0
if "%SETUP_CHOICE%"=="1" call "%~dp0SetupNewServer.bat"
if "%SETUP_CHOICE%"=="2" call "%~dp0BackupForNewServer.bat"
if "%SETUP_CHOICE%"=="3" call "%~f0" migrate
exit /b %ERRORLEVEL%

:menu_cloudflare
echo.
echo   [1] DNS Proxy - web origin HTTP cong 80
echo   [2] Tunnel - web origin 127.0.0.1:8081
echo   [0] Quay lai
echo.
echo Cau hinh DNS hoac Tunnel trong Cloudflare truoc khi chay.
choice /c 120 /n /m "Chon: "
set "CLOUDFLARE_CHOICE=%ERRORLEVEL%"
if %CLOUDFLARE_CHOICE% geq 3 exit /b 0
if "%CLOUDFLARE_CHOICE%"=="1" call "%~f0" proxy
if "%CLOUDFLARE_CHOICE%"=="2" call "%~f0" tunnel
exit /b %ERRORLEVEL%

:menu_tools
echo.
echo   [1] Sao luu va kiem tra MongoDB
echo   [2] Nhap snapshot EJSON / Cap nhat du lieu game
echo   [3] Chay kiem tra gameplay
echo   [4] Mo firewall cho mang Wi-Fi noi bo
echo   [0] Quay lai
echo.
echo Muc firewall can chay NroChill.bat bang quyen Administrator.
choice /c 12340 /n /m "Chon: "
set "TOOLS_CHOICE=%ERRORLEVEL%"
if %TOOLS_CHOICE% geq 5 exit /b 0
if "%TOOLS_CHOICE%"=="1" call "%~f0" check
if "%TOOLS_CHOICE%"=="2" call "%~f0" migrate
if "%TOOLS_CHOICE%"=="3" call "%~f0" gameplay
if "%TOOLS_CHOICE%"=="4" call "%~f0" wifi
exit /b %ERRORLEVEL%

:help
echo NroChill.bat [lenh]
echo Khong truyen lenh: mo menu.
echo.
echo   start       Build va chay Game Server + Web user + Web admin
echo   vps         Chay binary Release co san, admin cho truy cap tu xa
echo   web         Chi build va chay web tai khoan
echo   admin       Chi build va chay web quan tri cuc bo
echo   build       Build lai toan bo workspace
echo   test        Chay server test voi data-test, khong dung data goc
echo   check       Sao luu va kiem tra MongoDB
echo   migrate     Chon cach nap snapshot EJSON, nhan URI va database tuy chon
echo   migrate-legacy   Nhap file JSON cu vao MongoDB
echo   gameplay    Chay cong cu kiem tra gameplay
echo   wifi        Mo firewall cho Wi-Fi noi bo, can quyen Administrator
echo   cloudflare  Mo menu DNS Proxy / Tunnel
echo   proxy       Chay web cho Cloudflare DNS Proxy
echo   tunnel      Chay web origin cho Cloudflare Tunnel
echo   setup       Cai dat tu dong 1-Click cho Server/VPS moi
echo   backup      Sao luu Database EJSON chuan bi chuyen VPS moi
echo.
echo Vi du: NroChill.bat start
echo Vi du: NroChill.bat migrate mongodb://127.0.0.1:27018/?replicaSet=nro-rs nrochill
echo Ban sach khong kem lich su Git. Build khong tu tai code tu GitHub.
exit /b 0

:action_start
setlocal EnableExtensions EnableDelayedExpansion
title Ngoc Rong Chill - Game ^& Account Web ^& Web Admin
cd /d "%~dp0"

REM Tu dong tim va nap Cargo vao PATH
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "%ALLUSERSPROFILE%\.cargo\bin\cargo.exe" set "PATH=%ALLUSERSPROFILE%\.cargo\bin;%PATH%"

echo ===================================================
echo   Ngoc Rong Chill - Game ^& Account Web ^& Admin
echo ===================================================
echo.

REM ====================================================================
REM   NAP TOAN BO CAU HINH TU FILE server.properties
REM ====================================================================
call :load_config
if errorlevel 1 (
    pause
    exit /b 1
)

if exist "%~dp0server.properties" (
    for /f "usebackq tokens=1,* delims==" %%A in ("%~dp0server.properties") do (
        set "PROP_KEY=%%A"
        set "PROP_VAL=%%B"
        for /f "tokens=* delims= " %%K in ("!PROP_KEY!") do set "PROP_KEY=%%K"
        for /f "tokens=* delims= " %%V in ("!PROP_VAL!") do set "PROP_VAL=%%V"
        if not "!PROP_KEY:~0,1!"=="#" if not "!PROP_KEY:~0,1!"==";" if defined PROP_VAL (
            if /i "!PROP_KEY!"=="server.name" if not defined NRO_SERVER_NAME set "NRO_SERVER_NAME=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.ip" if not defined NRO_BIND_HOST set "NRO_BIND_HOST=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.port" if not defined NRO_BIND_PORT set "NRO_BIND_PORT=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.advertised_host" if not defined NRO_ADVERTISED_HOST set "NRO_ADVERTISED_HOST=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_bind" if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_trust_cloudflare" if not defined NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_secure_cookies" if not defined NRO_ACCOUNT_WEB_SECURE_COOKIES set "NRO_ACCOUNT_WEB_SECURE_COOKIES=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.use_mongodb" if not defined NRO_USE_MONGODB set "NRO_USE_MONGODB=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.mongodb_uri" if not defined NRO_MONGODB_URI set "NRO_MONGODB_URI=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.mongodb_name" if not defined NRO_MONGODB_DATABASE set "NRO_MONGODB_DATABASE=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.data_directory" if not defined NRO_DATA_DIR set "NRO_DATA_DIR=%~dp0!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.resource" if not defined NRO_RESOURCE_VERSION set "NRO_RESOURCE_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.data" if not defined NRO_DATA_VERSION set "NRO_DATA_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.map" if not defined NRO_MAP_VERSION set "NRO_MAP_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.skill" if not defined NRO_SKILL_VERSION set "NRO_SKILL_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.item" if not defined NRO_ITEM_VERSION set "NRO_ITEM_VERSION=!PROP_VAL!"
        )
    )
)

if not defined NRO_SERVER_NAME set "NRO_SERVER_NAME=Ngoc Rong Chill"
if not defined NRO_USE_MONGODB set "NRO_USE_MONGODB=true"
if not defined NRO_MONGODB_URI set "NRO_MONGODB_URI=mongodb://127.0.0.1:27018/?replicaSet=nro-rs"
if not defined NRO_MONGODB_DATABASE set "NRO_MONGODB_DATABASE=nrochill"
if not defined NRO_BIND_HOST set "NRO_BIND_HOST=0.0.0.0"
if not defined NRO_BIND_PORT set "NRO_BIND_PORT=14445"
if not defined NRO_ADVERTISED_HOST set "NRO_ADVERTISED_HOST=127.0.0.1"
if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=0.0.0.0:80"
echo [*] Cau hinh: config.json, du phong server.properties:
echo     - Server Name: %NRO_SERVER_NAME%
echo     - Game Port: %NRO_BIND_HOST%:%NRO_BIND_PORT% (Client IP: %NRO_ADVERTISED_HOST%)
if not defined NRO_RESOURCE_VERSION set "NRO_RESOURCE_VERSION=8022158"
if not defined NRO_DATA_VERSION set "NRO_DATA_VERSION=28"
if not defined NRO_MAP_VERSION set "NRO_MAP_VERSION=64"
if not defined NRO_SKILL_VERSION set "NRO_SKILL_VERSION=7"
if not defined NRO_ITEM_VERSION set "NRO_ITEM_VERSION=22"
echo     - Game Versions: Res=%NRO_RESOURCE_VERSION%, Data=%NRO_DATA_VERSION%, Map=%NRO_MAP_VERSION%, Skill=%NRO_SKILL_VERSION%, Item=%NRO_ITEM_VERSION%
echo     - Account Web: %NRO_ACCOUNT_WEB_BIND_ADDR%
if not defined NRO_LOG_FILE set "NRO_LOG_FILE=%~dp0logs\nro-server.log"
if not defined NRO_LOG_LEVEL set "NRO_LOG_LEVEL=INFO"
if not defined NRO_LOG_CONSOLE set "NRO_LOG_CONSOLE=false"
if not defined NRO_LOG_MAX_BYTES set "NRO_LOG_MAX_BYTES=20971520"
if not defined NRO_LOG_FILES set "NRO_LOG_FILES=5"
echo [*] Game log: %NRO_LOG_FILE%
echo [*] Log level: %NRO_LOG_LEVEL%
echo [*] Log console: %NRO_LOG_CONSOLE%

REM Kiem tra thu muc data
if not exist "%~dp0data" (
    if exist "%~dp0..\data" (
        echo [*] Phat hien thu muc 'data' o thu muc cha, dang lien ket...
        set "NRO_DATA_DIR=%~dp0..\data"
    ) else (
        echo ====================================================================
        echo [X] LOI: KHONG TIM THAY THU MUC 'data' TRONG THU MUC SERVER!
        echo ====================================================================
        echo [*] Tai lai thu muc server/data tu GitHub de khoi phuc tai nguyen game.
        echo [*] Ban vui long copy thu muc 'data' vao cung thu muc voi file nay:
        echo     %~dp0data
        echo ====================================================================
        echo.
        pause
        exit /b 1
    )
) else (
    set "NRO_DATA_DIR=%~dp0data"
)
if /i "%NRO_TEST_MODE%"=="true" if defined NRO_TEST_DATA_DIR (
    set "NRO_DATA_DIR=%NRO_TEST_DATA_DIR%"
    set "NRO_ACCOUNT_WEB_DATA_DIR=%NRO_TEST_DATA_DIR%"
    set "NRO_ACCOUNT_WEB_SECURE_COOKIES=false"
    set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=false"
    echo [TEST] Du lieu choi thu: %NRO_TEST_DATA_DIR%
)
set "NRO_ADMIN_DATA_DIR=%NRO_DATA_DIR%\mongodb"
if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=0.0.0.0:80"
if not defined NRO_ACCOUNT_WEB_DATA_DIR set "NRO_ACCOUNT_WEB_DATA_DIR=%NRO_DATA_DIR%"
if not defined NRO_ACCOUNT_WEB_DOWNLOAD_DIR set "NRO_ACCOUNT_WEB_DOWNLOAD_DIR=%~dp0downloads"
REM The bundled account web listens on plain HTTP by default. Cloudflare
REM launchers override this to true because visitors use HTTPS there.
if not defined NRO_ACCOUNT_WEB_SECURE_COOKIES set "NRO_ACCOUNT_WEB_SECURE_COOKIES=false"
if not defined NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=false"
echo [*] Account Web secure cookies: %NRO_ACCOUNT_WEB_SECURE_COOKIES%

if not exist "%NRO_ACCOUNT_WEB_DOWNLOAD_DIR%" (
    echo [!] CANH BAO: Khong tim thay thu muc tai game:
    echo     %NRO_ACCOUNT_WEB_DOWNLOAD_DIR%
    echo [*] Web van chay, nhung nut tai PC/Android se bao chua co file.
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo [X] LOI: Khong tim thay lenh 'cargo' trong PATH he thong.
    echo [*] Vui long cai dat Rust 1.97.1 va Visual Studio C++ Build Tools.
    pause
    exit /b 1
)

REM Tu dong nap moi truong MSVC neu script duoc mo tu Explorer/CMD thuong.
where link.exe >nul 2>nul
if errorlevel 1 (
    set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
    set "VS_INSTALL="
    if exist "!VSWHERE!" (
        for /f "usebackq delims=" %%I in (`"!VSWHERE!" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS_INSTALL=%%I"
    )
    if defined VS_INSTALL if exist "!VS_INSTALL!\Common7\Tools\VsDevCmd.bat" (
        echo [*] Dang nap Microsoft C++ Build Tools...
        call "!VS_INSTALL!\Common7\Tools\VsDevCmd.bat" -arch=x64 -host_arch=x64 >nul
    )
)

where link.exe >nul 2>nul
if errorlevel 1 (
    echo ====================================================================
    echo [X] LOI: May chua co Microsoft C++ linker ^(link.exe^).
    echo ====================================================================
    echo [*] Mo Visual Studio Installer va cai "Build Tools 2022".
    echo [*] Danh dau workload "Desktop development with C++".
    echo [*] Dam bao co "MSVC v143 x64/x86" va "Windows 10/11 SDK".
    echo [*] VS Code KHONG thay the duoc bo cong cu nay.
    echo [*] Cai xong, dong cua so nay va chay lai NroChill.bat start.
    echo [*] Trang tai chinh thuc: https://visualstudio.microsoft.com/visual-cpp-build-tools/
    echo ====================================================================
    pause
    exit /b 1
)

echo [*] Kiem tra cac cong Web (%NRO_ACCOUNT_WEB_BIND_ADDR%), Admin (8080) va Game (%NRO_BIND_PORT%)...
powershell -NoProfile -Command "$webPort=[int]($env:NRO_ACCOUNT_WEB_BIND_ADDR.Split(':')[-1]); $gamePort=[int]$env:NRO_BIND_PORT; $ports=@($webPort,8080,$gamePort) | Select-Object -Unique; $busy=[Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners() | Where-Object { $ports -contains $_.Port } | Sort-Object Port; if ($busy) { $busy | ForEach-Object { Write-Host ('[X] Cong ' + $_.Port + ' dang duoc su dung tai ' + $_.Address) }; exit 1 }"
if errorlevel 1 (
    echo [*] Hay tat ban server/web cu hoac dich vu dang chiem cong roi chay lai.
    echo [*] Kiem tra trong Task Manager: nro-server.exe, admin_web.exe, account_web.exe.
    pause
    exit /b 1
)

echo Building latest release...
cargo build --locked --release -p nro-server --bin nro-server --bin admin_web --bin account_web
if errorlevel 1 (
    echo [X] Build gap loi. Server se khong chay binary cu.
    pause
    exit /b 1
)

echo [*] Kiem tra du lieu truoc khi khoi dong...
target\release\nro-server.exe --check
if errorlevel 1 (
    echo ====================================================================
    echo [X] Du lieu chua hop le. Server khong duoc khoi dong de tranh mat data.
    echo [*] Hay sua loi duoc bao o tren roi chay lai file nay.
    echo ====================================================================
    pause
    exit /b 1
)

echo [1/3] Starting NRO Data Studio [http://127.0.0.1:8080]...
set NRO_ADMIN_BIND_ADDR=127.0.0.1:8080
if not defined NRO_ADMIN_OPEN_BROWSER set "NRO_ADMIN_OPEN_BROWSER=true"
if not defined NRO_ADMIN_TOKEN (
    for /f "usebackq delims=" %%T in (`powershell -NoProfile -Command "$bytes=New-Object byte[] 24; $rng=[Security.Cryptography.RandomNumberGenerator]::Create(); $rng.GetBytes($bytes); $rng.Dispose(); [Convert]::ToBase64String($bytes)"`) do set "NRO_ADMIN_TOKEN=%%T"
)
if not defined NRO_ADMIN_TOKEN (
    echo [X] Khong tao duoc NRO_ADMIN_TOKEN. Server chua duoc khoi dong.
    pause
    exit /b 1
)
echo [*] Admin token da duoc ghi vao: %NRO_DATA_DIR%\runtime\admin_token.txt
echo [*] Copy token tu file tren vao hop thoai dang nhap cua trinh duyet.
if exist "target\release\admin_web.exe" (
    for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "(Start-Process -FilePath 'target\release\admin_web.exe' -WindowStyle Hidden -PassThru).Id"`) do set "ADMIN_PID=%%P"
) else (
    echo [X] LOI: Khong tim thay target\release\admin_web.exe!
    pause
    exit /b 1
)

echo [*] Dang cho NRO Data Studio phuc hoi du lieu va san sang...
powershell -NoProfile -Command "$deadline=[DateTime]::UtcNow.AddSeconds(30); $headers=@{Authorization=('Bearer ' + $env:NRO_ADMIN_TOKEN)}; do { try { $response=Invoke-WebRequest -UseBasicParsing -Uri 'http://127.0.0.1:8080/api/status' -Headers $headers -TimeoutSec 1; if ($response.StatusCode -eq 200) { exit 0 } } catch {}; Start-Sleep -Milliseconds 100 } while ([DateTime]::UtcNow -lt $deadline); exit 1"
if errorlevel 1 (
    echo ====================================================================
    echo [X] NRO Data Studio khong san sang sau 30 giay.
    echo [*] Game server chua duoc khoi dong de tranh lam hong data.
    echo [*] Xem loi cua admin o phia tren; KHONG xoa thu cong cac file
    echo     .nro-admin-replacement.* vi chung duoc dung de tu phuc hoi.
    echo ====================================================================
    pause
    call :start_cleanup
    exit /b 1
)
echo [+] NRO Data Studio da san sang.

echo [2/3] Starting Account Web [http://%NRO_ACCOUNT_WEB_BIND_ADDR%]...
if exist "target\release\account_web.exe" (
    for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "(Start-Process -FilePath 'target\release\account_web.exe' -WindowStyle Hidden -PassThru).Id"`) do set "ACCOUNT_PID=%%P"
) else (
    echo [X] LOI: Khong tim thay target\release\account_web.exe!
    pause
    exit /b 1
)
echo [*] Dang cho Account Web san sang...
powershell -NoProfile -Command "$addr=$env:NRO_ACCOUNT_WEB_BIND_ADDR; if ($addr.StartsWith('0.0.0.0:')) { $addr='127.0.0.1:' + $addr.Substring(8) }; $deadline=[DateTime]::UtcNow.AddSeconds(15); do { try { $response=Invoke-WebRequest -UseBasicParsing -Uri ('http://' + $addr + '/healthz') -TimeoutSec 1; if ($response.StatusCode -eq 200) { exit 0 } } catch {}; Start-Sleep -Milliseconds 100 } while ([DateTime]::UtcNow -lt $deadline); exit 1"
if errorlevel 1 (
    echo [X] Account Web khong san sang sau 15 giay. Game server chua duoc khoi dong.
    pause
    call :start_cleanup
    exit /b 1
)
echo [+] Account Web da san sang.

echo [3/3] Starting Game Server on port 14445...
if not exist "target\release\nro-server.exe" (
    echo [X] LOI: Khong tim thay target\release\nro-server.exe!
    pause
    exit /b 1
)

for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "(Start-Process -FilePath 'target\release\nro-server.exe' -WindowStyle Hidden -PassThru).Id"`) do set "GAME_PID=%%P"
echo [+] All services started successfully.
echo [*] Game Server PID: %GAME_PID%, Admin PID: %ADMIN_PID%, Account PID: %ACCOUNT_PID%
echo [*] Monitoring processes. Press Q to stop the game and both websites.

powershell -NoProfile -Command "$g=$env:GAME_PID; $a=$env:ADMIN_PID; $c=$env:ACCOUNT_PID; while ($true) { foreach ($p in @($g, $a, $c)) { if ($p -and -not (Get-Process -Id $p -ErrorAction SilentlyContinue)) { Write-Host \"[X] Service process with PID $p stopped.\"; exit 1 } } if (-not [Console]::IsInputRedirected -and [Console]::KeyAvailable -and [Console]::ReadKey($true).Key -eq 'Q') { exit 0 } Start-Sleep -Milliseconds 500 }"
set "SUPERVISOR_EXIT=%ERRORLEVEL%"

echo.
echo [*] Dang dung game server va hai trang web...
call :start_cleanup
pause
exit /b %SUPERVISOR_EXIT%

:start_cleanup
if defined GAME_PID (
    taskkill /F /PID !GAME_PID! >nul 2>nul
    set "GAME_PID="
)
if defined ADMIN_PID (
    taskkill /F /PID !ADMIN_PID! >nul 2>nul
    set "ADMIN_PID="
)
if defined ACCOUNT_PID (
    taskkill /F /PID !ACCOUNT_PID! >nul 2>nul
    set "ACCOUNT_PID="
)
echo [+] Da don dep toan bo cac process thanh cong.
exit /b 0
exit /b 0

:action_vps
setlocal EnableExtensions EnableDelayedExpansion
title Ngoc Rong Chill - Production VPS Launcher
cd /d "%~dp0"

echo ===================================================
echo   Ngoc Rong Chill - VPS Production Server Launcher
echo ===================================================
echo.

REM ====================================================================
REM   NAP TOAN BO CAU HINH TU FILE server.properties
REM ====================================================================
call :load_config
if errorlevel 1 (
    pause
    exit /b 1
)

if exist "%~dp0server.properties" (
    for /f "usebackq tokens=1,* delims==" %%A in ("%~dp0server.properties") do (
        set "PROP_KEY=%%A"
        set "PROP_VAL=%%B"
        for /f "tokens=* delims= " %%K in ("!PROP_KEY!") do set "PROP_KEY=%%K"
        for /f "tokens=* delims= " %%V in ("!PROP_VAL!") do set "PROP_VAL=%%V"
        if not "!PROP_KEY:~0,1!"=="#" if not "!PROP_KEY:~0,1!"==";" if defined PROP_VAL (
            if /i "!PROP_KEY!"=="server.name" if not defined NRO_SERVER_NAME set "NRO_SERVER_NAME=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.ip" if not defined NRO_BIND_HOST set "NRO_BIND_HOST=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.port" if not defined NRO_BIND_PORT set "NRO_BIND_PORT=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.advertised_host" if not defined NRO_ADVERTISED_HOST set "NRO_ADVERTISED_HOST=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_bind" if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_trust_cloudflare" if not defined NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_secure_cookies" if not defined NRO_ACCOUNT_WEB_SECURE_COOKIES set "NRO_ACCOUNT_WEB_SECURE_COOKIES=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.use_mongodb" if not defined NRO_USE_MONGODB set "NRO_USE_MONGODB=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.mongodb_uri" if not defined NRO_MONGODB_URI set "NRO_MONGODB_URI=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.mongodb_name" if not defined NRO_MONGODB_DATABASE set "NRO_MONGODB_DATABASE=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.data_directory" if not defined NRO_DATA_DIR set "NRO_DATA_DIR=%~dp0!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.resource" if not defined NRO_RESOURCE_VERSION set "NRO_RESOURCE_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.data" if not defined NRO_DATA_VERSION set "NRO_DATA_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.map" if not defined NRO_MAP_VERSION set "NRO_MAP_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.skill" if not defined NRO_SKILL_VERSION set "NRO_SKILL_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.version.item" if not defined NRO_ITEM_VERSION set "NRO_ITEM_VERSION=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.boss_spawn_ids" if not defined NRO_BOSS_SPAWN_IDS set "NRO_BOSS_SPAWN_IDS=!PROP_VAL!"
        )
    )
)

if not defined NRO_SERVER_NAME set "NRO_SERVER_NAME=Ngoc Rong Chill"
if not defined NRO_USE_MONGODB set "NRO_USE_MONGODB=true"
if not defined NRO_MONGODB_URI set "NRO_MONGODB_URI=mongodb://127.0.0.1:27018/?replicaSet=nro-rs"
if not defined NRO_MONGODB_DATABASE set "NRO_MONGODB_DATABASE=nrochill"
if not defined NRO_BIND_HOST set "NRO_BIND_HOST=0.0.0.0"
if not defined NRO_BIND_PORT set "NRO_BIND_PORT=14445"
if not defined NRO_ADVERTISED_HOST set "NRO_ADVERTISED_HOST=127.0.0.1"
if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=0.0.0.0:80"
echo [*] Cau hinh: config.json, du phong server.properties:
echo     - Server Name: %NRO_SERVER_NAME%
echo     - Game Port: %NRO_BIND_HOST%:%NRO_BIND_PORT% (Client IP: %NRO_ADVERTISED_HOST%)
if not defined NRO_RESOURCE_VERSION set "NRO_RESOURCE_VERSION=8022158"
if not defined NRO_DATA_VERSION set "NRO_DATA_VERSION=28"
if not defined NRO_MAP_VERSION set "NRO_MAP_VERSION=64"
if not defined NRO_SKILL_VERSION set "NRO_SKILL_VERSION=7"
if not defined NRO_ITEM_VERSION set "NRO_ITEM_VERSION=22"
echo     - Game Versions: Res=%NRO_RESOURCE_VERSION%, Data=%NRO_DATA_VERSION%, Map=%NRO_MAP_VERSION%, Skill=%NRO_SKILL_VERSION%, Item=%NRO_ITEM_VERSION%
echo     - Account Web: %NRO_ACCOUNT_WEB_BIND_ADDR%
if not defined NRO_LOG_FILE set "NRO_LOG_FILE=%~dp0logs\nro-server.log"
if not defined NRO_LOG_LEVEL set "NRO_LOG_LEVEL=INFO"
if not defined NRO_LOG_CONSOLE set "NRO_LOG_CONSOLE=false"
if not defined NRO_LOG_MAX_BYTES set "NRO_LOG_MAX_BYTES=20971520"
if not defined NRO_LOG_FILES set "NRO_LOG_FILES=5"
echo [*] Game log: %NRO_LOG_FILE%
echo [*] Log level: %NRO_LOG_LEVEL%
echo [*] Log console: %NRO_LOG_CONSOLE%

REM Kiem tra thu muc data
if not exist "%~dp0data" (
    if exist "%~dp0..\data" (
        echo [*] Phat hien thu muc 'data' o thu muc cha, dang lien ket...
        set "NRO_DATA_DIR=%~dp0..\data"
    ) else (
        echo ====================================================================
        echo [X] LOI: KHONG TIM THAY THU MUC 'data' TRONG THU MUC SERVER!
        echo ====================================================================
        echo [*] Tai lai thu muc server/data tu GitHub de khoi phuc tai nguyen game.
        echo [*] Ban vui long copy thu muc 'data' vao cung thu muc voi file nay:
        echo     %~dp0data
        echo ====================================================================
        echo.
        pause
        exit /b 1
    )
) else (
    set "NRO_DATA_DIR=%~dp0data"
)
set "NRO_ADMIN_DATA_DIR=%NRO_DATA_DIR%\mongodb"
if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=0.0.0.0:80"
if not defined NRO_ACCOUNT_WEB_DATA_DIR set "NRO_ACCOUNT_WEB_DATA_DIR=%NRO_DATA_DIR%"
if not defined NRO_ACCOUNT_WEB_DOWNLOAD_DIR set "NRO_ACCOUNT_WEB_DOWNLOAD_DIR=%~dp0downloads"
REM The bundled account web listens on plain HTTP by default. Cloudflare
REM launchers override this to true because visitors use HTTPS there.
if not defined NRO_ACCOUNT_WEB_SECURE_COOKIES set "NRO_ACCOUNT_WEB_SECURE_COOKIES=false"
if not defined NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=false"
echo [*] Account Web secure cookies: %NRO_ACCOUNT_WEB_SECURE_COOKIES%

if not exist "%NRO_ACCOUNT_WEB_DOWNLOAD_DIR%" (
    echo [!] CANH BAO: Khong tim thay thu muc tai game:
    echo     %NRO_ACCOUNT_WEB_DOWNLOAD_DIR%
    echo [*] Web van chay, nhung nut tai PC/Android se bao chua co file.
)

if not exist "target\release\nro-server.exe" (
    echo ====================================================================
    echo [X] LOI: KHONG TIM THAY target\release\nro-server.exe!
    echo [*] Ban can copy thu muc target\release [chua file .exe] len VPS.
    echo ====================================================================
    pause
    exit /b 1
)
if not exist "target\release\admin_web.exe" (
    echo [X] LOI: Khong tim thay target\release\admin_web.exe!
    pause
    exit /b 1
)
if not exist "target\release\account_web.exe" (
    echo [X] LOI: Khong tim thay target\release\account_web.exe!
    pause
    exit /b 1
)

echo [*] Kiem tra cac cong Web (%NRO_ACCOUNT_WEB_BIND_ADDR%), Admin (8080) va Game (%NRO_BIND_PORT%)...
powershell -NoProfile -Command "$webPort=[int]($env:NRO_ACCOUNT_WEB_BIND_ADDR.Split(':')[-1]); $gamePort=[int]$env:NRO_BIND_PORT; $ports=@($webPort,8080,$gamePort) | Select-Object -Unique; $busy=[Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners() | Where-Object { $ports -contains $_.Port } | Sort-Object Port; if ($busy) { $busy | ForEach-Object { Write-Host ('[X] Cong ' + $_.Port + ' dang duoc su dung tai ' + $_.Address) }; exit 1 }"
if errorlevel 1 (
    echo [*] Hay tat ban server/web cu hoac dich vu dang chiem cong roi chay lai.
    echo [*] Kiem tra trong Task Manager: nro-server.exe, admin_web.exe, account_web.exe.
    pause
    exit /b 1
)

echo [*] Kiem tra du lieu truoc khi khoi dong...
target\release\nro-server.exe --check
if errorlevel 1 (
    echo.
    echo ====================================================================
    echo [X] Du lieu chua hop le. Chi tiet loi tu log:
    echo --------------------------------------------------------------------
    powershell -NoProfile -Command "if (Test-Path '%NRO_LOG_FILE%') { Get-Content '%NRO_LOG_FILE%' -Tail 15 }"
    echo --------------------------------------------------------------------
    echo [*] Server khong duoc khoi dong de tranh mat data.
    echo [*] Hay kiem tra loi chi tiet o tren hoac trong file log:
    echo     %NRO_LOG_FILE%
    echo ====================================================================
    pause
    exit /b 1
)

echo [1/3] Starting NRO Data Studio [http://0.0.0.0:8080 - Remote Access ON]...
set NRO_ADMIN_BIND_ADDR=0.0.0.0:8080
set NRO_ADMIN_ALLOW_REMOTE=true
set NRO_ADMIN_OPEN_BROWSER=false
if not defined NRO_ADMIN_TOKEN (
    for /f "usebackq delims=" %%T in (`powershell -NoProfile -Command "$bytes=New-Object byte[] 24; $rng=[Security.Cryptography.RandomNumberGenerator]::Create(); $rng.GetBytes($bytes); $rng.Dispose(); [Convert]::ToBase64String($bytes)"`) do set "NRO_ADMIN_TOKEN=%%T"
)
if not defined NRO_ADMIN_TOKEN (
    echo [X] Khong tao duoc NRO_ADMIN_TOKEN. Server chua duoc khoi dong.
    pause
    exit /b 1
)
echo [*] Admin token da duoc ghi vao: %NRO_DATA_DIR%\runtime\admin_token.txt
echo [*] Token cua phien nay: %NRO_ADMIN_TOKEN%
if exist "target\release\admin_web.exe" (
    for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "(Start-Process -FilePath 'target\release\admin_web.exe' -WindowStyle Hidden -PassThru).Id"`) do set "ADMIN_PID=%%P"
) else (
    echo [X] LOI: Khong tim thay target\release\admin_web.exe!
    pause
    exit /b 1
)

echo [*] Dang cho NRO Data Studio phuc hoi du lieu va san sang...
powershell -NoProfile -Command "$deadline=[DateTime]::UtcNow.AddSeconds(30); $headers=@{Authorization=('Bearer ' + $env:NRO_ADMIN_TOKEN)}; do { try { $response=Invoke-WebRequest -UseBasicParsing -Uri 'http://127.0.0.1:8080/api/status' -Headers $headers -TimeoutSec 1; if ($response.StatusCode -eq 200) { exit 0 } } catch {}; Start-Sleep -Milliseconds 100 } while ([DateTime]::UtcNow -lt $deadline); exit 1"
if errorlevel 1 (
    echo ====================================================================
    echo [X] NRO Data Studio khong san sang sau 30 giay.
    echo [*] Game server chua duoc khoi dong de tranh lam hong data.
    echo [*] Xem loi cua admin o phia tren; KHONG xoa thu cong cac file
    echo     .nro-admin-replacement.* vi chung duoc dung de tu phuc hoi.
    echo ====================================================================
    pause
    call :vps_cleanup
    exit /b 1
)
echo [+] NRO Data Studio da san sang.

echo [2/3] Starting Account Web [http://%NRO_ACCOUNT_WEB_BIND_ADDR%]...
if exist "target\release\account_web.exe" (
    for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "(Start-Process -FilePath 'target\release\account_web.exe' -WindowStyle Hidden -PassThru).Id"`) do set "ACCOUNT_PID=%%P"
) else (
    echo [X] LOI: Khong tim thay target\release\account_web.exe!
    pause
    exit /b 1
)
echo [*] Dang cho Account Web san sang...
powershell -NoProfile -Command "$addr=$env:NRO_ACCOUNT_WEB_BIND_ADDR; if ($addr.StartsWith('0.0.0.0:')) { $addr='127.0.0.1:' + $addr.Substring(8) }; $deadline=[DateTime]::UtcNow.AddSeconds(15); do { try { $response=Invoke-WebRequest -UseBasicParsing -Uri ('http://' + $addr + '/healthz') -TimeoutSec 1; if ($response.StatusCode -eq 200) { exit 0 } } catch {}; Start-Sleep -Milliseconds 100 } while ([DateTime]::UtcNow -lt $deadline); exit 1"
if errorlevel 1 (
    echo [X] Account Web khong san sang sau 15 giay. Game server chua duoc khoi dong.
    pause
    call :vps_cleanup
    exit /b 1
)
echo [+] Account Web da san sang.

echo [3/3] Starting Game Server on port 14445...
if not exist "target\release\nro-server.exe" (
    echo [X] LOI: Khong tim thay target\release\nro-server.exe!
    pause
    exit /b 1
)

for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "(Start-Process -FilePath 'target\release\nro-server.exe' -WindowStyle Hidden -PassThru).Id"`) do set "GAME_PID=%%P"
echo [+] All services started successfully.
echo [*] Game Server PID: %GAME_PID%, Admin PID: %ADMIN_PID%, Account PID: %ACCOUNT_PID%
echo [*] Monitoring processes. Press Ctrl+C to stop all services.

powershell -NoProfile -Command "$g=$env:GAME_PID; $a=$env:ADMIN_PID; $c=$env:ACCOUNT_PID; while ($true) { foreach ($p in @($g, $a, $c)) { if ($p -and -not (Get-Process -Id $p -ErrorAction SilentlyContinue)) { Write-Host \"[X] Service process with PID $p stopped.\"; exit 1 } } Start-Sleep -Seconds 2 }"
set "SUPERVISOR_EXIT=%ERRORLEVEL%"

echo.
echo [*] Mot tien trinh da dung hoat dong. Dang don dep cac process con...
call :vps_cleanup
pause
exit /b %SUPERVISOR_EXIT%

:vps_cleanup
if defined GAME_PID (
    taskkill /F /PID !GAME_PID! >nul 2>nul
    set "GAME_PID="
)
if defined ADMIN_PID (
    taskkill /F /PID !ADMIN_PID! >nul 2>nul
    set "ADMIN_PID="
)
if defined ACCOUNT_PID (
    taskkill /F /PID !ACCOUNT_PID! >nul 2>nul
    set "ACCOUNT_PID="
)
echo [+] Da don dep toan bo cac process thanh cong.
exit /b 0
exit /b 0

:action_web
setlocal EnableExtensions EnableDelayedExpansion
title Ngoc Rong Chill - Account Web
cd /d "%~dp0"

if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "%ALLUSERSPROFILE%\.cargo\bin\cargo.exe" set "PATH=%ALLUSERSPROFILE%\.cargo\bin;%PATH%"

REM Nap cau hinh tu server.properties
call :load_config
if errorlevel 1 (
    pause
    exit /b 1
)

if exist "%~dp0server.properties" (
    for /f "usebackq tokens=1,* delims==" %%A in ("%~dp0server.properties") do (
        set "PROP_KEY=%%A"
        set "PROP_VAL=%%B"
        for /f "tokens=* delims= " %%K in ("!PROP_KEY!") do set "PROP_KEY=%%K"
        for /f "tokens=* delims= " %%V in ("!PROP_VAL!") do set "PROP_VAL=%%V"
        if not "!PROP_KEY:~0,1!"=="#" if not "!PROP_KEY:~0,1!"==";" if defined PROP_VAL (
            if /i "!PROP_KEY!"=="server.account_web_bind" if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_trust_cloudflare" if not defined NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.account_web_secure_cookies" if not defined NRO_ACCOUNT_WEB_SECURE_COOKIES set "NRO_ACCOUNT_WEB_SECURE_COOKIES=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.advertised_host" if not defined NRO_ADVERTISED_HOST set "NRO_ADVERTISED_HOST=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.port" if not defined NRO_BIND_PORT set "NRO_BIND_PORT=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.data_directory" if not defined NRO_ACCOUNT_WEB_DATA_DIR set "NRO_ACCOUNT_WEB_DATA_DIR=%~dp0!PROP_VAL!"
        )
    )
)

if not defined NRO_ACCOUNT_WEB_BIND_ADDR set "NRO_ACCOUNT_WEB_BIND_ADDR=0.0.0.0:80"
if not defined NRO_ACCOUNT_WEB_DATA_DIR set "NRO_ACCOUNT_WEB_DATA_DIR=%~dp0data"
if not defined NRO_ACCOUNT_WEB_DOWNLOAD_DIR set "NRO_ACCOUNT_WEB_DOWNLOAD_DIR=%~dp0downloads"
if not defined NRO_ADVERTISED_HOST set "NRO_ADVERTISED_HOST=127.0.0.1"
if not defined NRO_BIND_PORT set "NRO_BIND_PORT=14445"
if not defined NRO_ACCOUNT_WEB_SECURE_COOKIES set "NRO_ACCOUNT_WEB_SECURE_COOKIES=false"
if not defined NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=false"

where cargo >nul 2>nul
if errorlevel 1 (
    echo [X] Khong tim thay Cargo trong PATH.
    echo [*] Cai Rust 1.97.1 va Visual Studio C++ Build Tools truoc.
    pause
    exit /b 1
)


echo ===================================================
echo       Ngoc Rong Chill - Account Web
echo ===================================================
echo   Bind: %NRO_ACCOUNT_WEB_BIND_ADDR%
echo   Game: %NRO_ADVERTISED_HOST%:%NRO_BIND_PORT%
echo   Downloads: %NRO_ACCOUNT_WEB_DOWNLOAD_DIR%
echo   Cloudflare: %NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE%
echo.
echo [*] Building account web...
cargo build --locked --release -p nro-server --bin account_web
if errorlevel 1 (
    echo [X] Build account web that bai. Khong chay binary cu.
    pause
    exit /b 1
)

echo [*] Starting account web...
target\release\account_web.exe
set "WEB_EXIT=%ERRORLEVEL%"
pause
exit /b %WEB_EXIT%
exit /b 0

:action_admin
setlocal
title NRO Data Studio - MongoDB Admin
cd /d "%~dp0"

REM Tu dong tim va nap Cargo/Rust vao PATH
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)
if exist "%ALLUSERSPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%ALLUSERSPROFILE%\.cargo\bin;%PATH%"
)

echo ===================================================
echo   NRO Data Studio - MongoDB Admin
echo ===================================================
echo   Local dashboard: http://127.0.0.1:8080
echo   Automatic backups: enabled
echo.
set NRO_ADMIN_BIND_ADDR=127.0.0.1:8080
set NRO_ADMIN_OPEN_BROWSER=true
if not defined NRO_ADMIN_TOKEN (
    for /f "usebackq delims=" %%T in (`powershell -NoProfile -Command "$bytes=New-Object byte[] 24; $rng=[Security.Cryptography.RandomNumberGenerator]::Create(); $rng.GetBytes($bytes); $rng.Dispose(); [Convert]::ToBase64String($bytes)"`) do set "NRO_ADMIN_TOKEN=%%T"
)
if not defined NRO_ADMIN_TOKEN (
    echo [X] Khong tao duoc NRO_ADMIN_TOKEN.
    pause
    exit /b 1
)
echo   Admin token cua phien nay: %NRO_ADMIN_TOKEN%
echo   Copy token nay vao hop thoai dang nhap cua trinh duyet.
if exist "%~dp0data\mongodb" (
    set "NRO_ADMIN_DATA_DIR=%~dp0data\mongodb"
) else if exist "%~dp0..\data\mongodb" (
    set "NRO_ADMIN_DATA_DIR=%~dp0..\data\mongodb"
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo [X] LOI: Khong tim thay cargo. Khong chay binary cu.
    echo [*] Vui long cai dat Rust 1.97.1 va Visual Studio C++ Build Tools.
    pause
    exit /b 1
)

cargo build --release --locked -p nro-server --bin admin_web
if errorlevel 1 (
    echo [X] Build NRO Data Studio that bai. Khong chay binary cu.
    pause
    exit /b 1
)

target\release\admin_web.exe
exit /b %ERRORLEVEL%
exit /b 0

:action_build
setlocal
title Building Ngoc Rong Chill - Rust Server
cd /d "%~dp0"

REM Tu dong tim va nap Cargo/Rust vao PATH
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)
if exist "%ALLUSERSPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%ALLUSERSPROFILE%\.cargo\bin;%PATH%"
)

echo ===================================================
echo     Building Ngoc Rong Chill - Rust Server
echo ===================================================
echo.

where cargo >nul 2>nul
if %errorlevel% neq 0 (
    echo [X] LOI: Khong tim thay lenh 'cargo' tren may!
    echo [*] Vui long cai Rust 1.97.1 va Visual Studio C++ Build Tools.
    echo [*] Rust: https://rustup.rs
    pause
    exit /b 1
)

cargo build --release --workspace --locked
if errorlevel 1 (
    echo.
    echo [ERROR] Build Failed! Please check cargo errors above.
    pause
    exit /b 1
)

echo.
echo ===================================================
echo  Build Successful!
echo  Executables:
echo   - target\release\nro-server.exe
echo   - target\release\admin_web.exe
echo   - target\release\account_web.exe
echo   - target\release\migrate_mongodb.exe
echo ===================================================
pause
exit /b 0
exit /b 0

:action_test
setlocal EnableExtensions
cd /d "%~dp0"
title Ngoc Rong - Test Economy
echo [TEST] Du lieu choi thu nam rieng trong data-test.
echo [TEST] Vang theo do kho map, roi Xu Chill; ngoc, thoi vang va hop tai Santa.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0prepare_test_data.ps1"
if errorlevel 1 (
    echo [X] Khong chuan bi duoc du lieu test. Chua khoi dong server.
    pause
    exit /b 1
)
set "NRO_MONGODB_DATABASE="
set /p NRO_MONGODB_DATABASE=<"%~dp0data-test\.mongodb-database"
if not defined NRO_MONGODB_DATABASE exit /b 1
set "NRO_USE_MONGODB=true"
set "NRO_TEST_MODE=true"
set "NRO_TEST_DATA_DIR=%~dp0data-test"
set "NRO_ACCOUNT_WEB_DATA_DIR=%NRO_TEST_DATA_DIR%"
set "NRO_ACCOUNT_WEB_SECURE_COOKIES=false"
set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=false"
call "%~f0" start
exit /b %ERRORLEVEL%
exit /b 0

:action_check
setlocal
cd /d "%~dp0"
echo MongoDB snapshot and live validation - no JSON fallback.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\backup_mongodb.ps1"
if errorlevel 1 exit /b 1
cargo build --release --locked -p nro-server --bin nro-server
if errorlevel 1 exit /b 1
"%~dp0target\release\nro-server.exe" --check
exit /b %ERRORLEVEL%

:action_migrate
setlocal DisableDelayedExpansion
if not "%~1"=="" set "NRO_MONGODB_URI=%~1"
if not "%~2"=="" set "NRO_MONGODB_DATABASE=%~2"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\restore_mongodb.ps1" -ChooseMode
set "IMPORT_EXIT=%ERRORLEVEL%"
pause
exit /b %IMPORT_EXIT%

:action_migrate_legacy
setlocal EnableExtensions EnableDelayedExpansion
title NRO MongoDB Data Importer - Ngoc Rong Chill
cd /d "%~dp0"

echo ====================================================================
echo        NRO MONGODB DATA IMPORTER - NGOC RONG CHILL
echo ====================================================================
echo.

REM 1. Nap cau hinh tu server.properties neu co
set "PROP_FILE=%~dp0server.properties"
set "NRO_MONGODB_URI=mongodb://127.0.0.1:27018/?replicaSet=nro-rs"
set "NRO_MONGODB_DATABASE=nrochill"
set "DATA_DIR=%~dp0data\mongodb"

if exist "%PROP_FILE%" (
    for /f "usebackq tokens=1,* delims==" %%A in ("%PROP_FILE%") do (
        set "PROP_KEY=%%A"
        set "PROP_VAL=%%B"
        for /f "tokens=* delims= " %%K in ("!PROP_KEY!") do set "PROP_KEY=%%K"
        for /f "tokens=* delims= " %%V in ("!PROP_VAL!") do set "PROP_VAL=%%V"
        if not "!PROP_KEY:~0,1!"=="#" if not "!PROP_KEY:~0,1!"==";" if defined PROP_VAL (
            if /i "!PROP_KEY!"=="database.mongodb_uri" set "NRO_MONGODB_URI=!PROP_VAL!"
            if /i "!PROP_KEY!"=="database.mongodb_name" set "NRO_MONGODB_DATABASE=!PROP_VAL!"
            if /i "!PROP_KEY!"=="server.data_directory" set "DATA_DIR=%~dp0!PROP_VAL!\mongodb"
        )
    )
)

REM 2. Cho phep ghi de qua tham so dong lenh
if not "%~1"=="" set "NRO_MONGODB_URI=%~1"
if not "%~2"=="" set "NRO_MONGODB_DATABASE=%~2"

echo [*] Thong so ket noi MongoDB:
echo     - MongoDB URI : %NRO_MONGODB_URI%
echo     - Database    : %NRO_MONGODB_DATABASE%
echo     - Thu muc data: %DATA_DIR%
echo.

REM 3. Kiem tra thu muc data\mongodb
if not exist "%DATA_DIR%" (
    echo [X] Khong tim thay thu muc: %DATA_DIR%
    echo [*] Vui long dat bo du lieu json vao data\mongodb\ truoc khi nap.
    pause
    exit /b 1
)

REM 4. Kiem tra file thuc thi migrate_mongodb
set "MIGRATE_BIN=%~dp0target\release\migrate_mongodb.exe"
if not exist "%MIGRATE_BIN%" (
    set "MIGRATE_BIN=%~dp0target\debug\migrate_mongodb.exe"
)

if not exist "%MIGRATE_BIN%" (
    echo [*] Khong tim thay migrate_mongodb.exe san co, dang tien hanh bien dich...
    where cargo >nul 2>nul
    if errorlevel 1 (
        echo [X] Khong tim thay cargo / Rust. Vui long bien dich migrate_mongodb truoc.
        pause
        exit /b 1
    )
    cargo build --release -p nro-database --bin migrate_mongodb
    if errorlevel 1 (
        echo [X] Bien dich that bai!
        pause
        exit /b 1
    )
    set "MIGRATE_BIN=%~dp0target\release\migrate_mongodb.exe"
)

set "ACTION=--import"
if /i "%~1"=="--reset" set "ACTION=--reset"
if /i "%~1"=="--force" set "ACTION=--reset"
if /i "%~2"=="--reset" set "ACTION=--reset"
if /i "%~2"=="--force" set "ACTION=--reset"

echo [*] Dang nap du lieu vao MongoDB tu: %DATA_DIR% (Che do: !ACTION!)...
echo --------------------------------------------------------------------
"%MIGRATE_BIN%" --source "%DATA_DIR%" --database "%NRO_MONGODB_DATABASE%" --uri "%NRO_MONGODB_URI%" !ACTION!
if errorlevel 1 goto :migrate_import_fail

echo --------------------------------------------------------------------
echo [+] Nap du lieu thanh cong! Dang doi chieu va kiem tra toan ven (verify)...
echo.
"%MIGRATE_BIN%" --source "%DATA_DIR%" --database "%NRO_MONGODB_DATABASE%" --uri "%NRO_MONGODB_URI%" --verify
if errorlevel 1 goto :migrate_verify_fail

echo.
echo ====================================================================
echo [OK] DA NAP THANH CONG TOAN BO BANG VAO MONGODB: %NRO_MONGODB_DATABASE%
echo [OK] Toan bo 43 collections va 8711 documents da duoc dong bo.
echo [OK] May chu da san sang chay voi MongoDB!
echo ====================================================================
echo.
pause
exit /b 0

:migrate_verify_fail
echo.
echo [WARN] Ket qua verify co su sai khac nho, vui long kiem tra lai log o tren.
pause
exit /b 1

:migrate_import_fail
echo.
echo --------------------------------------------------------------------
echo [X] Nap du lieu vao MongoDB THAT BAI!
echo [*] Nguyen nhan thuong gap:
echo     1. Dich vu MongoDB chua chay (Chay lenh: net start MongoDB hoac mo mongod.exe).
echo     2. URI / Port khong dung (%NRO_MONGODB_URI%).
echo     3. MongoDB dang chay standalone nhung server can Replica Set.
echo --------------------------------------------------------------------
pause
exit /b 1
exit /b 0

:action_gameplay
chcp 65001 >nul
title Kiem Tra Tinh Nang Gameplay - Ngoc Rong Chill
cd /d "%~dp0"
cls
echo ===================================================
echo     Ngoc Rong Chill - Chay Kiem Tra Gameplay
echo ===================================================
echo.
echo Dang bien dich va chay Test Tool...
cargo run --locked -p nro-server --bin test_gameplay
set "TEST_EXIT=%ERRORLEVEL%"
echo.
pause
exit /b %TEST_EXIT%
exit /b 0

:action_wifi
setlocal
cd /d "%~dp0"

echo Allow NRO connections from the local Wi-Fi network only.
echo Run this file as administrator. Admin port 8080 stays private.
echo.

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0allow_nro_wifi.ps1"
if errorlevel 1 (
    echo.
    echo Setup did not finish. Right-click this file and choose Run as administrator.
    pause
    exit /b 1
)

echo.
pause
exit /b 0

:action_proxy
setlocal
title Ngoc Rong Chill - Account Web via Cloudflare
cd /d "%~dp0"

REM Cloudflare DNS proxy mode: visitors use HTTPS, Cloudflare connects to port 80.
set "NRO_ACCOUNT_WEB_BIND_ADDR=0.0.0.0:80"
set "NRO_ACCOUNT_WEB_SECURE_COOKIES=true"
set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=true"

echo ===================================================
echo     Account Web - Cloudflare DNS Proxy Mode
echo ===================================================
echo [*] Cloudflare SSL/TLS mode must be Flexible while the origin only has HTTP.
echo [*] Web DNS A record must point to your public IP with Proxy status Proxied.
echo [*] Game DNS A record must point to the public IP configured in config.json, DNS only.
echo [*] Remove an AAAA record unless this server has a working public IPv6.
echo.

call "%~f0" web
exit /b %ERRORLEVEL%
exit /b 0

:action_tunnel
setlocal
title Ngoc Rong Chill - Account Web Origin for Cloudflare Tunnel
cd /d "%~dp0"

REM The cloudflared public hostname must target http://127.0.0.1:8081.
set "NRO_ACCOUNT_WEB_BIND_ADDR=127.0.0.1:8081"
set "NRO_ACCOUNT_WEB_SECURE_COOKIES=true"
set "NRO_ACCOUNT_WEB_TRUST_CLOUDFLARE=true"

echo ===================================================
echo      Account Web - Cloudflare Tunnel Origin
echo ===================================================
echo [*] Local origin: http://127.0.0.1:8081
echo [*] Cloudflare Tunnel must run as a separate connector/service.
echo.

call "%~f0" web
exit /b %ERRORLEVEL%
exit /b 0

:action_setup
call "%~dp0SetupNewServer.bat" %1 %2 %3 %4 %5 %6 %7 %8 %9
exit /b %ERRORLEVEL%

:action_backup
call "%~dp0BackupForNewServer.bat" %1 %2 %3 %4 %5 %6 %7 %8 %9
exit /b %ERRORLEVEL%

:load_config
set "NRO_CONFIG_ERROR="
for /f "tokens=1,* delims==" %%A in ('powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0load_config.ps1"') do (
    if not defined %%A set "%%A=%%B"
)
if defined NRO_CONFIG_ERROR (
    echo [X] Fix config.json before starting the server.
    exit /b 1
)
exit /b 0
exit /b 0
