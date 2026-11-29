@echo off
chcp 65001 >nul
rem Share the settings window's restart path; no WMI/CIM query is needed.
if exist "%~dp0VMenuSettings.exe" (
  "%~dp0VMenuSettings.exe" --restart-overlay --rime "%~dp0."
  if errorlevel 1 (
    echo [ERROR] Voice overlay did not start. See voice-overlay-launch.log.
    exit /b 1
  )
  echo Voice overlay ready. HOLD your voice hotkey to talk, RELEASE to send.
  exit /b 0
)
rem Minimal source-only fallback; the overlay enforces its own single instance.
if exist "%~dp0VoiceOverlay.exe" (
  start "" /d "%~dp0" "%~dp0VoiceOverlay.exe"
  exit /b 0
)
for /f "delims=" %%p in ('where pythonw 2^>nul') do (
  start "" /d "%~dp0" "%%p" "%~dp0voice-overlay.py"
  exit /b 0
)
echo [ERROR] VoiceOverlay.exe / pythonw not found - voice overlay not started.
exit /b 1
