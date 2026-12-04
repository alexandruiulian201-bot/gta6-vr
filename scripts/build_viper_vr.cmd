@echo off
setlocal
rem Builds viper_vr.dll (the VIper mod) and copies it to %GTA6_DIR%\hotreload\.
rem   set GTA6_DIR=<your game folder, the one with viper.exe>
rem   set ONLY_BUILD=1   to build without copying anything.
cd /d "%~dp0..\viper_vr"

where cargo >nul 2>nul || (echo Rust ^(cargo^) not found: install it from https://rustup.rs & goto fail)

echo [1/2] Building viper_vr...
cargo build --release || goto fail
if defined ONLY_BUILD (echo Built: target\x86_64-pc-windows-msvc\release\viper_vr.dll & goto ok)

if not defined GTA6_DIR (echo Set GTA6_DIR to your game folder first. & goto fail)
echo [2/2] Copying viper_vr.dll to "%GTA6_DIR%\hotreload"...
if not exist "%GTA6_DIR%\hotreload" mkdir "%GTA6_DIR%\hotreload"
copy /y "target\x86_64-pc-windows-msvc\release\viper_vr.dll" "%GTA6_DIR%\hotreload\viper_vr.dll" >nul || goto fail
echo Done. If the game is running, the mod reloads by itself.
echo In game: Numpad0 = VR on/off, Numpad5 = recenter.

:ok
if not defined NOPAUSE pause
exit /b 0
:fail
if not defined NOPAUSE pause
exit /b 1
