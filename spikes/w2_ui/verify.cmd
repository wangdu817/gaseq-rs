@echo off
call "%~dp0env.cmd"
if errorlevel 1 exit /b 1
cd /d "%~dp0%1"
"%RUSTBIN%\rustc.exe" -Vv
where cl
"%RUSTBIN%\cargo.exe" build --locked --offline
if errorlevel 1 exit /b 1
"%RUSTBIN%\cargo.exe" test --locked --offline -- --nocapture
if errorlevel 1 exit /b 1
dumpbin /dependents "target\debug\%2.exe"
