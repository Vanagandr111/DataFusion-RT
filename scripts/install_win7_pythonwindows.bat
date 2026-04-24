@echo off
setlocal
cd /d "%~dp0\.."

echo Installing PythonWindows-based Win7 x86 toolchain...
call scripts\setup_win7_pythonwindows_x86_toolchain.bat

endlocal
