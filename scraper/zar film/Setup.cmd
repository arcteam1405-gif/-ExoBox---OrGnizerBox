@echo off
setlocal
cd /d "%~dp0"
where py >nul 2>nul
if errorlevel 1 (
    set "PYTHON=python"
) else (
    set "PYTHON=py -3"
)
%PYTHON% -c "import sys; sys.exit(0 if sys.version_info >= (3,10) else 1)"
if errorlevel 1 goto :missing
if not exist ".venv\Scripts\python.exe" (
    %PYTHON% -m venv .venv
    if errorlevel 1 goto :error
)
".venv\Scripts\python.exe" -m pip install -r requirements.txt
if errorlevel 1 goto :error
".venv\Scripts\python.exe" -m unittest discover -s tests
if errorlevel 1 goto :error
echo Public and offline modes are ready.
where ffprobe >nul 2>nul
if errorlevel 1 echo Install FFmpeg and ffprobe on PATH for MP4 verification.
choice /C YN /M "Install Playwright Chromium for optional manual login"
if errorlevel 2 goto :ready
".venv\Scripts\python.exe" -m playwright install chromium
if errorlevel 1 goto :error
:ready
echo Done. Open Start.cmd to run.
pause
exit /b 0
:missing
echo Please install Python 3.10 or newer with the Python launcher or add Python to PATH.
:error
echo Setup incomplete. See the error above.
pause
exit /b 1
