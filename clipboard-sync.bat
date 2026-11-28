@echo off
rem Start the clipboard-history sync helper (clipboard-sync.ps1) in the background.
rem ASCII-only on purpose: cmd.exe decodes .bat with the active code page.
rem The helper is an ordinary PowerShell script; it never touches the IME.

if not exist "%~dp0clipboard-sync.ps1" (
  echo clipboard-sync.ps1 not found next to this .bat.
  exit /b 1
)

rem Already running? Keep that instance; otherwise start one.
rem The guard lives in clipboard-sync-stop.ps1 mode -Check so that no $_ / %%~ /
rem piping needs to survive cmd.exe quoting (it did not, and silently failed).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0clipboard-sync-stop.ps1" -Check
if not errorlevel 1 (
  echo Clipboard sync is already running.
  goto :eof
)

start "Rime Clipboard Sync" /min powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0clipboard-sync.ps1"
echo Clipboard sync started.
