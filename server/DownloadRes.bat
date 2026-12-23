@echo off
setlocal EnableExtensions
cd /d "%~dp0" || exit /b 1
set "ACTION="
if /i "%~1"=="pack" set "ACTION=-Pack"
if /i "%~1"=="verify" set "ACTION=-Verify"
if not "%~1"=="" if /i not "%~1"=="ensure" if not defined ACTION (
    echo Usage: DownloadRes.bat [verify^|pack]
    exit /b 2
)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\res.ps1" %ACTION%
if errorlevel 1 (
    echo [X] Check res-source.json and server\README.md.
    if /i not "%~1"=="ensure" pause
    exit /b 1
)
exit /b 0
