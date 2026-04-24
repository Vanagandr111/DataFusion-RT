@echo off
setlocal
cd /d "%~dp0\.."

set "PY_EXE=.venv\Scripts\python.exe"

if not exist "%PY_EXE%" (
    echo Virtual environment was not found.
    echo Run scripts\install.bat first.
    pause
    exit /b 1
)

echo Starting DataFusion RT...
"%PY_EXE%" app\main.py --config config\config.yaml
set EXIT_CODE=%ERRORLEVEL%

echo.
if not "%EXIT_CODE%"=="0" (
    echo Application exited with code %EXIT_CODE%.
) else (
    echo Application finished.
)
pause
exit /b %EXIT_CODE%
