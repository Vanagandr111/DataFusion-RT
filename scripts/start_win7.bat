@echo off
setlocal
cd /d "%~dp0\.."

if not exist ".venv-win7-32\Scripts\python.exe" (
    echo Win7 x86 virtual environment was not found.
    echo Run scripts\install_win7.bat first.
    pause
    exit /b 1
)

call ".venv-win7-32\Scripts\activate.bat"
if errorlevel 1 (
    echo Failed to activate .venv-win7-32
    pause
    exit /b 1
)

echo Starting DataFusion RT on Win7 source environment...
python app\main.py --config config\config.yaml
set EXIT_CODE=%ERRORLEVEL%

echo.
if not "%EXIT_CODE%"=="0" (
    echo Application exited with code %EXIT_CODE%.
) else (
    echo Application finished.
)
pause
exit /b %EXIT_CODE%
