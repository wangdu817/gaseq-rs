@echo off
setlocal
set "OUT=%~dp0"
for %%I in ("%OUT%..\..\..") do set "ROOT=%%~fI"
set "TMP=%OUT%_win_tmp"
set "TEMP=%TMP%"
if not exist "%TMP%" mkdir "%TMP%"
call "E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.44
if errorlevel 1 exit /b 1
set "RUSTUP_HOME=%ROOT%\.local\rustup"
set "CARGO_HOME=%ROOT%\.local\cargo"
set "CARGO_TARGET_DIR=%OUT%_win_target"
set "CANTERA_PREFIX="
set "CANTERA_DATA="
set "CONDA_PREFIX="
set "CONDA_DEFAULT_ENV="
cd /d "%ROOT%"
set "BUILD_LOG=win_build.log"
if /I "%~1"=="overdrive" (
    set "BUILD_LOG=win_overdrive_build.log"
    goto build
)
"%CARGO_HOME%\bin\cargo.exe" +1.85.0 test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model > "%OUT%win_g0_pure.log" 2>&1
if errorlevel 1 exit /b 1
:build
set "CANTERA_PREFIX=E:\gaseq-rust\envs\ct32-win"
"%CARGO_HOME%\bin\cargo.exe" +1.85.0 build --locked --offline --release -p gaseq-shell --bin gaseq-qual > "%OUT%%BUILD_LOG%" 2>&1
exit /b %ERRORLEVEL%
