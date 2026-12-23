@echo off
setlocal EnableExtensions EnableDelayedExpansion
title Ngoc Rong Chill - Backup Database for New Server
cd /d "%~dp0"

set "NO_PAUSE=0"
if /i "%~1"=="--no-pause" set "NO_PAUSE=1"

echo ====================================================================
echo   NGOC RONG CHILL - SAO LUU DU LIEU DE CHUYEN SANG SERVER MOI
echo ====================================================================
echo.

echo [1/3] Dang kiem tra va khoi dong MongoDB Replica Set...
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start_mongodb.ps1"
if errorlevel 1 (
    echo [X] Khong khoi dong duoc MongoDB. Hay kiem tra logs\mongodb.log.
    if "!NO_PAUSE!"=="0" pause
    exit /b 1
)

echo.
echo [2/3] Dang xuat snapshot Database (EJSON tuong thich moi phien ban MongoDB)...
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\backup_mongodb.ps1"
if errorlevel 1 (
    echo [X] Sao luu MongoDB that bai.
    if "!NO_PAUSE!"=="0" pause
    exit /b 1
)

echo.
echo [3/3] Kiem tra cac file binary Release trong target\release\ ...
set "MISSING_BIN=0"
for %%B in (nro-server.exe admin_web.exe account_web.exe migrate_mongodb.exe) do (
    if exist "%~dp0target\release\%%B" (
        echo   [OK]    target\release\%%B
    ) else (
        echo   [THIEU] target\release\%%B
        set "MISSING_BIN=1"
    )
)

echo.
echo ====================================================================
echo   SAO LUU HOAN TAT - HUONG DAN CHUYEN SANG SERVER / VPS MOI
echo ====================================================================
echo.
echo   Copy cac thu muc/file sau sang VPS moi (khong can copy target\debug
echo   hay target\release\deps, cung khong can copy data\mongo-runtime):
echo     1. SetupNewServer.bat, BackupForNewServer.bat, NroChill.bat
echo     2. config.json, server.properties, load_config.ps1, allow_nro_wifi.ps1
echo     3. Thu muc scripts\
echo     4. Thu muc backups\  (chua file mongodb-*.ejson vua tao)
echo     5. Thu muc data\     (co the bo qua data\mongo-runtime cho nhe)
echo     6. Thu muc downloads\ (neu co file tai client tren web)
echo     7. 4 file .exe trong target\release\:
echo        - target\release\nro-server.exe
echo        - target\release\admin_web.exe
echo        - target\release\account_web.exe
echo        - target\release\migrate_mongodb.exe
echo.
if "!MISSING_BIN!"=="1" (
    echo   [CANH BAO] Co file .exe chua build. Hay chay "NroChill.bat build"
    echo              truoc khi copy de VPS moi khong can cai Rust/Build Tools.
    echo.
)
echo   Tren VPS moi: chi can DOUBLE-CLICK file "SetupNewServer.bat"
echo   Tu dong cai VC++, MongoDB, mongosh, dung DB, mo Firewall va chay Server.
echo ====================================================================
echo.

if "!NO_PAUSE!"=="0" pause
exit /b 0
