use std::{env, fs, io::ErrorKind, path::PathBuf, process::Command};

fn main() {
    let icon = PathBuf::from("../gaseq-desktop/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let script = out.join("launcher.rc");
    let resource = out.join("launcher.res");
    let icon_path = env::current_dir().expect("build directory").join(icon);
    let icon_path = icon_path.to_string_lossy().replace('\\', "/");
    fs::write(&script, format!("1 ICON \"{icon_path}\"\n")).expect("write icon resource script");
    match Command::new("rc.exe")
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg(&script)
        .status()
    {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bin=Gaseq-RS={}", resource.display());
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            println!("cargo:warning=rc.exe unavailable; launcher built without icon");
        }
        result => panic!("rc.exe failed to compile the launcher icon: {result:?}"),
    }
}
