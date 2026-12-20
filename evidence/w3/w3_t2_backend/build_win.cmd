@echo off
setlocal
call "E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.44
if errorlevel 1 exit /b 1
set "RUSTUP_HOME=%CD%\.local\rustup"
set "CARGO_HOME=%CD%\.local\cargo"
set "CANTERA_PREFIX=E:\gaseq-rust\envs\ct32-win"
set "CANTERA_DATA="
set "CONDA_PREFIX="
set "evidence_dir=%CD%\evidence\w3\w3_t2_backend"
set "CARGO_TARGET_DIR=%evidence_dir%\target-win17-v143"
where cl > "%evidence_dir%\win_compilers.txt"
"%CARGO_HOME%\bin\rustc.exe" -Vv >> "%evidence_dir%\win_compilers.txt"
echo VCToolsVersion=%VCToolsVersion% WindowsSDKVersion=%WindowsSDKVersion% >> "%evidence_dir%\win_compilers.txt"
"%CARGO_HOME%\bin\cargo.exe" build --release --locked --offline -p gaseq-shell > "%evidence_dir%\win17_v143_build.log" 2>&1
if errorlevel 1 exit /b 1
set "CARGO_TARGET_DIR=%evidence_dir%\target-win20-v143"
"%CARGO_HOME%\bin\cargo.exe" build --release --locked --offline -p gaseq-shell --bin gaseq-smoke --no-default-features --features ct32-cxx20 > "%evidence_dir%\win20_v143_build.log" 2>&1
if errorlevel 1 exit /b 1
set "CANTERA_PREFIX="
set "CARGO_TARGET_DIR=%evidence_dir%\target-pure-v143"
"%CARGO_HOME%\bin\cargo.exe" test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model > "%evidence_dir%\win_g0_pure_final.log" 2>&1
exit /b %ERRORLEVEL%
