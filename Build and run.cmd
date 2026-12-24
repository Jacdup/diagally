@echo off
setlocal
cd /d "%~dp0" || exit /b 1

where npm.cmd >nul 2>&1 || goto missing
where cargo.exe >nul 2>&1 || goto missing

echo Building diagally. The first build can take several minutes.
echo Next time, open target\release\diagally.exe directly.
call npm.cmd start
if not errorlevel 1 exit /b 0
echo.
echo Could not start diagally. Check the error above and see docs\build.md.
pause
exit /b 1

:missing
echo Install Node.js LTS, Rust and the Windows build tools first.
echo See docs\build.md for links. Then reopen this file.
pause
exit /b 1
