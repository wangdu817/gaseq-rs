#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[path = "../../shared/model.rs"]
#[allow(dead_code)]
mod model;

use base64::Engine;
use serde_json::{Value, json};
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[tauri::command]
fn bootstrap() -> Value {
    json!({
        "species": model::species(), "sweep": model::sweep(), "properties": model::PROPS,
        "ids": model::IDS, "evidence": std::env::args().any(|s| s == "--evidence"),
        "bench": std::env::args().any(|s| s == "--bench"),
    })
}

#[tauri::command]
async fn solve_tp(case: model::Case) -> Result<model::ResultTp, String> {
    tauri::async_runtime::spawn_blocking(move || model::solve(case))
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
fn save_artifact(kind: &str, data: &str) -> Result<String, String> {
    let (name, bytes) = match kind {
        "svg" => ("tauri_sweep.svg", data.as_bytes().to_vec()),
        "png" => ("tauri_sweep.png", base64::engine::general_purpose::STANDARD
            .decode(data).map_err(|e| e.to_string())?),
        "gui" | "frames" if std::env::args().any(|s| s == "--evidence" || s == "--bench") => {
            let name = if kind == "gui" { "tauri_gui.json" } else { "tauri_frames.json" };
            (name, data.as_bytes().to_vec())
        }
        _ => return Err("Unknown artifact".into()),
    };
    if bytes.len() > 16 * 1024 * 1024 { return Err("Artifact exceeds 16 MiB".into()); }
    let path = model::output().join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

fn main() {
    let profile = std::env::var_os("W2_WEBVIEW_DATA").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../cache/webview_profile"));
    let outcome = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![bootstrap, solve_tp, save_artifact])
        .setup(move |app| {
            #[cfg(target_os = "windows")]
            let mica = std::env::var_os("W2_MICA").is_some();
            #[cfg(not(target_os = "windows"))]
            let mica = false;
            let args = std::env::args().collect::<Vec<_>>();
            let setup = format!("globalThis.w2Appearance = {{mica:{mica},light:{}}}", args.iter().any(|a| a=="--light"));
            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())).initialization_script(&setup)
                .title("Gaseq W2 • Tauri").inner_size(1280.0, 800.0).min_inner_size(760.0, 670.0)
                .data_directory(profile).transparent(mica);
            if mica {
                builder = builder.effects(tauri::window::EffectsBuilder::new()
                    .effect(tauri::window::Effect::Mica).build());
            }
            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(error) = outcome {
        let _ = std::fs::write(model::output().join("tauri_start_error.log"), error.to_string());
        std::process::exit(1);
    }
}

