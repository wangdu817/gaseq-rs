@echo off
call "%~dp0..\env.cmd"
if errorlevel 1 exit /b 1
set "CARGO_HOME=%~dp0..\cache\gpui-cargo"
set "CARGO_HTTP_MULTIPLEXING=false"
cd /d "%~dp0"
"%RUSTBIN%\rustc.exe" -Vv
"%RUSTBIN%\cargo.exe" check --target x86_64-pc-windows-msvc
