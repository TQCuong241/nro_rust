@echo off
setlocal EnableExtensions
cd /d "%~dp0" || exit /b 1
set "MODE=%~1"
if not defined MODE set "MODE=start"
if /i not "%MODE%"=="start" if /i not "%MODE%"=="check" if /i not "%MODE%"=="update" (
    echo Usage: TestLocal.bat [start^|check^|update]
    exit /b 2
)

rem Always use the local demo database, even if another URI is set in the shell.
set "NRO_MONGODB_URI=mongodb://127.0.0.1:27018/?replicaSet=nro-rs"
set "NRO_MONGODB_DATABASE=nrochill_demo"
set "NRO_USE_MONGODB=true"
set "NRO_TEST_MODE=true"
set "NRO_CONFIG_PATH=%~dp0config.json"
set "NRO_DATA_DIR=%~dp0data"
set "NRO_TEST_DATA_DIR=%NRO_DATA_DIR%"
set "NRO_BIND_HOST=127.0.0.1"
set "NRO_ADVERTISED_HOST=127.0.0.1"
set "NRO_BIND_PORT=14445"
set "NRO_ACCOUNT_WEB_BIND_ADDR=127.0.0.1:8081"
set "NRO_ADMIN_BIND_ADDR=127.0.0.1:8080"
set "SEED=%~dp0test-data\game.ejson"
call "%~dp0DownloadRes.bat" ensure
if errorlevel 1 goto failed
set "NRO_RES_CHECKED=1"
for %%F in ("test-data\game.ejson" "data\update_data\part" "data\map\tile_map_data\0" "data\res\x4" "data\icon\x4") do (
    if not exist "%%~F" (
        echo [X] Missing %%~F. Download the complete repository first.
        goto failed
    )
)
echo [Demo] Local MongoDB - nrochill_demo
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start_mongodb.ps1"
if errorlevel 1 goto failed
rem The default import only initializes an empty database. Never use -Force here.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\restore_mongodb.ps1" -BackupFile "%SEED%"
if errorlevel 1 goto failed
if /i "%MODE%"=="update" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\restore_mongodb.ps1" -BackupFile "%SEED%" -GameDataOnly
    if errorlevel 1 goto failed
)
if /i "%MODE%"=="start" goto start
cargo run --locked -p nro-server --bin nro-server -- --check
if errorlevel 1 goto failed
exit /b 0

:start
rem The launcher reports its own runtime failures and handles shutdown.
call "%~dp0NroChill.bat" start
exit /b %errorlevel%

:failed
echo [X] Local test setup failed. See server\README.md.
if "%~1"=="" pause
exit /b 1
