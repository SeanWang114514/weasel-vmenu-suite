@echo off
chcp 65001 >nul
rem Start the clipboard sync process (runs outside the IME, stays in background).
rem Kill older instances first so only ONE process writes the cache file;
rem two instances would overwrite each other with divergent in-memory history.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0clipboard-sync-stop.ps1"
start "Rime Clipboard Sync" /min powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0clipboard-sync.ps1" -RimeDir "D:\rime-sandbox"
