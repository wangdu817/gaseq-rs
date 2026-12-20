@echo off
call "E:\Program Files\VSC\VC\Auxiliary\Build\vcvars64.bat" >nul
set "RUSTUP_HOME=E:\gaseq-rust\gaseq-rs\.local\rustup"
set "CARGO_HOME=E:\gaseq-rust\gaseq-rs\spikes\w2_ui\cache\cargo"
set "CANTERA_PREFIX=E:\gaseq-rust\envs\ct32-win"
set "PATH=E:\gaseq-rust\gaseq-rs\.local\cargo\bin;%RUSTUP_HOME%\toolchains\1.85.0-x86_64-pc-windows-msvc\bin;%CANTERA_PREFIX%\Library\bin;%PATH%"
cd /d E:\gaseq-rust\gaseq-rs\apps\gaseq-desktop
cargo build --release --locked --offline
