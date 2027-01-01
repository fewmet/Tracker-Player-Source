@echo off
cd /d "%~dp0"
rem C: is small, so everything the build writes stays in this folder
set "CARGO_HOME=%~dp0.build\cargo"
set "CARGO_TARGET_DIR=%~dp0.build\target"
set "TMP=%~dp0.build\tmp"
set "TEMP=%~dp0.build\tmp"
if not exist "%TMP%" mkdir "%TMP%"
rem these are only for test builds and must never end up in the real one
for %%V in (TRIAL SITE UPDATES DISCORD_APP DISCORD_PIPE) do set "TRACKER_PLAYER_%%V="
cargo test --bin native || goto failed
cargo build --release --bin native || goto failed
"%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" /Q installer.iss || goto failed
echo.
echo Done: dist\Tracker Player Setup.exe
pause
exit /b 0
:failed
echo.
echo The build stopped. The reason is above.
pause
exit /b 1
