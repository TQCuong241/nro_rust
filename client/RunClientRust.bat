@echo off
cd /d "%~dp0"
if exist "target\release\cuongbro-client.exe" (
    start "" "target\release\cuongbro-client.exe" %*
) else (
    cargo run --release -- %*
)
