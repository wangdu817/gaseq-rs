#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod advanced;
mod engine;
mod database;
mod desktop_project;
mod updater;

use base64::Engine as _;
use engine::{
    CatalogDto, Engine, FeedItemDto, PhiDto, ProjectOpenDto, SolveRequest, SolveResponse,
    SweepRequest, TransferResultDto, compute_set_phi, encode_delimited_cell, load_b05_ref_info,
    load_catalog_dto, open_project_file, run_sweep_live, save_project_file, solve_live,
    transfer_p_to_r, transfer_r_to_p,
};
use gaseq_app::sweep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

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
        Some(
            String::from_utf16_lossy(&buf[..len])
                .trim_end_matches('\0')
                .to_string(),
        )
    }

    pub fn detect(solid_forced: bool) -> WindowEnv {
        let build_str = read_hklm_string(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuildNumber",
        )
        .unwrap_or_else(|| "0".to_string());
        let build_num: u32 = build_str.trim().parse().unwrap_or(0);
        let is_win11 = build_num >= 22000;
        let is_rdp = unsafe { GetSystemMetrics(0x1000) } != 0;
        let mut hc = HighContrastW {
            cb_size: std::mem::size_of::<HighContrastW>() as u32,
            dw_flags: 0,
            lpsz_default_scheme: std::ptr::null_mut(),
        };
        let hc_ok = unsafe {
            SystemParametersInfoW(0x0042, hc.cb_size, (&mut hc as *mut HighContrastW).cast(), 0)
        };
        let high_contrast = hc_ok != 0 && (hc.dw_flags & 1) != 0;
        let transparency_enabled = read_hkcu_dword(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "EnableTransparency",
        )
        .map(|v| v != 0)
        .unwrap_or(true);

        let (mica_active, mica_reason) = if solid_forced {
            (false, "Fallback: -Solid flag requested".to_string())
        } else if !is_win11 {
            (
                false,
                format!("Fallback: Windows build {build_num} < 22000 (Win10)"),
            )
        } else if is_rdp {
            (false, "Fallback: Remote Desktop session (RDP)".to_string())
        } else if high_contrast {
            (false, "Fallback: High Contrast mode active".to_string())
        } else if !transparency_enabled {
            (
                false,
                "Fallback: System transparency disabled".to_string(),
            )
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
            mica_reason: "Fallback: non-Windows".to_string(),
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

#[cfg(target_os = "windows")]
mod win_dialog {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: *mut std::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    fn wide_filter() -> Vec<u16> {
        let s = "Gaseq Project (*.gaseq.json)\0*.gaseq.json;*.json\0All Files (*.*)\0*.*\0\0";
        OsStr::new(s).encode_wide().collect()
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn open_project_dialog() -> Option<String> {
        open_dialog(wide_filter(), "Open Gaseq Project (.gaseq.json)")
    }

    pub fn open_thermo_dialog() -> Option<String> {
        let filter = OsStr::new("CHEMKIN NASA-7 (*.dat;*.thr)\0*.dat;*.thr\0\0").encode_wide().collect();
        open_dialog(filter, "Import local NASA-7 / 导入本地 NASA-7")
    }

    fn open_dialog(filter: Vec<u16>, title: &str) -> Option<String> {
        let title = to_wide_nul(title);
        let mut buf = vec![0u16; 1024];
        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: 0,
            h_instance: 0,
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: buf.as_mut_ptr(),
            n_max_file: buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0008, // EXPLORER | FILEMUSTEXIST | NOCHANGEDIR
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: 0,
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            None
        }
    }

    pub fn save_project_dialog(default_name: &str) -> Option<String> {
        let filter = wide_filter();
        let title = to_wide_nul("Save Gaseq Project (.gaseq.json)");
        let def_ext = to_wide_nul("gaseq.json");
        let mut buf = vec![0u16; 1024];
        let initial = to_wide_nul(default_name);
        let copy_len = initial.len().min(buf.len());
        buf[..copy_len].copy_from_slice(&initial[..copy_len]);
        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: 0,
            h_instance: 0,
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: buf.as_mut_ptr(),
            n_max_file: buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            flags: 0x0008_0000 | 0x0000_0002 | 0x0000_0008, // EXPLORER | OVERWRITEPROMPT | NOCHANGEDIR
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: def_ext.as_ptr(),
            l_cust_data: 0,
            lpfn_hook: 0,
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };
        let ok = unsafe { GetSaveFileNameW(&mut ofn) };
        if ok != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            None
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
    drawer: bool,
    log_axis: bool,
    species: Option<String>,
    catalog: Option<String>,
    action: Option<String>,
    evidence: bool,
    evidence_dir: Option<PathBuf>,
    tag: Option<String>,
    lang: Option<String>,
    select_feed: Option<String>,
    width: Option<f64>,
    height: Option<f64>,
    stress_scroll: bool,
    stress_race: bool,
    verify_io: bool,
    auto_exit_ms: Option<u64>,
    import_db: Option<String>,
    open_project: Option<String>,
}

fn parse_cli() -> CliConfig {
    let mut cfg = CliConfig::default();
    if std::env::var_os("GASEQ_SOLID").is_some_and(|v| v == "1" || v == "true") {
        cfg.solid = true;
    }
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--import-db" {
            cfg.import_db = args.next();
            continue;
        }
        if let Some(path) = arg.strip_prefix("--import-db=") {
            cfg.import_db = Some(path.to_string());
            continue;
        }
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
        } else if low == "--evidence" || low == "-evidence" {
            cfg.evidence = true;
        } else if low == "--stress-scroll" {
            cfg.stress_scroll = true;
        } else if low == "--stress-race" {
            cfg.stress_race = true;
        } else if low == "--verify-io" {
            cfg.verify_io = true;
        } else if let Some(v) = arg.strip_prefix("--view=") {
            cfg.view = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--mode=") {
            cfg.mode = Some(v.to_ascii_uppercase());
        } else if let Some(v) = arg.strip_prefix("--cr=") {
            cfg.cr = v.parse().ok();
        } else if let Some(v) = arg.strip_prefix("--species=") {
            cfg.species = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--catalog=") {
            cfg.catalog = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--open-project=") {
            cfg.open_project = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--action=") {
            cfg.action = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--evidence-dir=") {
            cfg.evidence_dir = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--tag=") {
            cfg.tag = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--lang=").or_else(|| arg.strip_prefix("-lang=")) {
            let norm = v.trim().to_ascii_lowercase();
            if norm == "zh" || norm == "en" {
                cfg.lang = Some(norm);
            }
        } else if let Some(v) = arg.strip_prefix("--select-feed=") {
            cfg.select_feed = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--width=") {
            cfg.width = v.parse().ok();
        } else if let Some(v) = arg.strip_prefix("--height=") {
            cfg.height = v.parse().ok();
        } else if let Some(v) = arg.strip_prefix("--auto-exit-ms=") {
            cfg.auto_exit_ms = v.parse().ok();
        }
    }
    cfg
}

struct AppState {
    env: WindowEnv,
    engine: Arc<Engine>,
    evidence_dir: Option<PathBuf>,
    evidence: bool,
    tag: String,
}

fn default_evidence_dir(state: &AppState) -> PathBuf {
    state
        .evidence_dir
        .clone()
        .unwrap_or_else(|| engine::repo_root().join("evidence/w10/w10_ui_v1"))
}

#[tauri::command]
fn bootstrap(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let catalog: CatalogDto = load_catalog_dto(engine::DEFAULT_CATALOG_FILE)?;
    let b05_ref = load_b05_ref_info();
    Ok(json!({
        "catalog": catalog,
        "available_catalogs": ["nasa22_gas_he.yaml", "nasa21_gas.yaml"],
        "b05_ref": b05_ref,
        "window_env": state.env,
        "backend_version": state.engine.backend_version,
        "backend_commit": state.engine.backend_commit,
        "exe_dir": engine::exe_dir().display().to_string(),
        "evidence": state.evidence,
        "tag": state.tag,
    }))
}

#[tauri::command]
fn get_catalog(catalog_id: String) -> Result<CatalogDto, String> {
    load_catalog_dto(&catalog_id)
}

#[tauri::command]
async fn solve_case(
    state: tauri::State<'_, AppState>,
    req: SolveRequest,
) -> Result<SolveResponse, String> {
    let eng = state.engine.clone();
    tauri::async_runtime::spawn_blocking(move || solve_live(&eng, req))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_active_solve(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let sess = state.engine.session.lock().unwrap();
    if let Some(flag) = &sess.active_solve_cancel {
        flag.store(true, Ordering::Release);
    }
    Ok(())
}

#[tauri::command]
fn cmd_transfer_p_to_r(state: tauri::State<'_, AppState>) -> Result<TransferResultDto, String> {
    transfer_p_to_r(&state.engine)
}

#[tauri::command]
fn cmd_transfer_r_to_p(
    state: tauri::State<'_, AppState>,
    catalog_id: String,
    allowed_species: Vec<String>,
) -> Result<u64, String> {
    transfer_r_to_p(&state.engine, &catalog_id, allowed_species)
}

#[tauri::command]
fn start_sweep(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    req: SweepRequest,
) -> Result<u64, String> {
    let cancel = Arc::new(sweep::Cancellation::default());
    let run_id = req.run_id;
    {
        let mut sess = state.engine.session.lock().unwrap();
        if let Some(prev) = sess.active_sweep_cancel.take() {
            prev.cancel();
        }
        sess.active_sweep_cancel = Some(cancel.clone());
        sess.active_sweep_id = run_id;
    }

    let eng = state.engine.clone();
    std::thread::spawn(move || {
        let mut last_emit = Instant::now() - Duration::from_millis(200);
        let result = run_sweep_live(&eng, req, cancel, |done, total| {
            // Throttle progress events to <= 10 Hz
            if last_emit.elapsed() >= Duration::from_millis(100) || done == total {
                last_emit = Instant::now();
                let _ = app.emit(
                    "sweep-progress",
                    json!({ "run_id": run_id, "done": done, "total": total }),
                );
            }
        });
        let _ = app.emit("sweep-done", &result);
    });
    Ok(run_id)
}

#[tauri::command]
fn cancel_sweep(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let sess = state.engine.session.lock().unwrap();
    if let Some(c) = &sess.active_sweep_cancel {
        c.cancel();
    }
    Ok(())
}

#[tauri::command]
fn set_phi_preview(
    catalog_id: String,
    t1_k: f64,
    p1_pa: f64,
    feed: Vec<FeedItemDto>,
    target_phi: f64,
    roles: Option<std::collections::BTreeMap<String, String>>,
    scale_target: Option<String>,
) -> Result<(Vec<FeedItemDto>, PhiDto), String> {
    compute_set_phi(&catalog_id, t1_k, p1_pa, &feed, target_phi, roles, scale_target)
}

#[tauri::command]
fn phi_inspect(
    catalog_id: String,
    t1_k: f64,
    p1_pa: f64,
    feed: Vec<FeedItemDto>,
    roles: Option<std::collections::BTreeMap<String, String>>,
) -> Result<engine::PhiInspectDto, String> {
    engine::phi_inspect_compute(&catalog_id, t1_k, p1_pa, &feed, roles)
}

#[tauri::command]
fn pick_open_path() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        Ok(win_dialog::open_project_dialog())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(None)
    }
}

#[tauri::command]
fn pick_save_path(default_name: String) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        Ok(win_dialog::save_project_dialog(&default_name))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = default_name;
        Ok(None)
    }
}

#[tauri::command]
fn save_project(
    state: tauri::State<'_, AppState>,
    path: String,
    catalog_id: String,
    mode: String,
    frozen: bool,
    t1_k: f64,
    p1_pa: f64,
    target_t2_k: Option<f64>,
    target_p2_pa: Option<f64>,
    target_v_ratio: Option<f64>,
    target_cr: Option<f64>,
    feed: Vec<FeedItemDto>,
    disabled_products: Vec<String>,
    revision: u64,
    display_units: Value,
    advanced: Option<Value>,
    legacy_document: Option<String>,
) -> Result<String, String> {
    save_project_file(
        &state.engine,
        &path,
        &catalog_id,
        &mode,
        frozen,
        t1_k,
        p1_pa,
        target_t2_k,
        target_p2_pa,
        target_v_ratio,
        target_cr,
        &feed,
        &disabled_products,
        revision,
        display_units,
        advanced.unwrap_or(Value::Null),
        legacy_document,
    )
}

#[tauri::command]
fn open_project(path: String, active_catalog_id: String) -> Result<ProjectOpenDto, String> {
    Ok(open_project_file(&path, &active_catalog_id))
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
fn save_export_file(
    state: tauri::State<'_, AppState>,
    name: String,
    content: String,
    is_base64: bool,
) -> Result<String, String> {
    let safe_name = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '-' | '.'))
        .collect::<String>();
    if safe_name.is_empty() || safe_name.contains("..") {
        return Err("Invalid filename".to_string());
    }
    let dir = default_evidence_dir(&state);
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
    let dir = default_evidence_dir(&state);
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
fn get_evidence_dir(state: tauri::State<'_, AppState>) -> Result<String, String> {
    Ok(default_evidence_dir(&state).display().to_string())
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

fn ensure_blas_single_threaded() {
    for key in sweep::BLAS_ENV {
        if std::env::var(key).as_deref() != Ok("1") {
            unsafe {
                std::env::set_var(key, "1");
            }
        }
    }
}

fn main() {
    // Must execute before any native SDK DLL load or worker thread creation.
    ensure_blas_single_threaded();

    let cfg = parse_cli();
    let env_info = win_env::detect(cfg.solid);
    let eng = match Engine::new() {
        Ok(e) => Arc::new(e),
        Err(err) => {
            let log_dir = engine::repo_root().join("evidence/w10/w10_ui_v1");
            let _ = std::fs::create_dir_all(&log_dir);
            let _ = std::fs::write(
                log_dir.join("cantera_init_error.log"),
                format!("Failed to initialize Cantera 3.2.0 backend: {err}\n"),
            );
            std::process::exit(2);
        }
    };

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
            "drawer": cfg.drawer,
            "logAxis": cfg.log_axis,
            "species": cfg.species,
            "catalog": cfg.catalog,
            "action": cfg.action,
            "importDb": cfg.import_db,
            "openProject": cfg.open_project,
            "evidence": cfg.evidence,
            "stressScroll": cfg.stress_scroll,
            "stressRace": cfg.stress_race,
            "verifyIo": cfg.verify_io,
            "lang": cfg.lang,
            "selectFeed": cfg.select_feed,
            "tag": cfg.tag.clone().unwrap_or_else(|| "default".to_string()),
        })
    );

    let profile = std::env::var_os("GASEQ_WEBVIEW_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir()
                .join("gaseq-rs-desktop-webview")
                .join(cfg.tag.as_deref().unwrap_or("default"))
        });
    let _ = std::fs::create_dir_all(&profile);

    let mica_desired = env_info.mica_active;
    let init_w = cfg.width.unwrap_or(1280.0);
    let init_h = cfg.height.unwrap_or(800.0);
    let auto_exit_ms = cfg.auto_exit_ms;
    let update_boot_disabled = updater::UpdateBootDisabled(cfg.evidence || cfg.action.is_some());

    let app_state = AppState {
        env: env_info,
        engine: eng,
        evidence_dir: cfg.evidence_dir,
        evidence: cfg.evidence,
        tag: cfg.tag.unwrap_or_else(|| "default".to_string()),
    };

    let outcome = tauri::Builder::default()
        .manage(app_state)
        .manage(update_boot_disabled)
        .manage(database::DesktopDb::default())
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            updater::check_update,
            updater::download_and_launch_update,
            updater::open_external_url,
            get_catalog,
            solve_case,
            advanced::solve_advanced,
            database::db_view,
            database::db_import,
            database::pick_db_path,
            database::db_validate,
            database::db_edit,
            database::db_apply,
            database::db_species,
            database::db_remove,
            database::db_retry_imports,
            database::db_catalog_config,
            database::open_thermo_source,
            cancel_active_solve,
            cmd_transfer_p_to_r,
            cmd_transfer_r_to_p,
            start_sweep,
            cancel_sweep,
            set_phi_preview,
        phi_inspect,
            pick_open_path,
            pick_save_path,
            save_project,
            open_project,
            format_export,
            save_export_file,
            report_evidence,
            get_evidence_dir,
            win_minimize,
            win_toggle_maximize,
            win_is_maximized,
            win_close,
            win_start_drag
        ])
        .setup(move |app| {
            if let Some(ms) = auto_exit_ms {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(ms));
                    handle.exit(0);
                });
            }
            let mut builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .initialization_script(&boot_js)
                    .title("Gaseq RS")
                    .decorations(false)
                    .inner_size(init_w, init_h)
                    .min_inner_size(640.0, 400.0)
                    .data_directory(profile.clone())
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
                let fallback_js = format!(
                    "globalThis.__GASEQ_BOOT__ = Object.assign(globalThis.__GASEQ_BOOT__ || {{}}, {{solid: true, micaActive: false, micaReason: {}}});",
                    serde_json::to_string(&format!("Fallback: Mica init failed ({err})"))
                        .unwrap_or_default()
                );
                let profile2 = profile.join("solid");
                let _ = std::fs::create_dir_all(&profile2);
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .initialization_script(&fallback_js)
                    .title("Gaseq RS")
                    .decorations(false)
                    .inner_size(init_w, init_h)
                    .min_inner_size(640.0, 400.0)
                    .data_directory(profile2)
                    .transparent(false)
                    .build()?;
            }
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(error) = outcome {
        let log_dir = engine::repo_root().join("evidence/w10/w10_ui_v1");
        let _ = std::fs::create_dir_all(&log_dir);
        let _ = std::fs::write(log_dir.join("tauri_start_error.log"), error.to_string());
        std::process::exit(1);
    }
}
