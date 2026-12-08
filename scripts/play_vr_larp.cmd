@echo off
setlocal
rem Starts GTA VI with VIper (and the VR mod) using larp instead of Darner.
rem   set LARP_DIR=<your larp folder, the one with bin\larp.exe>
rem   set GTA6_DIR=<your game folder, the one with viper.exe>
rem Sets the same variables as larp's bin\launch.ps1 (shader cache, saves, DLSS/FSR), then runs
rem the game's viper.exe with larp as the runtime. viper.toml is not changed.
rem For VR: larp's frame generation OFF (F10) and no F7 first-person view.
rem NVIDIA: VIper runs a copy of larp.exe named bin\.victory.viper-<hash>.exe; give it the same
rem shader cache as larp.exe (admin): bin\larp.exe nv-profile --mb 2048 --exe <that name>

if not defined LARP_DIR (echo Set LARP_DIR first. & goto fail)
if not defined GTA6_DIR (echo Set GTA6_DIR first. & goto fail)
if not exist "%LARP_DIR%\bin\larp.exe" (echo larp not found in "%LARP_DIR%". & goto fail)
if not exist "%GTA6_DIR%\viper.exe" (echo viper.exe not found in "%GTA6_DIR%". & goto fail)
if not exist "%LARP_DIR%\bin\mods\viper_vr_host.dll" (
  echo Warning: no viper_vr_host.dll in "%LARP_DIR%\bin\mods": nothing will show in the headset.
)

set "LARP_CACHE_DIR=%LARP_DIR%\cache"
set "LARP_DATA_DIR=%LARP_DIR%\data"
set "LARP_FRAME_RATE=60"
set "LARP_DLSS_PATH=%LARP_DIR%\bin\dlss"
set "LARP_FSR_PATH=%LARP_DIR%\bin\fsr"
set "LARP_DS_TRIGGERS=1"
set "LARP_PROMPTS=auto"
set "LARP_TRAINER=1"

cd /d "%GTA6_DIR%"
"%GTA6_DIR%\viper.exe" --runtime "%LARP_DIR%\bin\larp.exe" -- -skipToIIS
echo Exit code: %errorlevel%
if not defined NOPAUSE pause
exit /b 0
:fail
if not defined NOPAUSE pause
exit /b 1
