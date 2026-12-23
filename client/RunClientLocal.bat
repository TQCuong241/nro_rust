@echo off
setlocal EnableExtensions
title Ngoc Rong Chill - Client Test Local (127.0.0.1:14445)
cd /d "%~dp0"

set "CLIENT_DIR=%~dp0target\release"
set "CLIENT_EXE=%CLIENT_DIR%\cuongbro-client.exe"
if not exist "%CLIENT_EXE%" (
    cargo build --locked --release --bin cuongbro-client
    if errorlevel 1 exit /b 1
)

echo ===============================================================
echo   NGOC RONG CHILL - MO CLIENT TEST LOCAL (127.0.0.1:14445)
echo ===============================================================
echo [*] File chay : %CLIENT_EXE%
echo [*] Cache     : rms_cache_local (tach biet voi ban Online)
echo [*] May chu   : 127.0.0.1:14445
echo.

cd /d "%CLIENT_DIR%"
start "" "%CLIENT_EXE%" --local --server-host 127.0.0.1 --server-port 14445 --cache-dir rms_cache_local %*
exit /b 0
