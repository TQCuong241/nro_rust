@echo off
setlocal EnableExtensions EnableDelayedExpansion
title Ngoc Rong Chill - 1-Click Setup New Server
cd /d "%~dp0"

set "NO_ELEVATE=0"
set "IS_ELEVATED=0"
set "IS_AUTO=0"
set "IS_SKIP_FW=0"
set "PS_ARGS="
set "RAW_ARGS="

:parse_args
if "%~1"=="" goto done_args
set "ARG=%~1"
set "RAW_ARGS=!RAW_ARGS! %1"

if /i "!ARG!"=="--help" goto show_help
if /i "!ARG!"=="-h" goto show_help
if /i "!ARG!"=="/?" goto show_help

if /i "!ARG!"=="--elevated" (
    set "IS_ELEVATED=1"
    shift
    goto parse_args
)
if /i "!ARG!"=="--no-elevate" (
    set "NO_ELEVATE=1"
    shift
    goto parse_args
)
if /i "!ARG!"=="--auto" (
    set "IS_AUTO=1"
    set "PS_ARGS=!PS_ARGS! -Auto"
    shift
    goto parse_args
)
if /i "!ARG!"=="-Auto" (
    set "IS_AUTO=1"
    set "PS_ARGS=!PS_ARGS! -Auto"
    shift
    goto parse_args
)
if /i "!ARG!"=="--ip" (
    set "PS_ARGS=!PS_ARGS! -PublicIp %2"
    set "RAW_ARGS=!RAW_ARGS! %2"
    shift
    shift
    goto parse_args
)
if /i "!ARG!"=="--port" (
    set "PS_ARGS=!PS_ARGS! -GamePort %2"
    set "RAW_ARGS=!RAW_ARGS! %2"
    shift
    shift
    goto parse_args
)
if /i "!ARG!"=="--web-port" (
    set "PS_ARGS=!PS_ARGS! -WebPort %2"
    set "RAW_ARGS=!RAW_ARGS! %2"
    shift
    shift
    goto parse_args
)
if /i "!ARG!"=="--backup" (
    set "PS_ARGS=!PS_ARGS! -BackupFile %2"
    set "RAW_ARGS=!RAW_ARGS! %2"
    shift
    shift
    goto parse_args
)
if /i "!ARG!"=="--mongod" (
    set "PS_ARGS=!PS_ARGS! -MongodPath %2"
    set "RAW_ARGS=!RAW_ARGS! %2"
    shift
    shift
    goto parse_args
)
if /i "!ARG!"=="--mongosh" (
    set "PS_ARGS=!PS_ARGS! -MongoshPath %2"
    set "RAW_ARGS=!RAW_ARGS! %2"
    shift
    shift
    goto parse_args
)
if /i "!ARG!"=="--force-restore" (
    set "PS_ARGS=!PS_ARGS! -ForceRestore"
    shift
    goto parse_args
)
if /i "!ARG!"=="--with-build-tools" (
    set "PS_ARGS=!PS_ARGS! -WithBuildTools"
    shift
    goto parse_args
)
if /i "!ARG!"=="--open-admin-port" (
    set "PS_ARGS=!PS_ARGS! -OpenAdminPort"
    shift
    goto parse_args
)
if /i "!ARG!"=="--skip-firewall" (
    set "IS_SKIP_FW=1"
    set "PS_ARGS=!PS_ARGS! -SkipFirewall"
    shift
    goto parse_args
)
if /i "!ARG!"=="-SkipFirewall" (
    set "IS_SKIP_FW=1"
    set "PS_ARGS=!PS_ARGS! -SkipFirewall"
    shift
    goto parse_args
)
if /i "!ARG!"=="--register-autostart" (
    set "PS_ARGS=!PS_ARGS! -RegisterAutostart"
    shift
    goto parse_args
)
if /i "!ARG!"=="--autostart" (
    set "PS_ARGS=!PS_ARGS! -RegisterAutostart"
    shift
    goto parse_args
)
if /i "!ARG!"=="--start" (
    set "PS_ARGS=!PS_ARGS! -StartServer"
    shift
    goto parse_args
)
if /i "!ARG!"=="--no-pause" (
    set "PS_ARGS=!PS_ARGS! -NoPause"
    shift
    goto parse_args
)

if /i "!ARG!"=="--update-game-data" (
    set "PS_ARGS=!PS_ARGS! -UpdateGameData"
    shift
    goto parse_args
)

REM Forward any native PowerShell parameters untouched
set "PS_ARGS=!PS_ARGS! %1"
shift
goto parse_args

:done_args
if "!IS_AUTO!"=="1" if "!IS_SKIP_FW!"=="1" set "NO_ELEVATE=1"

REM Auto-elevate for VC++ Redistributable & Firewall rules when double-clicked
if "!NO_ELEVATE!"=="0" if "!IS_ELEVATED!"=="0" (
    net session >nul 2>&1
    if errorlevel 1 (
        echo [*] Dang yeu cau quyen Administrator de cai VC++ va mo Firewall...
        set "NRO_ELEVATE_BAT=%~f0"
        set "NRO_ELEVATE_ARGS=--elevated!RAW_ARGS!"
        powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$q=[char]34; $arg='/c ' + $q + $q + $env:NRO_ELEVATE_BAT + $q + ' ' + $env:NRO_ELEVATE_ARGS + $q; Start-Process -FilePath 'cmd.exe' -ArgumentList $arg -Verb RunAs" >nul 2>&1
        if not errorlevel 1 exit /b 0
        echo [WARN] Khong nang quyen Administrator duoc. Tiep tuc voi quyen thuong...
    )
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup_new_server.ps1"!PS_ARGS!
exit /b %ERRORLEVEL%

:show_help
echo ====================================================================
echo   Ngoc Rong Chill - 1-Click New Server Setup (SetupNewServer.bat)
echo ====================================================================
echo.
echo Cach dung:
echo   1. Double-click SetupNewServer.bat (che do tuong tac de dung)
echo   2. Hoac chay dong lenh voi cac tuy chon:
echo.
echo   --auto               Chay tu dong khong hoi (giu config hien co)
echo   --ip ^<IP/Domain^>     Dat IP/Domain cho Client (cap nhat config.json)
echo   --port ^<Port^>        Cong Game Server (mac dinh 14445)
echo   --web-port ^<Port^>    Cong Account Web (mac dinh 80)
echo   --backup ^<File^>      Chi dinh file backups\mongodb-*.ejson de nap
echo   --mongod ^<Path^>      Chi dinh thu muc hoac file mongod.exe da cai san
echo   --mongosh ^<Path^>     Chi dinh thu muc hoac file mongosh.exe da cai san
echo   --force-restore      Ghi de toan bo Database tu file backup EJSON
echo   --update-game-data   Chi cap nhat item, map, skill... Dung kem --backup
echo   --with-build-tools   Tu cai Rust + VS C++ Build Tools va build lai
echo   --open-admin-port    Mo them cong Admin Web 8080 tren Firewall
echo   --skip-firewall      Bo qua buoc mo Firewall
echo   --autostart          Dang ky tu chay server khi VPS khoi dong lai
echo   --start              Tu khoi dong server sau khi setup xong
echo   --no-elevate         Khong hien hop thoai UAC xin quyen Admin
echo   --no-pause           Khong dung man hinh khi ket thuc
echo.
echo Vi du (chay 1 lenh cho VPS moi):
echo   SetupNewServer.bat --auto --ip 103.x.x.x --autostart --start
echo.
exit /b 0
