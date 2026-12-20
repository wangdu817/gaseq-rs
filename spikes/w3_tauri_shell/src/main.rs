#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod physics;

use base64::Engine;
use physics::{
    CatalogDto, FeedItemDto, PhiDto, SolveRequest, SolveResponse, encode_delimited_cell,
    load_b05_reference, load_catalog_dto, solve_request, compute_set_phi,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WindowEnv {
    mica_active: bool,
    mica_reason: String,
    solid_forced: bool,
    platform: String,
    os_build: String,
    is_rdp: bool,
    high_contrast: bool,
    transparency_enabled: bool,
    app_version: String,
}

#[cfg(target_os = "windows")]
mod win_env {
    use super::WindowEnv;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        lpsz_default_scheme: *mut u16,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut std::ffi::c_void,
            f_win_ini: u32,
        ) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut std::ffi::c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;

    fn read_hkcu_dword(sub: &str, name: &str) -> Option<u32> {
        let sub_w = to_wide(sub);
        let name_w = to_wide(name);
        let mut val: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                sub_w.as_ptr(),
                name_w.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut val as *mut u32).cast(),
                &mut size,
            )
        };
        if rc == 0 { Some(val) } else { None }
    }

    fn read_hklm_string(sub: &str, name: &str) -> Option<String> {
        let sub_w = to_wide(sub);
        let name_w = to_wide(name);
        let mut buf = vec![0u16; 128];
        let mut size: u32 = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sub_w.as_ptr(),
                name_w.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if rc != 0 {
            return None;
        }
        let len = (size as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..len]).trim_end_matches('\0').to_string())
    }

    pub fn detect(solid_forced: bool) -> WindowEnv {
        let build_str = read_hklm_string(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuildNumber",
        )
        .unwrap_or_else(|| "0".to_string());
        let build_num: u32 = build_str.trim().parse().unwrap_or(0);
        let is_win11 = build_num >= 22000;
        let is_rdp = unsafe { GetSystemMetrics(0x1000) } != 0; // SM_REMOTESESSION
        let mut hc = HighContrastW {
            cb_size: std::mem::size_of::<HighContrastW>() as u32,
            dw_flags: 0,
            lpsz_default_scheme: std::ptr::null_mut(),
        };
        let hc_ok = unsafe {
            SystemParametersInfoW(0x0042, hc.cb_size, (&mut hc as *mut HighContrastW).cast(), 0)
        };
        let high_contrast = hc_ok != 0 && (hc.dw_flags & 1) != 0; // HCF_HIGHCONTRASTON
        let transparency_enabled = read_hkcu_dword(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "EnableTransparency",
        )
        .map(|v| v != 0)
        .unwrap_or(true);

        let (mica_active, mica_reason) = if solid_forced {
            (false, "Fallback: -Solid flag requested".to_string())
        } else if !is_win11 {
            (false, format!("Fallback: Windows build {build_num} < 22000 (Win10)"))
        } else if is_rdp {
            (false, "Fallback: Remote Desktop session (RDP)".to_string())
        } else if high_contrast {
            (false, "Fallback: High Contrast mode active".to_string())
        } else if !transparency_enabled {
            (false, "Fallback: System transparency disabled".to_string())
        } else {
            (true, format!("Mica active (Win11 build {build_num})"))
        };

        WindowEnv {
            mica_active,
            mica_reason,
            solid_forced,
            platform: "windows".to_string(),
            os_build: build_str,
            is_rdp,
            high_contrast,
            transparency_enabled,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_env {
    use super::WindowEnv;
    pub fn detect(solid_forced: bool) -> WindowEnv {
        WindowEnv {
            mica_active: false,
            mica_reason: if solid_forced {
                "Fallback: -Solid flag requested".to_string()
            } else {
                format!("Fallback: non-Windows platform ({})", std::env::consts::OS)
            },
            solid_forced,
            platform: std::env::consts::OS.to_string(),
            os_build: "N/A".to_string(),
            is_rdp: false,
            high_contrast: false,
            transparency_enabled: false,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

#[derive(Default)]
struct CliConfig {
    light: bool,
    solid: bool,
    view: Option<String>,
    mode: Option<String>,
    frozen: bool,
    cr: Option<f64>,
    select_mol: Option<usize>,
    add_feed_6: bool,
    drawer: bool,
    log_axis: bool,
    species: Option<String>,
    evidence: bool,
    evidence_dir: Option<PathBuf>,
    tag: Option<String>,
    scale_width: Option<f64>,
    scale_height: Option<f64>,
}

fn parse_cli() -> CliConfig {
    let mut cfg = CliConfig::default();
    if std::env::var_os("GASEQ_SOLID").is_some_and(|v| v == "1" || v == "true") {
        cfg.solid = true;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    for arg in &args {
        let low = arg.to_ascii_lowercase();
        if low == "--light" || low == "-light" {
            cfg.light = true;
        } else if low == "--solid" || low == "-solid" {
            cfg.solid = true;
        } else if low == "--frozen" || low == "-frozen" {
            cfg.frozen = true;
        } else if low == "--drawer" || low == "-drawer" {
            cfg.drawer = true;
        } else if low == "--log" || low == "-log" {
            cfg.log_axis = true;
        } else if low == "--add-feed-6" || low == "-addfeed6" {
            cfg.add_feed_6 = true;
        } else if low == "--evidence" || low == "-evidence" {
            cfg.evidence = true;
        } else if let Some(v) = arg.strip_prefix("--view=") {
            cfg.view = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--mode=") {
            cfg.mode = Some(v.to_ascii_uppercase());
        } else if let Some(v) = arg.strip_prefix("--cr=") {
            cfg.cr = v.parse().ok();
        } else if let Some(v) = arg.strip_prefix("--select-mol=") {
            cfg.select_mol = v.parse().ok();
        } else if let Some(v) = arg.strip_prefix("--species=") {
            cfg.species = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--evidence-dir=") {
            cfg.evidence_dir = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--tag=") {
            cfg.tag = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--width=") {
            cfg.scale_width = v.parse().ok();
        } else if let Some(v) = arg.strip_prefix("--height=") {
            cfg.scale_height = v.parse().ok();
        }
    }
    cfg
}

struct AppState {
    env: WindowEnv,
    evidence_dir: Option<PathBuf>,
    evidence: bool,
    tag: String,
}

#[tauri::command]
fn bootstrap(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let catalog: CatalogDto = load_catalog_dto("nasa22_gas_he.yaml")?;
    let b05 = load_b05_reference()?;
    Ok(json!({
        "catalog": catalog,
        "b05": b05,
        "window_env": state.env,
        "repo_root": physics::repo_root().display().to_string(),
        "evidence": state.evidence,
        "tag": state.tag,
    }))
}

#[tauri::command]
fn get_catalog(catalog_id: String) -> Result<CatalogDto, String> {
    load_catalog_dto(&catalog_id)
}

#[tauri::command]
async fn solve_case(req: SolveRequest) -> Result<SolveResponse, String> {
    tauri::async_runtime::spawn_blocking(move || solve_request(&req))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_phi_preview(
    catalog_id: String,
    t1_k: f64,
    p1_pa: f64,
    feed: Vec<FeedItemDto>,
    target_phi: f64,
) -> Result<(Vec<FeedItemDto>, PhiDto), String> {
    compute_set_phi(&catalog_id, t1_k, p1_pa, &feed, target_phi)
}

#[tauri::command]
fn format_export(rows: Vec<Vec<String>>, format: String) -> Result<String, String> {
    let delim = match format.as_str() {
        "csv" => ',',
        "tsv" => '\t',
        other => return Err(format!("Unsupported export format: {other}")),
    };
    let mut out = String::new();
    for row in rows {
        let encoded: Vec<String> = row
            .iter()
            .map(|c| encode_delimited_cell(c, delim))
            .collect();
        out.push_str(&encoded.join(&delim.to_string()));
        out.push_str("\r\n");
    }
    Ok(out)
}

#[tauri::command]
fn save_export_file(name: String, content: String, is_base64: bool) -> Result<String, String> {
    let safe_name = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '-' | '.'))
        .collect::<String>();
    if safe_name.is_empty() || safe_name.contains("..") {
        return Err("Invalid filename".to_string());
    }
    let dir = physics::repo_root().join("evidence/w3/w3_ui_impl");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(safe_name);
    let bytes = if is_base64 {
        base64::engine::general_purpose::STANDARD
            .decode(content)
            .map_err(|e| e.to_string())?
    } else {
        content.into_bytes()
    };
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Export exceeds 32 MiB limit".to_string());
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
fn report_evidence(
    state: tauri::State<'_, AppState>,
    kind: String,
    payload: String,
) -> Result<String, String> {
    if !state.evidence {
        return Err("Evidence reporting disabled".to_string());
    }
    let dir = state
        .evidence_dir
        .clone()
        .unwrap_or_else(|| physics::repo_root().join("evidence/w3/w3_ui_impl"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_kind = kind
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '-' | '.'))
        .collect::<String>();
    let path = dir.join(safe_kind);
    std::fs::write(&path, payload.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
fn win_minimize(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window missing".to_string())?;
    win.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_toggle_maximize(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window missing".to_string())?;
    if win.is_maximized().map_err(|e| e.to_string())? {
        win.unmaximize().map_err(|e| e.to_string())?;
        Ok(false)
    } else {
        win.maximize().map_err(|e| e.to_string())?;
        Ok(true)
    }
}

#[tauri::command]
fn win_is_maximized(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window missing".to_string())?;
    win.is_maximized().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_close(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window missing".to_string())?;
    win.close().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_start_drag(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window missing".to_string())?;
    win.start_dragging().map_err(|e| e.to_string())
}

fn main() {
    let cfg = parse_cli();
    let env_info = win_env::detect(cfg.solid);
    let boot_js = format!(
        "globalThis.__GASEQ_BOOT__ = {};",
        json!({
            "light": cfg.light,
            "solid": !env_info.mica_active,
            "micaActive": env_info.mica_active,
            "micaReason": env_info.mica_reason,
            "view": cfg.view,
            "mode": cfg.mode,
            "frozen": cfg.frozen,
            "cr": cfg.cr,
            "selectMol": cfg.select_mol,
            "addFeed6": cfg.add_feed_6,
            "drawer": cfg.drawer,
            "logAxis": cfg.log_axis,
            "species": cfg.species,
            "evidence": cfg.evidence,
            "tag": cfg.tag.clone().unwrap_or_else(|| "default".to_string()),
        })
    );

    let profile = std::env::var_os("W3_WEBVIEW_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".tmp/webview_profile"));
    let _ = std::fs::create_dir_all(&profile);

    let mica_desired = env_info.mica_active;
    let init_w = cfg.scale_width.unwrap_or(1280.0);
    let init_h = cfg.scale_height.unwrap_or(800.0);

    let app_state = AppState {
        env: env_info,
        evidence_dir: cfg.evidence_dir,
        evidence: cfg.evidence,
        tag: cfg.tag.unwrap_or_else(|| "default".to_string()),
    };

    let outcome = tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            get_catalog,
            solve_case,
            set_phi_preview,
            format_export,
            save_export_file,
            report_evidence,
            win_minimize,
            win_toggle_maximize,
            win_is_maximized,
            win_close,
            win_start_drag
        ])
        .setup(move |app| {
            let mut builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .initialization_script(&boot_js)
                    .title("Gaseq RS")
                    .decorations(false)
                    .inner_size(init_w, init_h)
                    .min_inner_size(1000.0, 680.0)
                    .data_directory(profile)
                    .transparent(mica_desired);
            #[cfg(target_os = "windows")]
            if mica_desired {
                builder = builder.effects(
                    tauri::window::EffectsBuilder::new()
                        .effect(tauri::window::Effect::Mica)
                        .build(),
                );
            }
            if let Err(err) = builder.build() {
                // Fallback to solid non-transparent window if Mica initialization fails
                let fallback_js = format!(
                    "globalThis.__GASEQ_BOOT__ = Object.assign(globalThis.__GASEQ_BOOT__ || {{}}, {{solid: true, micaActive: false, micaReason: {}}});",
                    serde_json::to_string(&format!("Fallback: Mica init failed ({err})")).unwrap_or_default()
                );
                let profile2 = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".tmp/webview_profile_solid");
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .initialization_script(&fallback_js)
                    .title("Gaseq RS")
                    .decorations(false)
                    .inner_size(init_w, init_h)
                    .min_inner_size(1000.0, 680.0)
                    .data_directory(profile2)
                    .transparent(false)
                    .build()?;
            }
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(error) = outcome {
        let log_dir = physics::repo_root().join("evidence/w3/w3_ui_impl");
        let _ = std::fs::create_dir_all(&log_dir);
        let _ = std::fs::write(log_dir.join("tauri_start_error.log"), error.to_string());
        std::process::exit(1);
    }
}
