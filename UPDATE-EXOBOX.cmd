@echo off
setlocal EnableExtensions
rem EXOBOX one-command updater for Windows.
rem Fetches the latest updater script from the official repository over HTTPS,
rem then runs it. The installer itself is SHA-256 verified before execution.
set "REPO=arcteam1405-gif/-ExoBox---OrGnizerBox"
rem The updater script on this branch knows the agent web build tags (web-build-*).
set "BRANCH=agent/web/organizer-media-fixes"
set "UPDATER_URL=https://raw.githubusercontent.com/%REPO%/%BRANCH%/scripts/update-exobox.ps1"
set "DOWNLOADED_PS1=%TEMP%\exobox-update-exobox.ps1"
set "LOCAL_PS1=%~dp0scripts\update-exobox.ps1"
set "PS1_PATH="

echo Fetching EXOBOX updater from official repository...
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -UseBasicParsing -Uri '%UPDATER_URL%' -OutFile '%DOWNLOADED_PS1%' -ErrorAction Stop; exit 0 } catch { Write-Host $_.Exception.Message; exit 1 }"
if not errorlevel 1 if exist "%DOWNLOADED_PS1%" set "PS1_PATH=%DOWNLOADED_PS1%"
if not defined PS1_PATH (
  if exist "%LOCAL_PS1%" (
    echo Download failed; using local scripts\update-exobox.ps1.
    set "PS1_PATH=%LOCAL_PS1%"
  )
)
if not defined PS1_PATH (
  echo Update failed: could not download the updater script and no local copy was found.
  set "RC=1"
  goto done
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%PS1_PATH%" %*
set "RC=%ERRORLEVEL%"
if /I "%PS1_PATH%"=="%DOWNLOADED_PS1%" del /q "%DOWNLOADED_PS1%" >nul 2>&1

:done
if not "%RC%"=="0" echo Update failed. No application data was deleted.
if not "%RC%"=="0" echo See the messages above for the exact reason.
rem Keep the window open when double-clicked. Set EXOBOX_NO_PAUSE=1 for automation.
if not defined EXOBOX_NO_PAUSE pause
exit /b %RC%
