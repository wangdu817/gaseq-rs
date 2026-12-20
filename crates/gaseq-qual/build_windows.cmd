@echo off
setlocal
set "ROOT=%~dp0..\.."
set "OUT=%ROOT%\evidence\w7"
set "TMP=%OUT%\_win_build\tmp"
set "TEMP=%TMP%"
if not exist "%TMP%" mkdir "%TMP%"
call "E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.44
if errorlevel 1 exit /b 1
set "RUSTUP_HOME=%ROOT%\.local\rustup"
set "CARGO_HOME=%ROOT%\.local\cargo"
set "CARGO_TARGET_DIR=%OUT%\_win_build\target"
set "CANTERA_PREFIX="
set "CANTERA_DATA="
set "CONDA_PREFIX="
set "CONDA_DEFAULT_ENV="
cd /d "%OUT%\_win_build\source"
"%CARGO_HOME%\bin\cargo.exe" +1.85.0 test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model > "%OUT%\win_g0_pure.log" 2>&1
if errorlevel 1 exit /b 1
set "CANTERA_PREFIX=E:\gaseq-rust\envs\ct32-win"
"%CARGO_HOME%\bin\cargo.exe" +1.85.0 build --locked --offline --release -p gaseq-shell --bin gaseq-qual > "%OUT%\win_build.log" 2>&1
exit /b %ERRORLEVEL%
