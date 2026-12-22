use crate::{advanced::GRAPHITE, engine, win_dialog};
use gaseq_backend_cantera::CanteraWaveGas;
use gaseq_domain::{Element, catalog::ThermoCatalog, sha256};
use gaseq_thermo_db as db;
use serde::{Deserialize, Serialize};
mod storage;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const C3: &str = "builtin:c3mech_v4.2.0";
const EDITED: &str = "local:edited";
const SOURCES: [(&str, &str, &str); 3] = [
    ("builtin:nasa22", "NASA-22", engine::DEFAULT_CATALOG_FILE),
    ("builtin:nasa21", "NASA-21", "nasa21_gas.yaml"),
    ("builtin:nasa23", "NASA-23 + C(gr)", GRAPHITE),
];

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    priority: Vec<String>,
    single: bool,
    quarantined: bool,
    benchmarks: BTreeMap<String, (String, String)>,
}

pub struct Database {
    sources: Vec<db::ParsedCatalog>,
    imports: Vec<storage::Import>,
    warnings: Vec<String>,
}

type SourceState = Arc<Mutex<Option<Database>>>;
pub type DesktopDb = SourceState;
type Active = (Vec<u8>, db::CatalogProvenanceV2, Vec<String>);
static APPLIED: OnceLock<Mutex<BTreeMap<String, Active>>> = OnceLock::new();

fn parse_yaml(source: db::CatalogSource, bytes: &[u8]) -> Result<db::ParsedCatalog, String> {
    db::parse_cantera_yaml_catalog(source, bytes).map_err(|e| e.to_string())
}

fn catalog_directory() -> Result<PathBuf, String> {
    Ok(engine::catalog_path(engine::DEFAULT_CATALOG_FILE)?
        .parent()
        .unwrap()
        .to_owned())
}

fn builtin(source_id: &str, label: &str, file: &str) -> Result<db::ParsedCatalog, String> {
    let bytes = fs::read(catalog_directory()?.join(file)).map_err(|e| e.to_string())?;
    let source = db::CatalogSource::new(
        source_id,
        label,
        "BSD-3-Clause",
        true,
        sha256::hex_digest(&bytes),
        true,
    );
    if file != GRAPHITE {
        return parse_yaml(source, &bytes);
    }
    // W9's two-phase file contains two self-contained NASA-7 phase blocks.
    let text = std::str::from_utf8(&bytes)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n");
    let (gas_phase, tail) = text
        .split_once("  - name: graphite\n")
        .ok_or("Missing graphite phase")?;
    let (solid_phase, species) = tail
        .split_once("\nspecies:\n")
        .ok_or("Missing species block")?;
    let (gas_species, solid_species) = species
        .split_once("  - name: 'C(gr)'\n")
        .ok_or("Missing C(gr) record")?;
    let mut gas = parse_yaml(
        source.clone(),
        format!("{gas_phase}species:\n{gas_species}").as_bytes(),
    )?;
    let solid = parse_yaml(source.clone(),
        format!("source-sha256: {}\nphases:\n  - name: graphite\n{solid_phase}\nspecies:\n  - name: 'C(gr)'\n{solid_species}", source.sha256).as_bytes())?;
    gas.entries.extend(solid.entries);
    gas.recompute_counters();
    Ok(gas)
}

impl Database {
    fn load() -> Result<Self, String> {
        let mut sources = SOURCES
            .iter()
            .map(|(id, label, file)| builtin(id, label, file))
            .collect::<Result<Vec<_>, _>>()?;
        let dir = catalog_directory()?.join("c3mech_v420");
        let bytes = fs::read(dir.join("c3mech_v420_clean.dat")).map_err(|e| e.to_string())?;
        let mut source = db::CatalogSource::new(C3, "C3Mech V4.2.0", "CC-BY-4.0", true, "", true);
        source.citation =
            fs::read_to_string(dir.join("CITATION.cff")).map_err(|e| e.to_string())?;
        source.usage_terms =
            fs::read_to_string(dir.join("USAGE_TERMS.md")).map_err(|e| e.to_string())?;
        let mut c3 = db::parse_nasa7_chemkin(source.clone(), &bytes, false, 101325.0)
            .map_err(|e| e.to_string())?;
        let quarantine =
            fs::read(dir.join("c3mech_v420_quarantine.dat")).map_err(|e| e.to_string())?;
        let isolated_records = db::parse_nasa7_chemkin(source, &quarantine, false, 101325.0)
            .map_err(|e| e.to_string())?;
        if c3.entries.len() != 5115
            || isolated_records.entries.len() != 219
            || isolated_records
                .entries
                .iter()
                .any(|e| e.status != db::EntryStatus::Quarantined)
        {
            return Err("C3Mech clean / quarantine manifest count differs".into());
        }
        c3.entries.extend(isolated_records.entries);
        c3.recompute_counters();
        sources.push(c3);
        let mut database = Self { sources, imports: vec![], warnings: vec![] };
        if !isolated() && crate::parse_cli().import_db.is_none() {
            storage::load(&mut database);
        }
        Ok(database)
    }

    fn merge(&self, cfg: &Config) -> Result<db::MergedCatalog, String> {
        if cfg.priority.is_empty() && !isolated() && crate::parse_cli().import_db.is_none() {
            return Err("Select at least one thermo library".into());
        }
        let priority = if cfg.priority.is_empty() {
            self.sources.iter().map(|c| c.source.id.clone()).collect()
        } else {
            cfg.priority.clone()
        };
        let mode = if cfg.single {
            db::CatalogMode::Single {
                source_id: priority[0].clone(),
            }
        } else {
            db::CatalogMode::Merged {
                priority_order: priority,
                alias_table: db::default_alias_table(),
                per_species_override: cfg
                    .benchmarks
                    .iter()
                    .map(|(key, (source, entry))| {
                        (
                            key.clone(),
                            db::OverrideSpec {
                                source_id: source.clone(),
                                entry_id: Some(entry.clone()),
                                reason: "desktop selection".into(),
                            },
                        )
                    })
                    .collect(),
                allow_quarantined: cfg.quarantined,
            }
        };
        db::merge_catalogs(
            &self.sources.iter().collect::<Vec<_>>(),
            &mode,
            &db::FilterMode::IncludeCondensed {
                allow_species: vec!["C(gr)".into()],
            },
        )
        .map_err(|e| e.to_string())
    }

    fn import(&mut self, path: &Path) -> Result<String, String> {
        let record = storage::read_import(path)?;
        if self.sources.iter().any(|c| c.source.id == record.0.id) {
            return Err("This thermodynamic library is already imported".into());
        }
        if !isolated() && crate::parse_cli().import_db.is_none() {
            storage::persist(&record.0, &record.2)?;
            self.imports.push(record.0.clone());
        }
        self.sources.push(record.1);
        Ok(record.0.id)
    }

    fn entry(&self, id: &str) -> Option<&db::ThermoEntry> {
        self.sources.iter().find_map(|c| c.find_by_entry_id(id))
    }
}

fn with_db<T>(
    state: &SourceState,
    task: impl FnOnce(&mut Database) -> Result<T, String>,
) -> Result<T, String> {
    let mut lock = state.lock().map_err(|e| e.to_string())?;
    if lock.is_none() {
        *lock = Some(Database::load()?);
    }
    task(lock.as_mut().unwrap())
}

fn entry_json(e: &db::ThermoEntry) -> Value {
    json!({"id": e.entry_id, "source": e.source_id, "name": e.raw_name, "key": e.canonical_key,
        "note": e.note, "elements": e.elements, "temps": [e.t_low,e.t_mid,e.t_high],
        "low": e.coeffs_low, "high": e.coeffs_high, "pressure": e.p_ref_pa,
        "phase": e.phase.code(), "status": e.status.as_str(),
        "jump": [e.continuity.dcp_r, e.continuity.dh_rt, e.continuity.ds_r]})
}

fn exceeds_percent(conflict: &db::SpeciesConflict) -> bool {
    conflict.curve_points.iter().any(|p| {
        let Some(base) = p.values_by_source.get(&conflict.winner_source_id) else {
            return false;
        };
        p.delta_vs_winner.values().any(|d| {
            [d.dcp_r, d.dh_rt, d.ds_r]
                .into_iter()
                .zip([base.cp_r, base.h_rt, base.s_r])
                .any(|(delta, value)| delta.abs() > 0.01 * value.abs().max(1e-12))
        })
    })
}

#[tauri::command]
pub async fn db_view(
    state: tauri::State<'_, DesktopDb>,
    config: Config,
    key: String,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || with_db(&state, |db| {
        let merged = db.merge(&config)?;
        let sources: Vec<_> = db.sources.iter().map(|c| json!({"id":c.source.id,"label":c.source.label,
            "license":c.source.license,"clean":c.entries.len()-c.quarantined_count-c.parse_error_count,
            "quarantine":c.quarantined_count, "sha256":c.source.sha256, "diagnostics":c.diagnostics.len()})).collect();
        let conflicts: BTreeMap<_,_> = merged.conflict_report.conflicts.iter().map(|c| (c.species_key.as_str(), c)).collect();
        let enabled = |id: &str| {
            if config.single { config.priority.first().is_some_and(|source| source == id) }
            else { config.priority.is_empty() || config.priority.iter().any(|source| source == id) }
        };
        let quarantine: BTreeMap<_,_> = db.sources.iter()
            .filter(|c| enabled(&c.source.id))
            .flat_map(|c| &c.entries)
            .filter(|e| e.status == db::EntryStatus::Quarantined)
            .map(|e| (e.canonical_key.as_str(), e)).collect();
        let keys: BTreeSet<_> = merged.entries.keys().map(String::as_str).chain(quarantine.keys().copied()).collect();
        let list: Vec<_> = keys.into_iter().map(|k| json!([k, conflicts.contains_key(k),
            quarantine.contains_key(k), conflicts.get(k).is_some_and(|c| exceeds_percent(c)),
            merged.entries.get(k).map(|e| e.source_id.as_str())])).collect();
        let winner = merged.entries.get(&key);
        let mut candidates: Vec<_> = conflicts.get(key.as_str()).into_iter().flat_map(|c| &c.candidates)
            .filter_map(|c| db.entry(&c.entry_id)).collect();
        candidates.extend(winner);
        let aliases = db::default_alias_table();
        candidates.extend(db.sources.iter().filter(|c| enabled(&c.source.id))
            .flat_map(|c| &c.entries)
            .filter(|e| e.canonical_key == key || e.raw_name == key ||
                aliases.get(&e.canonical_key).is_some_and(|alias| alias == &key)));
        if candidates.is_empty() {
            candidates.extend(quarantine.get(key.as_str()).copied());
        }
        let mut seen = BTreeSet::new();
        let records: Vec<_> = candidates.into_iter().filter(|e| seen.insert(&e.entry_id))
            .map(entry_json).collect();
        let imports: Vec<_> = db.imports.iter().map(|item| json!({
            "id":item.id,"label":item.label,"sha256":item.sha256,
            "loaded":db.sources.iter().any(|c| c.source.id == item.id)
        })).collect();
        Ok(json!({"sources":sources,"list":list,"records":records,"imports":imports,
            "warnings":db.warnings,"winner":winner.map(|e| e.entry_id.as_str()),
            "hash":merged.merged_catalog_hash}))

    })).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn pick_db_path() -> Option<String> {
    #[cfg(windows)]
    {
        win_dialog::open_thermo_dialog()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[tauri::command]
pub async fn db_import(state: tauri::State<'_, DesktopDb>, path: String) -> Result<String, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || with_db(&state, |db| db.import(Path::new(&path))))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
pub struct Edit {
    key: String,
    name: String,
    note: String,
    phase: char,
    elements: BTreeMap<String, f64>,
    temps: [f64; 3],
    low: [f64; 7],
    high: [f64; 7],
    pressure: f64,
}
impl Edit {
    fn draft(self) -> db::SpeciesDraft {
        db::SpeciesDraft {
            canonical_key: self.key,
            raw_name: Some(self.name),
            note: self.note,
            phase: db::PhaseKind::from_char(self.phase),
            elements: self.elements,
            t_low: self.temps[0],
            t_mid: self.temps[1],
            t_high: self.temps[2],
            coeffs_low: self.low,
            coeffs_high: self.high,
            p_ref_pa: self.pressure,
            allow_quarantined: false,
        }
    }
}

#[tauri::command]
pub fn db_validate(edit: Edit) -> Result<[f64; 3], String> {
    let v = db::validate_draft(&edit.draft()).map_err(|e| e.to_string())?;
    Ok([v.dcp_r, v.dh_rt, v.ds_r])
}

#[tauri::command]
pub fn db_edit(
    state: tauri::State<'_, DesktopDb>,
    id: Option<String>,
    edit: Option<Edit>,
) -> Result<Option<Value>, String> {
    with_db(state.inner(), |db| {
        if !db.sources.iter().any(|c| c.source.id == EDITED) {
            db.sources.push(db::ParsedCatalog {
                source: db::CatalogSource::new(
                    EDITED,
                    "Local edits",
                    "Local Import",
                    false,
                    "",
                    false,
                ),
                global_temps: None,
                header_lines: vec![],
                entries: vec![],
                diagnostics: vec![],
                anomaly_counts: BTreeMap::new(),
                duplicate_exact_names: BTreeMap::new(),
                skipped_records: 0,
                quarantined_count: 0,
                parse_error_count: 0,
            });
        }
        let local = db
            .sources
            .iter_mut()
            .find(|c| c.source.id == EDITED)
            .unwrap();
        match (id, edit) {
            (Some(id), Some(values)) => {
                db::update_species(local, &id, values.draft()).map(|e| Some(entry_json(&e)))
            }
            (None, Some(values)) => {
                db::add_species(local, values.draft()).map(|e| Some(entry_json(&e)))
            }
            (Some(id), None) => db::delete_species(local, &id).map(|_| None),
            (None, None) => return Err("Select a local entry to delete".into()),
        }
        .map_err(|e| e.to_string())
    })
}

fn register(
    merged: &db::MergedCatalog,
    names: Vec<String>,
    provenance: db::CatalogProvenanceV2,
) -> Result<String, String> {
    let mut normalized = merged.clone();
    normalized.entries.clear();
    for name in &names {
        let mut entry = merged.entries.get(name).ok_or_else(|| format!("Missing species {name}"))?.clone();
        entry.elements = compatible(&entry)?;
        normalized.entries.insert(name.clone(), entry);
    }
    let subset: Vec<_> = names.iter().map(String::as_str).collect();
    let yaml = db::emit_cantera_yaml(&normalized, "gas", Some(&subset)).map_err(|e| e.to_string())?;
    let key = format!("session:{}", sha256::hex_digest(yaml.as_bytes()));
    ThermoCatalog::parse(&key, yaml.as_bytes()).map_err(|e| e.to_string())?;
    CanteraWaveGas::new(&yaml, "gas").map_err(|e| e.to_string())?;
    let dir = std::env::var_os("GASEQ_SESSION_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("gaseq-rs-{}", std::process::id())));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{}.yaml", &key[8..])), &yaml).map_err(|e| e.to_string())?;
    APPLIED
        .get_or_init(Default::default)
        .lock()
        .map_err(|e| e.to_string())?
        .insert(key.clone(), (yaml.into_bytes(), provenance, names));
    Ok(key)
}

pub fn session_yaml(key: &str) -> Option<Vec<u8>> {
    APPLIED
        .get()?
        .lock()
        .ok()?
        .get(key)
        .map(|item| item.0.clone())
}

#[tauri::command]
pub async fn db_apply(
    state: tauri::State<'_, DesktopDb>,
    config: Config,
    requested: Vec<String>,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || with_db(&state, |db| {
        let merged = db.merge(&config)?;
        let (baseline, _, _) = engine::load_catalog_raw(engine::DEFAULT_CATALOG_FILE)?;
        let mut supported = BTreeSet::new();
        for species in &baseline.catalog.species {
            if let Ok((key, entry)) = resolve(&merged, &species.raw_name) {
                if compatible(entry).is_ok() { supported.insert(key.clone()); }
            }
        }
        let mut resolved = BTreeMap::new();
        for name in &requested {
            let (key, entry) = resolve(&merged, name)?;
            compatible(entry)?;
            supported.insert(key.clone());
            resolved.insert(name, key.clone());
        }
        let names: Vec<_> = supported.into_iter().collect();
        let catalog = register(&merged, names.clone(), project_provenance(&merged))?;
        let origins: BTreeMap<_,_> = names.iter().map(|k| (k,&merged.entries[k].source_id)).collect();
        let entry_ids: BTreeMap<_,_> = names.iter().map(|k| (k,&merged.entries[k].entry_id)).collect();
        Ok(json!({"catalog":catalog,"names":names,"origins":origins,
            "merge_hash":merged.merged_catalog_hash,"resolved":resolved,"entry_ids":entry_ids}))

    })).await.map_err(|e| e.to_string())?
}


fn isolated() -> bool {
    let cfg = crate::parse_cli();
    cfg.evidence || cfg.action.as_deref().is_some_and(|action| !action.is_empty())
}

fn normalize_symbol(symbol: &str) -> Option<String> {
    let mut bytes = symbol.trim().bytes();
    let first = bytes.next()?;
    if !first.is_ascii_alphabetic() || !bytes.clone().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(std::iter::once(first.to_ascii_uppercase() as char)
        .chain(bytes.map(|c| c.to_ascii_lowercase() as char)).collect())
}

fn compatible(entry: &db::ThermoEntry) -> Result<BTreeMap<String, f64>, String> {
    let bad = |reason: &str| format!("Species {}: {reason}", entry.raw_name);
    if matches!(entry.status, db::EntryStatus::Quarantined | db::EntryStatus::ParseError) {
        return Err(bad(entry.status.as_str()));
    }
    if !entry.phase.is_gas() || entry.is_ion {
        return Err(bad("only neutral gas species are supported"));
    }
    if entry.elements.is_empty() { return Err(bad("empty composition")); }
    let mut normalized = BTreeMap::new();
    for (raw, &count) in &entry.elements {
        let symbol = normalize_symbol(raw).ok_or_else(|| bad(&format!("invalid element {raw:?}")))?;
        Element::try_from(symbol.as_str()).map_err(|_| bad(&format!("unsupported element {raw:?}")))?;
        if !count.is_finite() || count <= 0.0 || count.fract() != 0.0 {
            return Err(bad(&format!("element {raw:?} must have a finite positive integer count")));
        }
        if normalized.insert(symbol, count).is_some() {
            return Err(bad(&format!("duplicate normalized element {raw:?}")));
        }
    }
    Ok(normalized)
}

fn resolve<'a>(merged: &'a db::MergedCatalog, name: &str) -> Result<(&'a String, &'a db::ThermoEntry), String> {
    if let Some(exact) = merged.entries.get_key_value(name) { return Ok(exact); }
    for ignore_case in [false, true] {
        let matches = |other: &str| if ignore_case { other.eq_ignore_ascii_case(name) } else { other == name };
        let mut found = merged.entries.iter().filter(|(key, e)|
            matches(key) || matches(&e.canonical_key) || matches(&e.raw_name));
        if let Some(first) = found.next() {
            if found.next().is_some() { return Err(format!("Ambiguous species: {name}")); }
            return Ok(first);
        }
    }
    Err(format!("Species missing from enabled catalogs: {name}"))
}

fn project_provenance(merged: &db::MergedCatalog) -> db::CatalogProvenanceV2 {
    let mut provenance = db::CatalogProvenanceV2::from_merged(merged);
    for record in &mut provenance.species_provenance {
        if record.source_id.starts_with("import:") {
            // User-provided thermo data stays in the managed library store.
            let verification_fixture = isolated() && !merged.source_manifests.iter()
                .any(|c| c.id == record.source_id && c.license == "Burcat");
            if !verification_fixture { record.snapshot = None; }
        }
    }
    provenance
}

#[tauri::command]
pub async fn db_species(state: tauri::State<'_, DesktopDb>, config: Config) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || with_db(&state, |db| {
        let merged = db.merge(&config)?;
        let items: Vec<_> = merged.entries.iter().filter(|(_, e)| compatible(e).is_ok()).map(|(key, e)| {
            let zh = engine::species_zh(&e.raw_name);
            let zh = if zh.is_empty() { engine::species_zh(&e.canonical_key) } else { zh };
            json!({"key":key,"raw_name":e.raw_name,"canonical_key":e.canonical_key,
                "zh":zh,"source":e.source_id,"entry_id":e.entry_id})
        }).collect();
        Ok(json!({"hash":merged.merged_catalog_hash,"items":items}))
    })).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn db_remove(state: tauri::State<'_, DesktopDb>, id: String) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || with_db(&state, |db| {
        if isolated() { return Err("Verification libraries cannot be removed from the user store".into()); }
        storage::remove(&id)?;
        db.imports.retain(|record| record.id != id);
        db.sources.retain(|source| source.source.id != id);
        storage::reload(db);
        Ok(())
    })).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn db_retry_imports(state: tauri::State<'_, DesktopDb>) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || with_db(&state, |db| {
        if !isolated() { storage::reload(db); }
        Ok(())
    })).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn db_catalog_config(state: tauri::State<'_, DesktopDb>, catalog_id: String) -> Result<Value, String> {
    let (prov, names) = provenance(&catalog_id)?;
    let config = Config {
        priority: prov.priority_order.clone(), single: prov.single_source_id.is_some(),
        quarantined: prov.allow_quarantined, benchmarks: prov.per_species_override.iter()
            .filter_map(|(k, item)| Some((k.clone(), (item.source_id.clone(), item.entry_id.clone()?))))
            .collect(),
    };
    let valid = with_db(state.inner(), |db| {
        if !config.priority.iter().all(|id| db.sources.iter().any(|s| &s.source.id == id)) {
            return Ok(false);
        }
        Ok(db.merge(&config)?.merged_catalog_hash == prov.merged_catalog_hash)
    }).unwrap_or(false);
    let entries: BTreeMap<_, _> = prov.species_provenance.iter()
        .filter(|e| names.is_empty() || names.contains(&e.species_key))
        .map(|e| (&e.species_key, &e.entry_id)).collect();
    let origins: BTreeMap<_, _> = prov.species_provenance.iter()
        .filter(|e| entries.contains_key(&e.species_key))
        .map(|e| (&e.species_key, &e.source_id)).collect();
    Ok(json!({"config":valid.then_some(config),"catalog":catalog_id,"names":names,
        "merge_hash":prov.merged_catalog_hash,"entry_ids":entries,"origins":origins}))
}

#[tauri::command]
pub fn open_thermo_source() -> Result<(), String> {
    #[cfg(windows)]
    let mut command = std::process::Command::new("rundll32.exe");
    #[cfg(windows)]
    command.arg("url.dll,FileProtocolHandler");
    #[cfg(not(windows))]
    let mut command = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
    command.arg("https://respecth.elte.hu/burcat.php").spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn provenance(catalog: &str) -> Result<(db::CatalogProvenanceV2, Vec<String>), String> {
    if let Some(lock) = APPLIED.get() {
        if let Some((_, prov, names)) = lock.lock().map_err(|e| e.to_string())?.get(catalog) {
            return Ok((prov.clone(), names.clone()));
        }
    }
    let (id, label, file) = SOURCES
        .iter()
        .find(|(_, _, file)| *file == catalog)
        .or_else(|| {
            SOURCES
                .iter()
                .find(|(_, _, file)| Some(*file) == engine::catalog_file_name(catalog).ok())
        })
        .ok_or_else(|| format!("Unknown project catalog {catalog}"))?;
    let source = builtin(id, label, file)?;
    let merged = db::merge_catalogs(
        &[&source],
        &db::CatalogMode::Single {
            source_id: id.to_string(),
        },
        &db::FilterMode::IncludeCondensed {
            allow_species: vec!["C(gr)".into()],
        },
    )
    .map_err(|e| e.to_string())?;
    Ok((db::CatalogProvenanceV2::from_merged(&merged), Vec::new()))
}

pub fn restore(doc: &db::ProjectDocument, names: Vec<String>) -> Result<String, String> {
    let builtin = Database::load()?;
    let refs: Vec<_> = builtin.sources.iter().collect();
    let entries = db::restore_offline_entries(doc, &refs).map_err(|e| e.to_string())?;
    let prov = &doc.provenance;
    let filter = db::FilterMode::IncludeCondensed {
        allow_species: vec!["C(gr)".into()],
    };
    let mode = if let Some(id) = &prov.single_source_id {
        db::CatalogMode::Single {
            source_id: id.clone(),
        }
    } else {
        db::CatalogMode::Merged {
            priority_order: prov.priority_order.clone(),
            alias_table: prov.alias_table.clone(),
            per_species_override: prov.per_species_override.clone(),
            allow_quarantined: prov.allow_quarantined,
        }
    };
    if db::merge::compute_merged_catalog_hash(&mode, &filter, &entries) != prov.merged_catalog_hash
    {
        return Err("Restored catalog hash does not match the project".into());
    }
    if names.is_empty() {
        return SOURCES
            .iter()
            .find(|(id, _, _)| Some(*id) == prov.single_source_id.as_deref())
            .map(|(_, _, file)| file.to_string())
            .ok_or_else(|| "Project is missing its solver species list".into());
    }
    let merged = db::MergedCatalog {
        mode,
        filter,
        entries,
        active_entries_ordered: vec![],
        source_manifests: vec![],
        conflict_report: db::ConflictReport {
            conflicts: vec![],
            significant_count: 0,
            exact_count: 0,
            quarantined_excluded_count: 0,
            parse_error_excluded_count: 0,
            phase_or_ion_excluded_count: 0,
        },
        merged_catalog_hash: prov.merged_catalog_hash.clone(),
    };
    register(&merged, names, prov.clone())
}
