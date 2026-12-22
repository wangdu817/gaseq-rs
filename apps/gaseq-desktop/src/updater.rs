use serde::{Deserialize, Serialize};
use std::sync::mpsc;
use std::time::Duration;
use std::{env, fs, path::PathBuf, process::Command};
use tauri::Url;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPOSITORY: &str = "https://github.com/wangdu817/gaseq-rs/";
const API: &str = "https://api.github.com/repos/wangdu817/gaseq-rs/releases/latest";
const SUMS: &str = "SHA256SUMS.txt";
const METADATA_LIMIT: usize = 1024 * 1024;
const METADATA_TIMEOUT_MS: i32 = 3000;
const INSTALLER_LIMIT: usize = 192 * 1024 * 1024;

#[derive(Serialize)]
pub struct UpdateCheck {
    status: &'static str,
    current_version: &'static str,
    install_mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    setup_asset: Option<Asset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    portable_asset: Option<Asset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256sums_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

fn version(tag: &str) -> Option<[u64; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut result = [0; 3];
    for number in &mut result {
        let part = parts.next()?;
        if part.is_empty()
            || !part.bytes().all(|b| b.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

fn install_mode() -> &'static str {
    let installed = env::current_exe().ok().is_some_and(|exe| {
        exe.parent().is_some_and(|dir| {
            let app_root = if dir
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("bin"))
            {
                dir.parent().unwrap_or(dir)
            } else {
                dir
            };
            app_root.join("unins000.exe").is_file()
        })
    });
    if installed { "installed" } else { "portable" }
}

pub struct UpdateBootDisabled(pub bool);

fn updates_disabled(boot_disabled: bool) -> bool {
    boot_disabled || env::var("GASEQ_DISABLE_UPDATE_CHECK").as_deref() == Ok("1")
}

fn loopback(url: &Url) -> bool {
    matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

fn parse_http(raw: &str) -> Result<Url, String> {
    if raw.contains(['\\', '\r', '\n', '\t', '\0']) {
        return Err("Invalid update URL".into());
    }
    let url = Url::parse(raw).map_err(|_| "Invalid update URL")?;
    if url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !(url.scheme() == "https" || (url.scheme() == "http" && loopback(&url)))
    {
        return Err("Invalid update URL".into());
    }
    Ok(url)
}

fn repository_url(raw: &str) -> Result<Url, String> {
    let url = parse_http(raw)?;
    if !raw.starts_with(REPOSITORY) || !url.as_str().starts_with(REPOSITORY) {
        return Err("URL is outside the Gaseq-RS GitHub repository".into());
    }
    Ok(url)
}

fn release_from(api: Url) -> Result<Release, String> {
    // WinHTTP applies its timers per operation. Bound the time the UI waits across
    // connection, redirects, response and decoding, even if a native call returns late.
    let (sender, receiver) = mpsc::sync_channel(1);
    let timeout = Duration::from_millis(METADATA_TIMEOUT_MS as u64);
    let deadline = std::time::Instant::now() + timeout;
    std::thread::Builder::new()
        .name("gaseq-update-metadata".into())
        .spawn(move || {
            let response = http::get(&api, METADATA_LIMIT, METADATA_TIMEOUT_MS, Some(deadline))
                .and_then(|bytes| {
                    serde_json::from_slice(&bytes)
                        .map_err(|e| format!("Invalid release metadata: {e}"))
                });
            let _ = sender.send(response);
        })
        .map_err(|e| e.to_string())?;
    receiver
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .map_err(|_| "Update metadata request timed out".to_owned())?
}

fn check(api: &str, manual: bool, disabled: bool) -> UpdateCheck {
    let mut result = UpdateCheck {
        status: if disabled { "disabled" } else { "offline" },
        current_version: CURRENT,
        install_mode: install_mode(),
        latest_version: None,
        release_url: None,
        notes: None,
        setup_asset: None,
        portable_asset: None,
        sha256sums_url: None,
        error: None,
    };
    if disabled {
        return result;
    }
    let metadata = parse_http(api).and_then(release_from).and_then(|release| {
        let latest = version(&release.tag_name).ok_or("Invalid release version")?;
        let url = repository_url(&release.html_url)?;
        Ok((release, latest, url))
    });
    let (release, latest, url) = match metadata {
        Ok(data) => data,
        Err(error) => {
            result.error = manual.then_some(error);
            return result;
        }
    };
    result.status = if latest > version(CURRENT).expect("package version must be major.minor.patch")
    {
        "update_available"
    } else {
        "up_to_date"
    };
    result.latest_version = Some(release.tag_name.trim_start_matches('v').to_owned());
    result.release_url = Some(url.into());
    result.notes = release.body;
    for asset in release.assets {
        if asset.name == SUMS {
            result.sha256sums_url = Some(asset.browser_download_url);
        } else if setup_name(&asset.name) {
            result.setup_asset = Some(asset);
        } else if asset.name == "portable.zip" || asset.name.ends_with("-portable.zip") {
            result.portable_asset = Some(asset);
        }
    }
    result
}

fn api_url() -> String {
    env::var("GASEQ_UPDATE_API_URL").unwrap_or_else(|_| API.to_owned())
}

#[tauri::command]
pub async fn check_update(
    manual: bool,
    boot: tauri::State<'_, UpdateBootDisabled>,
) -> Result<UpdateCheck, String> {
    let disabled = updates_disabled(boot.0);
    let api = api_url();
    tauri::async_runtime::spawn_blocking(move || check(&api, manual, disabled))
        .await
        .map_err(|e| e.to_string())
}

fn setup_name(name: &str) -> bool {
    (name == "setup.exe" || name.ends_with("-setup.exe"))
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn asset_url(raw: &str, name: &str, api: &Url) -> Result<Url, String> {
    let url = parse_http(raw)?;
    let production = repository_url(raw).is_ok()
        && url
            .path()
            .starts_with("/wangdu817/gaseq-rs/releases/download/");
    let mock = loopback(api) && url.origin() == api.origin();
    if !(production || mock)
        || url.query().is_some()
        || url.path_segments().and_then(|mut path| path.next_back()) != Some(name)
    {
        return Err("Invalid release asset URL".into());
    }
    Ok(url)
}

fn expected_hash<'a>(checksums: &'a str, filename: &str) -> Result<&'a str, String> {
    let mut matches = checksums.lines().filter_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim_start();
        (name.strip_prefix('*').unwrap_or(name) == filename).then_some(hash)
    });
    let hash = matches
        .next()
        .ok_or("Installer checksum entry is missing")?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || matches.next().is_some()
    {
        return Err("Installer checksum entry is invalid or ambiguous".into());
    }
    Ok(hash)
}

fn download(
    setup: &str,
    sums: &str,
    name: &str,
    api: &str,
    temp: PathBuf,
    dry_run: bool,
) -> Result<PathBuf, String> {
    if !setup_name(name) {
        return Err("Invalid installer filename".into());
    }
    let api = parse_http(api)?;
    let setup = asset_url(setup, name, &api)?;
    let sums = asset_url(sums, SUMS, &api)?;
    if setup.join(".").ok() != sums.join(".").ok() {
        return Err("Installer and checksum must belong to the same release".into());
    }
    let checksums = http::get(&sums, METADATA_LIMIT, 3000, None)?;
    let expected = expected_hash(
        std::str::from_utf8(&checksums).map_err(|_| "Invalid checksum file")?,
        name,
    )?;
    let installer = http::get(&setup, INSTALLER_LIMIT, 30000, None)?;
    if !gaseq_domain::sha256::hex_digest(&installer).eq_ignore_ascii_case(expected) {
        return Err("Installer SHA-256 mismatch".into());
    }

    // Write executable bytes only after verification. Allocate a new directory per download.
    let root = temp.join("Gaseq-RS-Update");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let directory = root.join(format!("{}-{timestamp}", std::process::id()));
    fs::create_dir(&directory).map_err(|e| e.to_string())?;
    let path = directory.join(name);
    let outcome = (|| -> std::io::Result<()> {
        fs::write(directory.join(SUMS), checksums)?;
        fs::write(&path, installer)?;
        if !dry_run {
            Command::new(&path).current_dir(&directory).spawn()?;
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(directory.join(SUMS));
        let _ = fs::remove_dir(&directory);
        return Err(error.to_string());
    }
    Ok(path)
}

#[tauri::command]
pub async fn download_and_launch_update(
    setup_url: String,
    sha256sums_url: String,
    asset_name: String,
    boot: tauri::State<'_, UpdateBootDisabled>,
) -> Result<PathBuf, String> {
    if updates_disabled(boot.0) {
        return Err("Updates are disabled".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        download(
            &setup_url,
            &sha256sums_url,
            &asset_name,
            &api_url(),
            env::temp_dir(),
            env::var("GASEQ_UPDATE_DRY_RUN").as_deref() == Ok("1"),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let url = repository_url(&url)?;
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(not(windows))]
    let mut command = Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    command
        .arg(url.as_str())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod http {
    use super::{Url, loopback};
    use std::{
        ffi::c_void,
        io,
        ptr::{null, null_mut},
    };

    type Internet = *mut c_void;
    const SECURE: u32 = 0x0080_0000;
    const NO_PROXY: u32 = 1;
    const AUTOMATIC_PROXY: u32 = 4;
    const REDIRECT_POLICY: u32 = 88;
    static REDIRECT_NEVER: u32 = 0;
    const STATUS_CODE_AS_NUMBER: u32 = 19 | 0x2000_0000;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> Internet;
        fn WinHttpConnect(
            session: Internet,
            host: *const u16,
            port: u16,
            reserved: u32,
        ) -> Internet;
        fn WinHttpOpenRequest(
            connection: Internet,
            verb: *const u16,
            path: *const u16,
            version: *const u16,
            referer: *const u16,
            accepts: *const *const u16,
            flags: u32,
        ) -> Internet;
        fn WinHttpSetTimeouts(
            handle: Internet,
            resolve: i32,
            connect: i32,
            send: i32,
            receive: i32,
        ) -> i32;
        fn WinHttpSetOption(handle: Internet, option: u32, data: *const c_void, length: u32)
        -> i32;
        fn WinHttpSendRequest(
            request: Internet,
            headers: *const u16,
            header_len: u32,
            data: *const c_void,
            data_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: Internet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: Internet,
            level: u32,
            name: *const u16,
            output: *mut c_void,
            length: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            request: Internet,
            output: *mut c_void,
            capacity: u32,
            length: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: Internet) -> i32;
    }

    struct Handle(Internet);

    impl Handle {
        fn new(handle: Internet, name: &str) -> Result<Self, String> {
            succeeded(i32::from(!handle.is_null()), name)?;
            Ok(Self(handle))
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    fn succeeded(value: i32, name: &str) -> Result<(), String> {
        if value == 0 {
            return Err(format!("{name}: {}", io::Error::last_os_error()));
        }
        Ok(())
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn get(
        url: &Url,
        limit: usize,
        receive_ms: i32,
        deadline: Option<std::time::Instant>,
    ) -> Result<Vec<u8>, String> {
        let agent = wide(concat!("Gaseq-RS/", env!("CARGO_PKG_VERSION")));
        let host = wide(url.host_str().ok_or("Missing host")?);
        let port = url.port_or_known_default().ok_or("Missing port")?;
        let path = wide(&match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_owned(),
        });
        let access = if loopback(url) {
            NO_PROXY
        } else {
            AUTOMATIC_PROXY
        };
        let flags = if url.scheme() == "https" { SECURE } else { 0 };
        // Synchronous calls keep the borrowed buffers alive through each API call.
        unsafe {
            let session = Handle::new(
                WinHttpOpen(agent.as_ptr(), access, null(), null(), 0),
                "WinHttpOpen",
            )?;
            succeeded(
                WinHttpSetTimeouts(session.0, 3000, 3000, 3000, receive_ms),
                "WinHttpSetTimeouts",
            )?;
            let connection = Handle::new(
                WinHttpConnect(session.0, host.as_ptr(), port, 0),
                "WinHttpConnect",
            )?;
            let request = Handle::new(
                WinHttpOpenRequest(
                    connection.0,
                    wide("GET").as_ptr(),
                    path.as_ptr(),
                    null(),
                    null(),
                    null(),
                    flags,
                ),
                "WinHttpOpenRequest",
            )?;
            if loopback(url) {
                succeeded(
                    WinHttpSetOption(
                        request.0,
                        REDIRECT_POLICY,
                        (&raw const REDIRECT_NEVER).cast(),
                        4,
                    ),
                    "WinHttpSetOption",
                )?;
            }
            succeeded(
                WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0),
                "WinHttpSendRequest",
            )?;
            succeeded(
                WinHttpReceiveResponse(request.0, null_mut()),
                "WinHttpReceiveResponse",
            )?;
            let mut status = 0u32;
            let mut length = 4;
            succeeded(
                WinHttpQueryHeaders(
                    request.0,
                    STATUS_CODE_AS_NUMBER,
                    null(),
                    (&raw mut status).cast(),
                    &mut length,
                    null_mut(),
                ),
                "WinHttpQueryHeaders",
            )?;
            if status != 200 {
                return Err(format!("HTTP {status}"));
            }
            let mut body = Vec::new();
            let mut buffer = [0u8; 16 * 1024];
            loop {
                if deadline.is_some_and(|deadline| std::time::Instant::now() >= deadline) {
                    return Err("Update metadata request timed out".into());
                }
                let mut read = 0;
                succeeded(
                    WinHttpReadData(
                        request.0,
                        buffer.as_mut_ptr().cast(),
                        buffer.len() as u32,
                        &mut read,
                    ),
                    "WinHttpReadData",
                )?;
                if read == 0 {
                    return Ok(body);
                }
                if body.len() + read as usize > limit {
                    return Err("Update response exceeds size limit".into());
                }
                body.extend_from_slice(&buffer[..read as usize]);
            }
        }
    }
}

#[cfg(not(windows))]
mod http {
    pub fn get(
        _: &tauri::Url,
        _: usize,
        _: i32,
        _: Option<std::time::Instant>,
    ) -> Result<Vec<u8>, String> {
        Err("Release updates require Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_strict_numeric_versions() {
        assert!(version("v1.10.0") > version("1.9.999"));
        assert_eq!(version("v1.0.1"), version("1.0.1"));
        for invalid in [
            "1.2",
            "01.2.3",
            "v1.2.3-beta",
            "1.2.3+build",
            "1.2.3.4",
            " 1.2.3",
            "1.2.+3",
        ] {
            assert_eq!(version(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn checksum_requires_one_exact_filename() {
        let hash = "A".repeat(64);
        assert_eq!(
            expected_hash(&format!("{hash}  *setup.exe\r\n"), "setup.exe"),
            Ok(hash.as_str())
        );
        assert!(expected_hash(&format!("{hash}  fake-setup.exe"), "setup.exe").is_err());
        assert!(
            expected_hash(
                &format!("{hash}  setup.exe\n{hash}  setup.exe"),
                "setup.exe"
            )
            .is_err()
        );
        assert!(expected_hash("00  setup.exe", "setup.exe").is_err());
    }

    #[test]
    fn external_url_stays_in_repository() {
        assert!(repository_url(&format!("{REPOSITORY}releases/tag/v1.0.2")).is_ok());
        for invalid in [
            "https://github.com/wangdu817/gaseq-rs-other/releases/",
            "https://github.com/wangdu817/gaseq-rs/../another/",
            "https://github.com/wangdu817/gaseq-rs/%2e%2e/another/",
            "https://github.com@another.com/wangdu817/gaseq-rs/",
            "http://github.com/wangdu817/gaseq-rs/releases/",
        ] {
            assert!(repository_url(invalid).is_err(), "{invalid}");
        }
    }
}
