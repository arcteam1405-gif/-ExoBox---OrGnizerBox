@echo off
setlocal
cd /d "%~dp0"
set "PY=.venv\Scripts\python.exe"
if not exist "%PY%" (
    echo Run Setup.cmd first.
    pause
    exit /b 1
)
if not "%~1"=="" (
    "%PY%" main.py --out imported offline "%~1"
    goto :end
)
echo Zarfilm catalog - choose one action
echo 1. Public sample - up to five new movie pages
echo 2. Manual sign-in - up to five new movie pages
echo 3. All pending movies - public access
echo 4. All pending movies - manual sign-in
echo 5. All pending movies and series - public access
echo 6. All pending movies and series - manual sign-in
echo 7. Check local files and refresh reports
echo 8. Retry missing media - manual sign-in
echo 9. Exit
choice /C 123456789 /N /M "Select [1-9] "
set "SEL=%errorlevel%"
if "%SEL%"=="9" exit /b 0
if "%SEL%"=="1" "%PY%" main.py crawl --kind movie --limit 5
if "%SEL%"=="2" "%PY%" main.py crawl --kind movie --limit 5 --login
if "%SEL%"=="3" "%PY%" main.py crawl --kind movie --all
if "%SEL%"=="4" "%PY%" main.py crawl --kind movie --all --login
if "%SEL%"=="5" "%PY%" main.py crawl --all
if "%SEL%"=="6" "%PY%" main.py crawl --all --login
if "%SEL%"=="7" "%PY%" main.py audit
if "%SEL%"=="8" "%PY%" main.py media --all --retry --login
:end
set "RESULT=%errorlevel%"
echo Exit code %RESULT%. See report.json for coverage and errors.
pause
exit /b %RESULT%
