#![windows_subsystem = "windows"]

use std::{
    env,
    ffi::{OsString, c_void},
    fs,
    path::Path,
    process::{self, Command},
    ptr,
};

const PAYLOAD: [&str; 4] = [
    r"bin\gaseq-desktop.exe",
    r"bin\cantera_shared.dll",
    r"data\catalogs\nasa22_gas_he.yaml",
    r"data\catalogs\c3mech_v420\c3mech_v420_clean.dat",
];
const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const WEBVIEW_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
const RRF_RT_REG_SZ: u32 = 2;
const MB_ICONERROR: u32 = 0x10;
const MB_YESNO: u32 = 4;
const MB_DEFBUTTON2: u32 = 0x100;
const IDYES: i32 = 6;
const SW_SHOWNORMAL: i32 = 1;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(window: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        window: isize,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> isize;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn has_runtime_version(key: isize, subkey: &str) -> bool {
    let mut version = [0u16; 64];
    let mut size = size_of_val(&version) as u32;
    // The strings are NUL-terminated. The size is the writable capacity in bytes.
    let result = unsafe {
        RegGetValueW(
            key,
            wide(subkey).as_ptr(),
            wide("pv").as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            version.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != 0 {
        return false;
    }
    let len = version.iter().position(|&c| c == 0).unwrap_or(version.len());
    let version = String::from_utf16_lossy(&version[..len]);
    let parts = version.split('.').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>();
    parts.is_ok_and(|parts| parts.len() == 4 && parts.into_iter().any(|part| part > 0))
}

fn webview2_available() -> bool {
    env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER").is_some_and(|value| !value.is_empty())
        || has_runtime_version(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\WOW6432Node\{CLIENT}"))
        || has_runtime_version(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\{CLIENT}"))
        || has_runtime_version(HKEY_CURRENT_USER, &format!(r"SOFTWARE\{CLIENT}"))
}

fn report(message: &str, no_dialog: bool, offer_download: bool) {
    if let Some(path) = env::var_os("GASEQ_LAUNCHER_DIAG_FILE") {
        if let Err(err) = fs::write(path, message) {
            eprintln!("{err}");
        }
    }
    if no_dialog {
        eprintln!("{message}");
        return;
    }
    let flags = MB_ICONERROR
        | if offer_download { MB_YESNO | MB_DEFBUTTON2 } else { 0 };
    // Both wide strings remain valid for the duration of the modal call.
    let choice = unsafe { MessageBoxW(0, wide(message).as_ptr(), wide("Gaseq-RS").as_ptr(), flags) };
    if offer_download && choice == IDYES {
        // Open the fixed HTTPS URL using the user's default browser.
        unsafe {
            ShellExecuteW(
                0,
                wide("open").as_ptr(),
                wide(WEBVIEW_URL).as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

fn launch(root: &Path, args: &[OsString], no_dialog: bool, preflight_only: bool) -> i32 {
    let missing: Vec<_> = PAYLOAD.into_iter().filter(|file| !root.join(file).is_file()).collect();
    if !missing.is_empty() {
        report(
            &format!(
                "Gaseq-RS 文件不完整。请先解压整个 ZIP 压缩包，再从解压后的文件夹运行 Gaseq-RS.exe，或使用安装程序重新安装。\n\n\
                 Gaseq-RS files are missing. Extract the entire ZIP archive first, then run Gaseq-RS.exe from the extracted folder, or reinstall using Setup.\n\n\
                 缺少文件 / Missing files:\n{}",
                missing.join("\n")
            ),
            no_dialog,
            false,
        );
        return 2;
    }
    if !webview2_available() {
        report(
            &format!(
                "未找到 Microsoft Edge WebView2 运行时。请安装 Evergreen 运行时后重试。是否打开微软下载页面？\n\n\
                 Microsoft Edge WebView2 Runtime is missing. Install the Evergreen Runtime and try again. Open the Microsoft download page?\n\n\
                 {WEBVIEW_URL}"
            ),
            no_dialog,
            true,
        );
        return 3;
    }
    if preflight_only {
        return 0;
    }

    let mut path = root.join("bin").into_os_string();
    if let Some(previous) = env::var_os("PATH").filter(|value| !value.is_empty()) {
        path.push(";");
        path.push(previous);
    }
    let child = Command::new(root.join(PAYLOAD[0]))
        .args(args)
        .env("PATH", path)
        .spawn()
        .and_then(|mut child| {
            if args.is_empty() { Ok(0) } else { child.wait().map(|status| status.code().unwrap_or(1)) }
        });
    match child {
        Ok(code) => code,
        Err(err) => {
            report(&format!("无法启动 Gaseq-RS。\nCould not start Gaseq-RS.\n\n{err}"), no_dialog, false);
            4
        }
    }
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let preflight_only = args.len() == 1 && args[0] == "--preflight-check";
    let no_dialog = preflight_only || env::var_os("GASEQ_LAUNCHER_NO_DIALOG").is_some_and(|v| v == "1");
    let code = match env::current_exe() {
        Ok(exe) if exe.parent().is_some() => launch(exe.parent().unwrap(), &args, no_dialog, preflight_only),
        _ => {
            report("无法确定 Gaseq-RS 所在文件夹。\nCould not locate the Gaseq-RS folder.", no_dialog, false);
            4
        }
    };
    process::exit(code);
}
