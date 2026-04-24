@echo off
setlocal
cd /d "%~dp0\.."

set "TOOLS_DIR=%CD%\tools"
set "DL_DIR=%TOOLS_DIR%\downloads"
set "PY_DIR=%TOOLS_DIR%\python3923-pw-win32"
set "PY_EXE=%PY_DIR%\python.exe"
set "VENV_DIR=%CD%\.venv-win7-pw-32"
set "INSTALLER=%DL_DIR%\pythonwindows-3.9.23-win32-full.exe"
set "PY_URL=https://github.com/adang1345/PythonWindows/raw/master/3.9.23/python-3.9.23-full.exe"

if exist "%PY_EXE%" goto :venv

if not exist "%DL_DIR%" mkdir "%DL_DIR%"

echo Downloading PythonWindows 3.9.23 x86...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ProgressPreference='SilentlyContinue';" ^
  "Invoke-WebRequest -Headers @{ 'User-Agent' = 'Codex' } -Uri '%PY_URL%' -OutFile '%INSTALLER%'"
if errorlevel 1 goto :error

echo Installing PythonWindows 3.9.23 x86...
start /wait "" "%INSTALLER%" /quiet InstallAllUsers=0 PrependPath=0 Include_test=0 Include_launcher=0 Include_doc=0 Include_tcltk=1 Include_pip=1 TargetDir="%PY_DIR%"
if errorlevel 1 goto :error

:venv
echo Preparing PythonWindows Win7 x86 virtual environment...
if exist "%VENV_DIR%" rmdir /s /q "%VENV_DIR%"
"%PY_EXE%" -m venv "%VENV_DIR%"
if errorlevel 1 goto :error

call "%VENV_DIR%\Scripts\activate.bat"
if errorlevel 1 goto :error

python -m pip install --upgrade pip "setuptools<81" wheel
if errorlevel 1 goto :error

python -m pip install -r requirements-win7.txt
if errorlevel 1 goto :error

echo PythonWindows Win7 x86 toolchain is ready.
goto :end

:error
echo PythonWindows Win7 x86 toolchain setup failed.
pause
exit /b 1

:end
endlocal
