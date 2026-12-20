@echo off
set "SPIKE=%~dp0"
set "CARGO_HOME=%SPIKE%cache\cargo"
set "TEMP=%SPIKE%cache\tmp"
set "TMP=%TEMP%"
set "CANTERA_PREFIX=E:\gaseq-rust\envs\ct32-win"
set "PATH=%CANTERA_PREFIX%\Library\bin;%PATH%"
set "RUSTBIN=E:\gaseq-rust\gaseq-rs\.local\rustup\toolchains\1.85.0-x86_64-pc-windows-msvc\bin"
set "RUSTC=%RUSTBIN%\rustc.exe"
set "CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS=fallback"
set "CARGO_PROFILE_DEV_DEBUG=0"
set "CARGO_BUILD_JOBS=5"
set "CARGO_HTTP_TIMEOUT=25"
set "CARGO_NET_RETRY=1"
set "W2_EVIDENCE=%SPIKE%..\..\evidence\w2"
call "E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat" 10.0.26100.0 -vcvars_ver=14.44
if errorlevel 1 exit /b 1
set "CXX=%VCToolsInstallDir%bin\HostX64\x64\cl.exe"
