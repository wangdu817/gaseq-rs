@echo off
call "%~dp0env.cmd"
if errorlevel 1 exit /b 1
cd /d "%~dp0%1"
"%RUSTBIN%\cargo.exe" build
