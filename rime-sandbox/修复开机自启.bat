@echo off
chcp 65001 >nul
rem 重启后悬浮球 / v→1 设置不见了就跑这个：重新注册开机自启并立刻启动
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0自启-注册.ps1"
if errorlevel 1 (
  echo [ERROR] autostart registration failed.
  pause
  exit /b 1
)
echo.
echo Autostart repaired.
pause >nul
exit /b 0
