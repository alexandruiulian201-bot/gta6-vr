@echo off
setlocal
rem Builds viper_vr_host.dll and copies it to %LOCALAPPDATA%\darner\mods\ (stock Darner loads
rem every DLL there when the game starts).
rem   set GTA6_DIR=<your game folder>   to also copy the example settings to %GTA6_DIR%\mods\.
rem   set ONLY_BUILD=1                  to build without copying anything.
cd /d "%~dp0..\viper_vr_host"
set "DARNER_MODS=%LOCALAPPDATA%\darner\mods"

where cargo >nul 2>nul || (echo Rust ^(cargo^) not found: install it from https://rustup.rs & goto fail)

echo [1/3] Building viper_vr_host...
cargo build --release || goto fail
if defined ONLY_BUILD (echo Built: target\release\viper_vr_host.dll & goto ok)

echo [2/3] Copying viper_vr_host.dll to "%DARNER_MODS%"...
if not exist "%DARNER_MODS%" mkdir "%DARNER_MODS%"
copy /y "target\release\viper_vr_host.dll" "%DARNER_MODS%\viper_vr_host.dll" >nul || (echo Copy failed: close the game and try again. & goto fail)

echo [3/3] Settings...
if not defined GTA6_DIR (echo GTA6_DIR not set: copy viper_vr_host.toml to ^<game^>\mods\ yourself. & goto ok)
if exist "%GTA6_DIR%\mods\viper_vr_host.toml" (
  echo "%GTA6_DIR%\mods\viper_vr_host.toml" already exists: left as it is.
) else (
  copy "viper_vr_host.toml" "%GTA6_DIR%\mods\viper_vr_host.toml" >nul
  echo Example settings copied to "%GTA6_DIR%\mods\viper_vr_host.toml".
)
echo Done. Darner loads the DLL the next time the game starts.
echo To remove it: delete "%DARNER_MODS%\viper_vr_host.dll".

:ok
if not defined NOPAUSE pause
exit /b 0
:fail
if not defined NOPAUSE pause
exit /b 1
