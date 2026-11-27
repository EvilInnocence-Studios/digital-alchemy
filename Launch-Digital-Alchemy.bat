@echo off
title Digital Alchemy
set "ROOT=%~dp0"
if not exist "%ROOT%dist\da.exe" (
    echo First-time setup needed. Running setup...
    powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\setup.ps1"
    if %ERRORLEVEL% NEQ 0 (
        pause
        exit /b %ERRORLEVEL%
    )
)
echo Starting Digital Alchemy and opening your web browser...
"%ROOT%dist\da.exe" --plugin-dir "%ROOT%dist\plugins" --cache-dir "%ROOT%dist\cache" daemon --port 8765 --staging-dir "%ROOT%dist\staging" --open
pause
