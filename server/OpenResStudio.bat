@echo off
cd /d "%~dp0"
echo [*] Khoi dong NRO RES ^& Part Studio tai http://127.0.0.1:8090 ...

set "PY_CMD="
py -3.10 -c "import PIL" >nul 2>&1 && set "PY_CMD=py -3.10"
if not defined PY_CMD (
    python -c "import PIL" >nul 2>&1 && set "PY_CMD=python"
)
if not defined PY_CMD (
    py -c "import PIL" >nul 2>&1 && set "PY_CMD=py"
)
if not defined PY_CMD (
    echo [LOI] Khong tim thay Python co cai Pillow ^(PIL^). Chay: py -3.10 -m pip install pillow
    pause
    exit /b 1
)

start "" http://127.0.0.1:8090
%PY_CMD% "tools\res_studio\server.py"
pause
