use crate::{advanced::GRAPHITE, engine, win_dialog};
use gaseq_backend_cantera::CanteraWaveGas;
use gaseq_domain::{Element, catalog::ThermoCatalog, sha256};
use gaseq_thermo_db as db;
use serde::Deserialize;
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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    priority: Vec<String>,
    single: bool,
    quarantined: bool,
    benchmarks: BTreeMap<String, (String, String)>,
}

pub struct Database {
    sources: Vec<db::ParsedCatalog>,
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
        let isolated = db::parse_nasa7_chemkin(source, &quarantine, false, 101325.0)
            .map_err(|e| e.to_string())?;
        if c3.entries.len() != 5115
            || isolated.entries.len() != 219
            || isolated
                .entries
                .iter()
                .any(|e| e.status != db::EntryStatus::Quarantined)
        {
            return Err("C3Mech clean / quarantine manifest count differs".into());
        }
        c3.entries.extend(isolated.entries);
        c3.recompute_counters();
        sources.push(c3);
        Ok(Self { sources })
    }

    fn merge(&self, cfg: &Config) -> Result<db::MergedCatalog, String> {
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
        if !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("dat"))
        {
            return Err("Select a local CHEMKIN .dat file".into());
        }
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let hash = sha256::hex_digest(&bytes);
        let id = format!("import:{}", &hash[..16]);
        if self.sources.iter().any(|c| c.source.id == id) {
            return Ok(id);
        }
        let label = path.file_name().unwrap_or_default().to_string_lossy();
        let burcat = label.to_ascii_lowercase().contains("burcat")
            || label.eq_ignore_ascii_case("therm.dat")
            || bytes
                .windows(6)
                .any(|part| part.eq_ignore_ascii_case(b"burcat"));
        let cat = db::parse_nasa7_chemkin(
            db::CatalogSource::new(&id, label, "Local Import", false, hash, false),
            &bytes,
            burcat,
            101325.0,
        )
        .map_err(|e| e.to_string())?;
        if cat.entries.is_empty() {
            return Err("No NASA-7 records in the selected file".into());
        }
        self.sources.push(cat);
        Ok(id)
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
        let quarantine: BTreeMap<_,_> = db.sources.iter()
            .filter(|c| config.priority.is_empty() || config.priority.contains(&c.source.id))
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
        if candidates.is_empty() {
            candidates.extend(winner.or_else(|| quarantine.get(key.as_str()).copied()));
        }
        let records: Vec<_> = candidates.into_iter().map(entry_json).collect();
        Ok(json!({"sources":sources,"list":list,"records":records,
            "winner":winner.map(|e| e.entry_id.as_str()),"hash":merged.merged_catalog_hash}))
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
    let subset: Vec<_> = names.iter().map(String::as_str).collect();
    let yaml = db::emit_cantera_yaml(merged, "gas", Some(&subset)).map_err(|e| e.to_string())?;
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
        let by_name = |name: &str| {
            merged.entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))
                .or_else(|| merged.entries.iter().find(|(_, e)| e.canonical_key.eq_ignore_ascii_case(name)
                    || e.raw_name.eq_ignore_ascii_case(name)))
        };
        let mut supported = BTreeSet::new();
        for name in baseline.catalog.species.iter().map(|s| &s.raw_name) {
            if let Some((key, _)) = by_name(name) {
                supported.insert(key.clone());
            }
        }
        for name in &requested {
            let (key, _) = by_name(name).ok_or_else(|| format!("Species missing from enabled catalogs: {name}"))?;
            supported.insert(key.clone());
        }
        for key in &supported {
            let entry = &merged.entries[key];
            if !entry.phase.is_gas() || entry.is_ion || entry.elements.iter()
                .any(|(e, n)| Element::try_from(e.as_str()).is_err() || *n <= 0.0 || n.fract() != 0.0) {
                return Err(format!("Species {key} is incompatible with the neutral gas solver"));
            }
        }
        let names: Vec<_> = supported.into_iter().collect();
        let catalog = register(&merged, names.clone(), db::CatalogProvenanceV2::from_merged(&merged))?;
        let origins: BTreeMap<_,_> = names.iter().map(|k| (k,&merged.entries[k].source_id)).collect();
        Ok(json!({"catalog":catalog,"names":names,"origins":origins,"merge_hash":merged.merged_catalog_hash}))
    })).await.map_err(|e| e.to_string())?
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
