@echo off
setlocal
cd /d "%~dp0..\.."
if not exist evidence\w4\.scratch\inputs mkdir evidence\w4\.scratch\inputs
copy /Y evidence\w3\w3_t2_backend\inputs\* evidence\w4\.scratch\inputs\ >nul
copy /Y evidence\w1\ref_cards\A_core_reference.json evidence\w4\.scratch\inputs\ >nul
call "E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.44
if errorlevel 1 exit /b 1
set "RUSTUP_HOME=%CD%\.local\rustup"
set "CARGO_HOME=%CD%\.local\cargo"
set "CARGO_TARGET_DIR=%CD%\evidence\w4\.scratch\target"
set "CANTERA_PREFIX=E:\gaseq-rust\envs\ct32-win"
set "CANTERA_DATA="
set "CONDA_PREFIX="
"%CARGO_HOME%\bin\cargo.exe" build --locked --offline --release -p gaseq-shell > evidence\w4\windows_build.log 2>&1
if errorlevel 1 exit /b 1
set "CANTERA_PREFIX="
set "CARGO_TARGET_DIR=%CD%\evidence\w4\.scratch\target-pure"
"%CARGO_HOME%\bin\cargo.exe" test -p gaseq-domain -p gaseq-app -p gaseq-view-model --locked --offline > evidence\w4\windows_g0_pure.log 2>&1
exit /b %ERRORLEVEL%
