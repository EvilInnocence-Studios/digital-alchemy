@echo off
title Digital Alchemy - One-Time Setup
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup.ps1"
if %ERRORLEVEL% NEQ 0 (
    echo.
    echo Setup encountered an error. Please review the message above.
    pause
    exit /b %ERRORLEVEL%
)
echo.
echo Setup complete! You can now double-click Launch-Digital-Alchemy.bat anytime.
pause
