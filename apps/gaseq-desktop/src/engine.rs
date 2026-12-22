use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gaseq_app::{
    project, responses, sweep,
    transfer::{self, ProductSnapshot},
};
use gaseq_backend_cantera::CanteraFactory;
use gaseq_domain::catalog::{ELEMENTS, ThermoCatalog};
use gaseq_domain::feasibility::{Feasibility, atom_column, phase_one_exact};
use gaseq_domain::phi::{PhiStatus, assess_phi};
use gaseq_domain::rational::BigRational as Q;
use gaseq_domain::sha256;
use gaseq_domain::{
    Amount, BackendFactory, Budget, Catalog, Chemistry, Eos, Error,
    ErrorKind, FeedPhase, FeedState, FeedStream, StreamRole, MixtureState, Pressure, ProblemSpec, ProductSet,
    Selection, SolveControl, SolverPolicy, SpecificVolume, Target, TargetOrigin,
    Temperature, Tolerances, TransportPolicy, Unit, Value,
};
use gaseq_shell::project_json;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};

pub const DEFAULT_CATALOG_FILE: &str = "nasa22_gas_he.yaml";
pub const B05_CEA_EXPECTED_SHA256: &str =
    "9f42df4f1d5d76cd54592092b38eb85abdf11ff291a2a6fd4ead4b7271e2c27a";

pub const DEFAULT_POLICY: SolverPolicy = SolverPolicy {
    relative_tolerance: 1e-9,
    max_steps: 50_000,
    max_iterations: 100,
};

const DEFAULT_TOLERANCES: Tolerances = Tolerances {
    inventory: 1e-8,
    targets: 1e-7,
};

pub const DEFAULT_BUDGET: Budget = Budget {
    max_evaluations: 100_000,
    max_milliseconds: 120_000,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeciesDto {
    pub id: String,
    pub raw_name: String,
    pub zh: String,
    pub molecular_weight: f64,
    pub atoms: BTreeMap<String, u32>,
    pub ranges: Vec<f64>,
    pub single_range: bool,
    pub source_note: String,
    pub reference_pressure_pa: f64,
    pub coefficients: Vec<Vec<f64>>,
    pub role_default: String,
    pub has_reviewed_structure: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogDto {
    pub id: String,
    pub file_name: String,
    pub catalog_hash: String,
    pub source_hash: String,
    pub species_count: usize,
    pub bounds_k: [f64; 2],
    pub species: Vec<SpeciesDto>,
    pub read_only: bool,
    pub layer: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct B05RefInfoDto {
    pub file_name: String,
    pub sha256: String,
    pub sha256_verified: bool,
    pub t_k: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedItemDto {
    pub raw_name: String,
    pub mol: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProductItemDto {
    pub raw_name: String,
    pub mole_fraction: f64,
    pub mass_fraction: f64,
    pub mol: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolveRequest {
    pub request_id: u64,
    pub revision: u64,
    pub catalog_id: String,
    pub mode: String, // "TP", "HP", "UV", "SP", "SV"
    pub frozen: bool,
    pub t1_k: f64,
    pub p1_pa: f64,
    pub target_t2_k: Option<f64>,
    pub target_p2_pa: Option<f64>,
    pub target_v_ratio: Option<f64>,
    pub target_cr: Option<f64>,
    pub feed: Vec<FeedItemDto>,
    #[serde(default)]
    pub disabled_products: Vec<String>,
    #[serde(default)]
    pub skip_responses: bool,
    #[serde(default)]
    pub is_stress_tick: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThermoStateDto {
    pub t_k: f64,
    pub p_pa: f64,
    pub rho_kg_m3: f64,
    pub v_m3_kg: f64,
    pub h_kj_kg: f64,
    pub u_kj_kg: f64,
    pub s_kj_kg_k: f64,
    pub mw_kg_kmol: f64,
    pub cp_kj_kg_k: f64,
    pub cv_kj_kg_k: f64,
    pub cp_cv: f64,
    pub gamma_s: f64,
    pub a_frz_m_s: f64,
    pub a_eq_m_s: f64,
    pub total_mol: f64,
    pub volume_m3: f64,
    pub cp_method: String,
    pub gamma_s_method: String,
    pub a_method: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ElementBalanceDto {
    pub element: String,
    pub in_kmol: f64,
    pub out_kmol: f64,
    pub residual_kmol: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResidualItemDto {
    pub name: String,
    pub value: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstGammaCompareDto {
    pub gamma1: f64,
    pub t2_const_gamma_k: f64,
    pub p2_const_gamma_pa: f64,
    pub dt_diff_k: f64,
    pub dp_rel_pct: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FarkasDto {
    pub provenance: String,
    pub inventory_dot: String,
    pub y_vector: Vec<(String, String)>,
    pub non_zero_column_count: usize,
    pub total_columns: usize,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhiDto {
    pub status: String,
    pub value: Option<f64>,
    pub suggestions: Vec<String>,
    pub can_set_phi: bool,
    /// Φ using the `q`-sign suggested roles while the domain still needs role confirmation.
    #[serde(default)]
    pub preview_value: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolveResponse {
    pub ok: bool,
    pub request_id: u64,
    pub revision: u64,
    pub error_kind: Option<String>,
    pub status_label: String,
    pub source_label: String,
    pub method_label: String,
    pub backend_version: String,
    pub backend_commit: String,
    pub solver_path: String,
    pub mode: String,
    pub frozen: bool,
    pub is_live_cantera: bool,
    pub can_transfer_r_from_p: bool,
    pub message: String,
    pub elapsed_ms: f64,
    pub catalog_id: String,
    pub catalog_hash: String,
    pub input_hash: String,
    pub phi: PhiDto,
    pub initial: Option<ThermoStateDto>,
    pub final_state: Option<ThermoStateDto>,
    pub products: Vec<ProductItemDto>,
    pub target_residuals: Vec<ResidualItemDto>,
    pub element_balances: Vec<ElementBalanceDto>,
    pub stability: String,
    pub checks: Vec<String>,
    pub attempts: Vec<String>,
    pub target_cr: Option<f64>,
    pub target_v_ratio: Option<f64>,
    pub p_ratio: Option<f64>,
    pub vp_vr: Option<f64>,
    pub np_nr: Option<f64>,
    pub delta_t_k: Option<f64>,
    pub const_gamma_compare: Option<ConstGammaCompareDto>,
    pub farkas: Option<FarkasDto>,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransferResultDto {
    pub ok: bool,
    pub revision: u64,
    pub catalog_id: String,
    pub catalog_hash: String,
    pub t1_k: f64,
    pub p1_pa: f64,
    pub feed: Vec<FeedItemDto>,
    pub species_count: usize,
    pub trace_count: usize,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepRequest {
    pub run_id: u64,
    pub revision: u64,
    pub catalog_id: String,
    pub mode: String,
    pub frozen: bool,
    pub t1_k: f64,
    pub p1_pa: f64,
    pub target_t2_k: Option<f64>,
    pub target_p2_pa: Option<f64>,
    pub target_v_ratio: Option<f64>,
    pub target_cr: Option<f64>,
    pub feed: Vec<FeedItemDto>,
    #[serde(default)]
    pub disabled_products: Vec<String>,
    pub axis: String, // "T", "P", "Phi", "Amount"
    pub axis_species: Option<String>,
    pub start_si: f64,
    pub end_si: f64,
    pub axis_unit: String,
    pub count: usize,
    pub spacing: String, // "linear", "log"
    pub track_species: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepPointDto {
    pub index: usize,
    pub input_si: f64,
    pub ok: bool,
    pub t_k: Option<f64>,
    pub p_pa: Option<f64>,
    pub track_x: Option<f64>,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SweepResultDto {
    pub ok: bool,
    pub run_id: u64,
    pub revision: u64,
    pub cancelled: bool,
    pub axis: String,
    pub axis_label: String,
    pub axis_unit: String,
    pub track_species: String,
    pub spacing: String,
    pub backend_version: String,
    pub catalog_hash: String,
    pub input_hash: String,
    pub wall_ms: f64,
    pub requested: usize,
    pub started: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub workers: usize,
    pub max_in_flight: usize,
    pub message: String,
    pub points: Vec<SweepPointDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectOpenDto {
    pub ok: bool,
    pub path: String,
    pub read_only: bool,
    pub error_kind: Option<String>,
    pub message: String,
    pub schema_version: Option<String>,
    pub catalog_hash: Option<String>,
    pub revision: Option<u64>,
    pub mode: Option<String>,
    pub frozen: Option<bool>,
    pub t1_k: Option<f64>,
    pub p1_pa: Option<f64>,
    pub target_t2_k: Option<f64>,
    pub target_p2_pa: Option<f64>,
    pub target_v_ratio: Option<f64>,
    pub target_cr: Option<f64>,
    pub feed: Vec<FeedItemDto>,
    pub disabled_products: Vec<String>,
    pub display_units: Option<J>,
    pub has_snapshot: bool,
    pub active_catalog: Option<String>,
    pub advanced: J,
    pub legacy_document: Option<String>,
}

#[derive(Default)]
pub struct ActiveSessionState {
    pub latest_request_id: u64,
    pub latest_revision: u64,
    pub last_spec: Option<ProblemSpec>,
    pub last_snapshot: Option<ProductSnapshot>,
    pub last_catalog_id: Option<String>,
    pub last_catalog_hash: Option<String>,
    pub active_solve_cancel: Option<Arc<AtomicBool>>,
    pub active_sweep_cancel: Option<Arc<sweep::Cancellation>>,
    pub active_sweep_id: u64,
}

pub struct Engine {
    pub session: Mutex<ActiveSessionState>,
    pub backend_version: String,
    pub backend_commit: String,
}

impl Engine {
    pub fn new() -> Result<Self, String> {
        let id = CanteraFactory.identity().map_err(|e| e.to_string())?;
        Ok(Self {
            session: Mutex::new(ActiveSessionState::default()),
            backend_version: id.version,
            backend_commit: id.git_commit,
        })
    }
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(repo_root)
}

pub fn catalog_file_name(catalog_id: &str) -> Result<&'static str, String> {
    match catalog_id {
        "nasa22_gas_he.yaml" | "nasa22" | "nasa22_gas_he" => Ok("nasa22_gas_he.yaml"),
        "nasa21_gas.yaml" | "nasa21" | "nasa21_gas" => Ok("nasa21_gas.yaml"),
        crate::advanced::GRAPHITE => Ok(crate::advanced::GRAPHITE),
        other => Err(format!("Unsupported read-only catalog: {other}")),
    }
}

pub fn catalog_path(catalog_id: &str) -> Result<PathBuf, String> {
    let file = catalog_file_name(catalog_id)?;
    let exe = exe_dir();
    let roots = Some(exe.clone())
        .into_iter()
        .chain(exe.parent().map(Path::to_path_buf))
        .chain(std::env::current_dir().ok())
        .chain([repo_root()]);
    let mut searched = Vec::new();
    for root in roots {
        let path = root.join("data").join("catalogs").join(file);
        if path.is_file() {
            return Ok(path);
        }
        searched.push(path.display().to_string());
    }
    Err(format!("Catalog '{file}' not found. Searched: {}", searched.join(", ")))
}

pub(crate) fn species_zh(raw_name: &str) -> &'static str {
    match raw_name {
        "H2" => "氢气",
        "O2" => "氧气",
        "H" => "氢原子",
        "O" => "氧原子",
        "OH" => "羟基",
        "H2O" => "水",
        "HO2" => "过氧自由基",
        "H2O2" => "过氧化氢",
        "CO" => "一氧化碳",
        "CO2" => "二氧化碳",
        "CH4" => "甲烷",
        "CH3" => "甲基",
        "C" => "碳",
        "C2H4" => "乙烯",
        "C2H2,acetylene" => "乙炔",
        "N2" => "氮气",
        "NO" => "一氧化氮",
        "NO2" => "二氧化氮",
        "N" => "氮原子",
        "NH3" => "氨",
        "Ar" => "氩",
        "He" => "氦",
        _ => "",
    }
}

fn species_default_role(raw_name: &str) -> &'static str {
    match raw_name {
        "CH4" | "H2" | "CO" | "NH3" | "C2H4" | "C2H2,acetylene" => "Fuel",
        "O2" => "Oxidizer",
        "N2" | "Ar" | "He" | "CO2" | "H2O" => "Diluent",
        _ => "Species",
    }
}

pub fn has_reviewed_structure(raw_name: &str) -> bool {
    matches!(
        raw_name,
        "CH4" | "O2" | "N2" | "H2" | "H2O" | "CO" | "CO2" | "NH3" | "Ar" | "He"
    )
}

fn parse_species_notes(yaml_bytes: &[u8]) -> BTreeMap<String, String> {
    let mut notes = BTreeMap::new();
    let text = String::from_utf8_lossy(yaml_bytes);
    let mut current_name: Option<String> = None;
    let mut in_species = false;
    for line in text.lines() {
        if line.starts_with("species:") {
            in_species = true;
            continue;
        }
        if !in_species {
            continue;
        }
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("- name: ") {
            current_name = Some(rest.trim_matches(|c| c == '\'' || c == '"').to_string());
        } else if let Some(rest) = trimmed.strip_prefix("note: ") {
            if let Some(name) = current_name.as_ref() {
                notes
                    .entry(name.clone())
                    .or_insert_with(|| rest.trim_matches(|c| c == '\'' || c == '"').to_string());
            }
        }
    }
    notes
}

pub fn load_catalog_raw(catalog_id: &str) -> Result<(ThermoCatalog, Vec<u8>, String), String> {
    if let Some(bytes) = crate::database::session_yaml(catalog_id) {
        let tc = ThermoCatalog::parse(catalog_id, &bytes).map_err(|e| e.to_string())?;
        return Ok((tc, bytes, catalog_id.to_string()));
    }
    let file_name = catalog_file_name(catalog_id)?;
    let path = catalog_path(file_name)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let cat = if file_name == crate::advanced::GRAPHITE { ThermoCatalog::parse_graphite_catalog(file_name, &bytes).map(|(gas, _)| gas) } else { ThermoCatalog::parse(file_name, &bytes) }.map_err(|e| e.to_string())?;
    Ok((cat, bytes, file_name.to_string()))
}

pub fn load_catalog_dto(catalog_id: &str) -> Result<CatalogDto, String> {
    let (tc, bytes, file_name) = load_catalog_raw(catalog_id)?;
    let notes = parse_species_notes(&bytes);
    let species = tc
        .catalog
        .species
        .iter()
        .map(|s| {
            let ranges: Vec<f64> = s.ranges.iter().map(|t| t.si()).collect();
            let single_range = ranges.len() == 2;
            let coeffs: Vec<Vec<f64>> = s.coefficients.chunks(7).map(|c| c.to_vec()).collect();
            let atoms: BTreeMap<String, u32> = s
                .atoms
                .iter()
                .map(|(k, v)| (format!("{k:?}"), *v))
                .collect();
            let source_note = notes
                .get(&s.raw_name)
                .cloned()
                .unwrap_or_else(|| "NASA-7".to_string());
            SpeciesDto {
                id: s.id.clone(),
                raw_name: s.raw_name.clone(),
                zh: species_zh(&s.raw_name).to_string(),
                molecular_weight: s.molecular_weight.si(),
                atoms,
                ranges,
                single_range,
                source_note,
                reference_pressure_pa: s.reference_pressure.si(),
                coefficients: coeffs,
                role_default: species_default_role(&s.raw_name).to_string(),
                has_reviewed_structure: has_reviewed_structure(&s.raw_name),
            }
        })
        .collect();
    Ok(CatalogDto {
        id: tc.catalog.id,
        file_name: file_name.to_string(),
        catalog_hash: tc.catalog.hash,
        source_hash: tc.source_hash,
        species_count: tc.catalog.species.len(),
        bounds_k: [tc.catalog.bounds.0.si(), tc.catalog.bounds.1.si()],
        species,
        read_only: true,
        layer: if catalog_id.starts_with("session:") { "Merged".into() } else { "Layer 0 · Read only".into() },
    })
}

pub fn load_b05_ref_info() -> Option<B05RefInfoDto> {
    let path = repo_root().join("evidence/w2/cea_ref/raw_out/B05_CH4_air_phi1p0_1bar_HP.out");
    let bytes = std::fs::read(&path).ok()?;
    let hash = sha256::hex_digest(&bytes);
    Some(B05RefInfoDto {
        file_name: "B05_CH4_air_phi1p0_1bar_HP.out".to_string(),
        sha256_verified: hash == B05_CEA_EXPECTED_SHA256,
        sha256: hash,
        t_k: 2224.78,
    })
}

pub fn build_feed_state(
    tc: &ThermoCatalog,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
) -> Result<FeedState, Error> {
    if !t1_k.is_finite() || t1_k <= 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Initial temperature T1 must be finite and > 0 K",
        ));
    }
    if !p1_pa.is_finite() || p1_pa <= 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Initial pressure P1 must be finite and > 0 Pa",
        ));
    }
    let mut amounts = BTreeMap::new();
    for item in feed {
        if !item.mol.is_finite() || item.mol < 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!("Invalid mole amount for {}", item.raw_name),
            ));
        }
        if item.mol == 0.0 {
            continue;
        }
        let sp = tc
            .catalog
            .species
            .iter()
            .find(|s| s.raw_name == item.raw_name || s.id == item.raw_name)
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::DataMismatch,
                    format!("Species '{}' not found in {}", item.raw_name, tc.catalog.id),
                )
            })?;
        let kmol = Unit::Mole.to_si(item.mol)?;
        let prev = amounts.get(&sp.id).map(|a: &Amount| a.si()).unwrap_or(0.0);
        amounts.insert(sp.id.clone(), Amount::new(prev + kmol)?);
    }
    if amounts.is_empty() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Feed must contain at least one species with amount > 0 mol",
        ));
    }
    Ok(FeedState {
        temperature: Temperature::new(t1_k)?,
        pressure: Pressure::new(p1_pa)?,
        phases: vec![FeedPhase {
            phase_id: tc.phase_id.clone(),
            amounts,
        }],
        streams: Vec::new(),
        initial_velocity: None,
    })
}

// ---------------------------------------------------------------------------
// Equivalence ratio (Φ): role inspection, multi-fuel scaling and friendly errors
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PhiRole {
    Fuel,
    Oxidizer,
    Diluent,
}

impl PhiRole {
    fn name(self) -> &'static str {
        match self {
            PhiRole::Fuel => "Fuel",
            PhiRole::Oxidizer => "Oxidizer",
            PhiRole::Diluent => "Diluent",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "fuel" | "燃料" => Some(PhiRole::Fuel),
            "oxidizer" | "oxidiser" | "oxidant" | "氧化剂" => Some(PhiRole::Oxidizer),
            "diluent" | "inert" | "稀释气" => Some(PhiRole::Diluent),
            _ => None,
        }
    }
    fn stream_role(self) -> StreamRole {
        match self {
            PhiRole::Fuel => StreamRole::Fuel,
            PhiRole::Oxidizer => StreamRole::Oxidizer,
            PhiRole::Diluent => StreamRole::Diluent,
        }
    }
    /// `q > 0` fuel, `q < 0` oxidizer, `q == 0` diluent.
    fn suggested(q: f64) -> Self {
        if q > 0.0 {
            PhiRole::Fuel
        } else if q < 0.0 {
            PhiRole::Oxidizer
        } else {
            PhiRole::Diluent
        }
    }
}

/// Machine-readable code plus Chinese and English text for one Φ problem or hint.
#[derive(Clone, Debug)]
struct PhiNote {
    code: &'static str,
    zh: String,
    en: String,
}

impl PhiNote {
    fn new(code: &'static str, zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self { code, zh: zh.into(), en: en.into() }
    }
    fn message(&self) -> String {
        format!("[{}] {} / {}", self.code, self.zh, self.en)
    }
}

fn phi_error(code: &'static str, zh: impl Into<String>, en: impl Into<String>) -> String {
    PhiNote::new(code, zh, en).message()
}

/// Wraps a domain error so users never see a raw `InvalidInput: ...` string.
fn wrap_phi_domain_error(e: &Error) -> String {
    let (code, zh, en) = match e.kind {
        ErrorKind::InvalidInput => (
            "PHI_INVALID_INPUT",
            "输入无效，请检查 T1、P1 以及各反应物的用量",
            "Invalid input - please check T1, P1 and the reactant amounts",
        ),
        ErrorKind::DataMismatch => (
            "PHI_SPECIES_MISMATCH",
            "反应物与当前热力学库不匹配，请确认物种存在于活动库中",
            "A reactant does not match the active thermo library - make sure every species exists in it",
        ),
        _ => (
            "PHI_CALC_FAILED",
            "Φ 计算失败",
            "The equivalence-ratio calculation failed",
        ),
    };
    format!("[{code}] {zh} / {en} ({})", e.message)
}

fn wrap_phi_string_error(text: &str) -> String {
    phi_error(
        "PHI_CATALOG",
        "无法加载当前热力学目录",
        format!("The active thermo catalog could not be loaded ({text})"),
    )
}

#[derive(Clone, Debug)]
struct PhiReactant {
    raw_name: String,
    species_id: String,
    mol: f64,
    kmol: f64,
    q: f64,
    suggested: PhiRole,
    role: PhiRole,
}

fn lookup_role(
    roles: Option<&BTreeMap<String, String>>,
    raw_name: &str,
    species_raw: &str,
    species_id: &str,
) -> Result<Option<PhiRole>, String> {
    let Some(map) = roles else { return Ok(None) };
    let Some(text) = map
        .get(raw_name)
        .or_else(|| map.get(species_raw))
        .or_else(|| map.get(species_id))
    else {
        return Ok(None);
    };
    PhiRole::parse(text).map(Some).ok_or_else(|| {
        phi_error(
            "PHI_ROLE_INVALID",
            format!("反应物 {raw_name} 的角色“{text}”无效，应为 Fuel（燃料）、Oxidizer（氧化剂）或 Diluent（稀释气）"),
            format!("Invalid role \"{text}\" for {raw_name}; use Fuel, Oxidizer or Diluent"),
        )
    })
}

/// One entry per distinct reactant species (feed order); amounts come from `state`.
fn phi_reactants(
    catalog: &Catalog,
    state: &FeedState,
    feed: &[FeedItemDto],
    roles: Option<&BTreeMap<String, String>>,
) -> Result<Vec<PhiReactant>, String> {
    let mut out: Vec<PhiReactant> = Vec::new();
    for item in feed {
        if !(item.mol > 0.0) {
            continue;
        }
        let sp = catalog
            .species
            .iter()
            .find(|s| s.raw_name == item.raw_name || s.id == item.raw_name)
            .ok_or_else(|| {
                phi_error(
                    "PHI_SPECIES_MISSING",
                    format!("当前热力学库中找不到反应物 {}", item.raw_name),
                    format!("Reactant {} is not present in the active thermo library", item.raw_name),
                )
            })?;
        if out.iter().any(|r| r.species_id == sp.id) {
            continue;
        }
        let kmol = state
            .phases
            .iter()
            .find_map(|p| p.amounts.get(&sp.id))
            .map(|a| a.si())
            .unwrap_or(0.0);
        let q = gaseq_domain::phi::oxidation_equivalent(sp);
        let suggested = PhiRole::suggested(q);
        let role = lookup_role(roles, &item.raw_name, &sp.raw_name, &sp.id)?.unwrap_or(suggested);
        out.push(PhiReactant {
            raw_name: item.raw_name.clone(),
            species_id: sp.id.clone(),
            mol: Unit::Mole.from_si(kmol),
            kmol,
            q,
            suggested,
            role,
        });
    }
    Ok(out)
}

fn phi_streams(reactants: &[PhiReactant]) -> Vec<FeedStream> {
    [PhiRole::Fuel, PhiRole::Oxidizer, PhiRole::Diluent]
        .into_iter()
        .filter_map(|role| {
            let mut amounts = BTreeMap::new();
            for r in reactants.iter().filter(|r| r.role == role && r.kmol > 0.0) {
                if let Ok(a) = Amount::new(r.kmol) {
                    amounts.insert(r.species_id.clone(), a);
                }
            }
            (!amounts.is_empty()).then(|| FeedStream {
                stream_id: role.name().to_string(),
                role: role.stream_role(),
                amounts,
                source: "role confirmation (UI)".to_string(),
                confirmed: true,
            })
        })
        .collect()
}

fn phi_state_with_roles(state: &FeedState, reactants: &[PhiReactant]) -> FeedState {
    let mut s = state.clone();
    s.streams = phi_streams(reactants);
    s
}

fn net_q(reactants: &[PhiReactant], role: PhiRole) -> (usize, f64, f64) {
    let mut n = 0;
    let (mut net, mut abs) = (0.0, 0.0);
    for r in reactants.iter().filter(|r| r.role == role && r.kmol > 0.0) {
        n += 1;
        net += r.q * r.kmol;
        abs += (r.q * r.kmol).abs();
    }
    (n, net, abs)
}

fn names_of(reactants: &[PhiReactant], role: PhiRole) -> String {
    reactants
        .iter()
        .filter(|r| r.role == role && r.kmol > 0.0)
        .map(|r| r.raw_name.split(',').next().unwrap_or(&r.raw_name).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Role sanity check that explains exactly which assignment prevents a finite positive Φ.
fn phi_role_problem(reactants: &[PhiReactant]) -> Option<PhiNote> {
    let tol = 1e-12;
    let (nf, qf, af) = net_q(reactants, PhiRole::Fuel);
    let (no, qo, ao) = net_q(reactants, PhiRole::Oxidizer);
    let (nd, qd, ad) = net_q(reactants, PhiRole::Diluent);
    if nd > 0 && qd.abs() > tol * ad.max(1e-300) {
        let list = names_of(reactants, PhiRole::Diluent);
        return Some(PhiNote::new(
            "PHI_DILUENT_REACTIVE",
            format!("稀释气（{list}）的 q 合计必须为 0；含 q≠0 的组分请改设为燃料或氧化剂"),
            format!("Diluent species ({list}) must net to q = 0; assign species with q != 0 as Fuel or Oxidizer"),
        ));
    }
    if nf == 0 {
        return Some(PhiNote::new(
            "PHI_NO_FUEL",
            "没有燃料：请至少把一个 q>0 的反应物（如 CH4、H2、C4H10）设为燃料",
            "No fuel: assign at least one reactant with q > 0 (e.g. CH4, H2, C4H10) as Fuel",
        ));
    }
    if no == 0 {
        return Some(PhiNote::new(
            "PHI_NO_OXIDIZER",
            "没有氧化剂：请至少把一个 q<0 的反应物（如 O2、N2O）设为氧化剂，否则 Φ 无定义",
            "No oxidizer: assign at least one reactant with q < 0 (e.g. O2, N2O) as Oxidizer, otherwise Φ is undefined",
        ));
    }
    if qf <= tol * af.max(1e-300) {
        let list = names_of(reactants, PhiRole::Fuel);
        return Some(PhiNote::new(
            "PHI_FUEL_ROLE_MISMATCH",
            format!("燃料（{list}）的 q 合计 ≤ 0，不是还原性物流，请检查角色"),
            format!("The fuel group ({list}) has net q <= 0, so it is not reducing - check the roles"),
        ));
    }
    if qo >= -tol * ao.max(1e-300) {
        let list = names_of(reactants, PhiRole::Oxidizer);
        return Some(PhiNote::new(
            "PHI_OXIDIZER_ROLE_MISMATCH",
            format!("氧化剂（{list}）的 q 合计 ≥ 0，不是氧化性物流，请检查角色"),
            format!("The oxidizer group ({list}) has net q >= 0, so it is not oxidizing - check the roles"),
        ));
    }
    None
}

fn phi_assess_roles(
    catalog: &Catalog,
    state: &FeedState,
    reactants: &[PhiReactant],
) -> Result<gaseq_domain::phi::PhiAssessment, String> {
    assess_phi(catalog, &phi_state_with_roles(state, reactants))
        .map_err(|e| wrap_phi_domain_error(&e))
}

fn feed_from_state(catalog: &Catalog, state: &FeedState) -> Vec<FeedItemDto> {
    let mut out = Vec::new();
    for phase in &state.phases {
        for (id, amount) in &phase.amounts {
            if let Some(sp) = catalog.species.iter().find(|s| &s.id == id) {
                out.push(FeedItemDto {
                    raw_name: sp.raw_name.clone(),
                    mol: Unit::Mole.from_si(amount.si()),
                });
            }
        }
    }
    out
}

/// Φ obtained when every reactant takes its `q`-sign suggested role.
fn suggested_phi_preview(catalog: &Catalog, state: &FeedState) -> Option<f64> {
    let feed = feed_from_state(catalog, state);
    let reactants = phi_reactants(catalog, state, &feed, None).ok()?;
    if phi_role_problem(&reactants).is_some() {
        return None;
    }
    phi_assess_roles(catalog, state, &reactants)
        .ok()?
        .value()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn phi_dto(catalog: &Catalog, feed_state: &FeedState) -> PhiDto {
    match assess_phi(catalog, feed_state) {
        Ok(a) => {
            let usable = matches!(a.status(), PhiStatus::Auto | PhiStatus::Confirmed)
                && a.value().is_some_and(|v| v.is_finite() && v > 0.0);
            let preview = (matches!(a.status(), PhiStatus::NeedsConfirmation))
                .then(|| suggested_phi_preview(catalog, feed_state))
                .flatten();
            PhiDto {
                status: format!("{:?}", a.status()),
                value: a.value(),
                suggestions: a.suggestions().to_vec(),
                can_set_phi: usable || preview.is_some(),
                preview_value: preview,
            }
        }
        Err(e) => PhiDto {
            status: "Error".to_string(),
            value: None,
            suggestions: vec![wrap_phi_domain_error(&e)],
            can_set_phi: false,
            preview_value: None,
        },
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhiReactantDto {
    pub raw_name: String,
    pub mol: f64,
    pub q: f64,
    pub suggested_role: String,
    pub role: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhiInspectDto {
    pub reactants: Vec<PhiReactantDto>,
    pub current_phi: Option<f64>,
    pub status: String,
    pub code: String,
    pub guidance_zh: String,
    pub guidance_en: String,
    pub guidance: String,
}

fn parse_scale_target(scale_target: Option<&str>) -> Result<bool, String> {
    match scale_target.map(|s| s.trim().to_ascii_lowercase()) {
        None => Ok(false),
        Some(s) if s.is_empty() || s == "fuel" => Ok(false),
        Some(s) if s == "oxidizer" || s == "oxidiser" => Ok(true),
        Some(other) => Err(phi_error(
            "PHI_SCALE_TARGET_INVALID",
            format!("缩放目标“{other}”无效，应为 fuel（缩放燃料）或 oxidizer（缩放氧化剂与稀释气）"),
            format!("Invalid scale target \"{other}\"; use \"fuel\" or \"oxidizer\""),
        )),
    }
}

/// Command backend: classify every reactant by its oxidation equivalent `q`, apply the
/// confirmed `roles` (if any) and report the exact current Φ with localized guidance.
pub fn phi_inspect_compute(
    catalog_id: &str,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
    roles: Option<BTreeMap<String, String>>,
) -> Result<PhiInspectDto, String> {
    let (tc, _, _) = load_catalog_raw(catalog_id).map_err(|e| wrap_phi_string_error(&e))?;
    phi_inspect_with(&tc, t1_k, p1_pa, feed, roles)
}

pub fn phi_inspect_with(
    tc: &ThermoCatalog,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
    roles: Option<BTreeMap<String, String>>,
) -> Result<PhiInspectDto, String> {
    let state = build_feed_state(tc, t1_k, p1_pa, feed).map_err(|e| wrap_phi_domain_error(&e))?;
    let reactants = phi_reactants(&tc.catalog, &state, feed, roles.as_ref())?;
    let confirmed = roles.is_some();
    let problem = phi_role_problem(&reactants);
    let (value, status) = match &problem {
        Some(_) => (None, "Undefined".to_string()),
        None => {
            let a = phi_assess_roles(&tc.catalog, &state, &reactants)?;
            let status = if confirmed {
                "Confirmed".to_string()
            } else {
                // Without confirmed roles, report what the domain would decide on its own.
                let domain = assess_phi(&tc.catalog, &state).map_err(|e| wrap_phi_domain_error(&e))?;
                format!("{:?}", domain.status())
            };
            (a.value().filter(|v| v.is_finite() && *v > 0.0), status)
        }
    };
    let note = match (&problem, value) {
        (Some(p), _) => p.clone(),
        (None, Some(v)) => {
            let (_, qf, _) = net_q(&reactants, PhiRole::Fuel);
            let (_, qo, _) = net_q(&reactants, PhiRole::Oxidizer);
            let hint_zh = if confirmed || status == "Auto" {
                "可在下方设定目标 Φ。"
            } else {
                "角色由 q 的正负自动建议，请确认或调整后再设定目标 Φ。"
            };
            let hint_en = if confirmed || status == "Auto" {
                "Set a target Φ below."
            } else {
                "Roles are suggested from the sign of q - confirm or adjust them, then set a target Φ."
            };
            PhiNote::new(
                "PHI_OK",
                format!("当前 Φ = {v:.4}（燃料 q 合计 {:.4}，氧化剂 q 合计 {:.4}）。{hint_zh}", qf, -qo),
                format!("Current Φ = {v:.4} (fuel q total {:.4}, oxidizer q total {:.4}). {hint_en}", qf, -qo),
            )
        }
        (None, None) => PhiNote::new(
            "PHI_UNDEFINED",
            "当前角色分配无法得到有限的正 Φ，请检查各反应物的角色与用量",
            "The current role assignment does not give a finite positive Φ - check the roles and amounts",
        ),
    };
    Ok(PhiInspectDto {
        reactants: reactants
            .iter()
            .map(|r| PhiReactantDto {
                raw_name: r.raw_name.clone(),
                mol: r.mol,
                q: r.q,
                suggested_role: r.suggested.name().to_string(),
                role: r.role.name().to_string(),
            })
            .collect(),
        current_phi: value,
        status,
        code: note.code.to_string(),
        guidance: format!("{} / {}", note.zh, note.en),
        guidance_zh: note.zh,
        guidance_en: note.en,
    })
}

fn scale_phi_streams(
    streams: &[FeedStream],
    scale_oxidizer_side: bool,
    factor: f64,
) -> Result<Vec<FeedStream>, String> {
    let mut out = streams.to_vec();
    for stream in &mut out {
        let selected = if scale_oxidizer_side {
            matches!(stream.role, StreamRole::Oxidizer | StreamRole::Diluent)
        } else {
            matches!(stream.role, StreamRole::Fuel)
        };
        if !selected {
            continue;
        }
        for amount in stream.amounts.values_mut() {
            let before = amount.si();
            let after = before * factor;
            if !after.is_finite() || (before > 0.0 && after <= 0.0) {
                return Err(phi_error(
                    "PHI_SCALE_UNREPRESENTABLE",
                    "目标 Φ 与当前 Φ 相差过大，缩放后的用量无法表示",
                    "The target Φ is too far from the current Φ; the scaled amounts are not representable",
                ));
            }
            *amount = Amount::new(after).map_err(|e| wrap_phi_domain_error(&e))?;
        }
    }
    Ok(out)
}

pub fn compute_set_phi(
    catalog_id: &str,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
    target_phi: f64,
    roles: Option<BTreeMap<String, String>>,
    scale_target: Option<String>,
) -> Result<(Vec<FeedItemDto>, PhiDto), String> {
    if !target_phi.is_finite() || target_phi <= 0.0 || target_phi > 100.0 {
        return Err(phi_target_error());
    }
    let (tc, _, _) = load_catalog_raw(catalog_id).map_err(|e| wrap_phi_string_error(&e))?;
    compute_set_phi_with(&tc, t1_k, p1_pa, feed, target_phi, roles, scale_target)
}

fn phi_target_error() -> String {
    phi_error(
        "PHI_TARGET_RANGE",
        "目标 Φ 必须是 (0, 100] 内的有限数",
        "Target Φ must be a finite number in (0, 100]",
    )
}

pub fn compute_set_phi_with(
    tc: &ThermoCatalog,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
    target_phi: f64,
    roles: Option<BTreeMap<String, String>>,
    scale_target: Option<String>,
) -> Result<(Vec<FeedItemDto>, PhiDto), String> {
    if !target_phi.is_finite() || target_phi <= 0.0 || target_phi > 100.0 {
        return Err(phi_target_error());
    }
    let scale_oxidizer = parse_scale_target(scale_target.as_deref())?;
    let state = build_feed_state(tc, t1_k, p1_pa, feed).map_err(|e| wrap_phi_domain_error(&e))?;
    let reactants = phi_reactants(&tc.catalog, &state, feed, roles.as_ref())?;
    if let Some(problem) = phi_role_problem(&reactants) {
        return Err(problem.message());
    }
    // Without explicit roles an unambiguous feed keeps the classic automatic assessment.
    let auto_used;
    let auto = if roles.is_none() {
        assess_phi(&tc.catalog, &state)
            .ok()
            .filter(|a| matches!(a.status(), PhiStatus::Auto) && a.value().is_some())
    } else {
        None
    };
    auto_used = auto.is_some();
    let assessment = match auto {
        Some(a) => a,
        None => phi_assess_roles(&tc.catalog, &state, &reactants)?,
    };
    let current = assessment
        .value()
        .filter(|v| v.is_finite() && *v > 0.0)
        .ok_or_else(|| {
            phi_error(
                "PHI_UNDEFINED",
                "当前角色分配无法得到有限的正 Φ，请检查各反应物的角色与用量",
                "The current role assignment does not give a finite positive Φ - check the roles and amounts",
            )
        })?;
    let scaled: Vec<FeedStream> = if scale_oxidizer {
        scale_phi_streams(assessment.streams(), true, current / target_phi)?
    } else {
        assessment.set_phi(target_phi).map_err(|_| {
            phi_error(
                "PHI_SCALE_UNREPRESENTABLE",
                "目标 Φ 与当前 Φ 相差过大，缩放后的燃料用量无法表示",
                "The target Φ is too far from the current Φ; the scaled fuel amounts are not representable",
            )
        })?
    };
    let mut new_kmol: BTreeMap<String, f64> = BTreeMap::new();
    for stream in &scaled {
        for (id, amount) in &stream.amounts {
            *new_kmol.entry(id.clone()).or_insert(0.0) += amount.si();
        }
    }
    let new_feed: Vec<FeedItemDto> = feed
        .iter()
        .map(|item| {
            let species = tc
                .catalog
                .species
                .iter()
                .find(|s| s.raw_name == item.raw_name || s.id == item.raw_name);
            let mol = species
                .and_then(|sp| {
                    let before = reactants.iter().find(|r| r.species_id == sp.id)?.kmol;
                    let after = *new_kmol.get(&sp.id)?;
                    (before > 0.0).then(|| item.mol * (after / before))
                })
                .unwrap_or(item.mol);
            FeedItemDto { raw_name: item.raw_name.clone(), mol }
        })
        .collect();
    let new_state =
        build_feed_state(&tc, t1_k, p1_pa, &new_feed).map_err(|e| wrap_phi_domain_error(&e))?;
    let new_reactants = phi_reactants(&tc.catalog, &new_state, &new_feed, roles.as_ref())
        .map(|mut list| {
            // Keep the confirmed roles even when no explicit map was supplied.
            for r in &mut list {
                if let Some(old) = reactants.iter().find(|o| o.species_id == r.species_id) {
                    r.role = old.role;
                }
            }
            list
        })?;
    let verified = phi_assess_roles(&tc.catalog, &new_state, &new_reactants)?;
    let achieved = verified.value().unwrap_or(f64::NAN);
    if !achieved.is_finite() || (achieved - target_phi).abs() > 1e-9 * target_phi.max(1.0) {
        return Err(phi_error(
            "PHI_VERIFY_FAILED",
            format!("缩放后的 Φ 校验失败（得到 {achieved}，目标 {target_phi}），已放弃修改"),
            format!("Φ verification failed after scaling (got {achieved}, wanted {target_phi}); nothing was changed"),
        ));
    }
    let dto = if auto_used {
        phi_dto(&tc.catalog, &new_state)
    } else {
        PhiDto {
            status: format!("{:?}", verified.status()),
            value: verified.value(),
            suggestions: verified.suggestions().to_vec(),
            can_set_phi: true,
            preview_value: None,
        }
    };
    Ok((new_feed, dto))
}

fn value_num_and_method(v: &Value, scale: f64) -> (f64, String) {
    match v {
        Value::Available { number, method, .. } => (number * scale, method.clone()),
        Value::Unavailable(reason) => (f64::NAN, format!("{reason:?}")),
    }
}

pub(crate) fn product_weights(catalog: &ThermoCatalog) -> BTreeMap<&str, f64> {
    catalog.catalog.species.iter().map(|s| (s.raw_name.as_str(), s.molecular_weight.si())).collect()
}

pub(crate) fn product_error(reason: impl Into<String>) -> Error {
    Error::new(ErrorKind::BackendFailure, reason)
}

pub(crate) fn product_weight(weights: &BTreeMap<&str, f64>, name: &str) -> Result<f64, Error> {
    weights.get(name).copied().filter(|mw| mw.is_finite() && *mw > 0.0)
        .ok_or_else(|| product_error(format!("Missing or invalid molecular weight for {name}")))
}

pub(crate) fn mixture_products(
    state: &MixtureState,
    weights: &BTreeMap<&str, f64>,
    multiphase: bool,
) -> Result<Vec<ProductItemDto>, Error> {
    let amount = state.amount.si();
    let mass = state.mass.si();
    let mw = state.bulk_molecular_weight.si();
    if [amount, mass, mw].iter().any(|n| !n.is_finite() || *n <= 0.0) {
        return Err(product_error("Invalid total mole, mass or molecular weight for products"));
    }
    let mut products = Vec::new();
    for phase in &state.phases {
        for (name, &phase_x) in &phase.mole_fractions {
            let species_amount = phase.species_amounts.get(name).map(|a| a.si()).unwrap_or(0.0);
            let weight = product_weight(weights, name)?;
            let (x, y) = if multiphase {
                (species_amount / amount, species_amount * weight / mass)
            } else {
                (phase_x, phase_x * weight / mw)
            };
            let mol = Unit::Mole.from_si(species_amount);
            if [x, y, mol].iter().any(|n| !n.is_finite()) {
                return Err(product_error(format!("Invalid product quantities for {name}")));
            }
            products.push(ProductItemDto {raw_name:name.clone(), mole_fraction:x, mass_fraction:y, mol});
        }
    }
    products.sort_by(|a, b| b.mole_fraction.total_cmp(&a.mole_fraction));
    Ok(products)
}

pub fn state_to_dto(state: &MixtureState, use_eq_responses: bool) -> ThermoStateDto {
    let frz = &state.responses.frozen;
    let eq = &state.responses.equilibrium;
    let (cp_frz, cp_frz_m) = value_num_and_method(&frz.cp, 1e-3);
    let (cv_frz, _) = value_num_and_method(&frz.cv, 1e-3);
    let (cp_cv_frz, _) = value_num_and_method(&frz.cp_cv, 1.0);
    let (gs_frz, gs_frz_m) = value_num_and_method(&frz.gamma_s, 1.0);
    let (a_frz, a_frz_m) = value_num_and_method(&frz.a, 1.0);

    let (cp_eq, cp_eq_m) = value_num_and_method(&eq.cp, 1e-3);
    let (cv_eq, _) = value_num_and_method(&eq.cv, 1e-3);
    let (cp_cv_eq, _) = value_num_and_method(&eq.cp_cv, 1.0);
    let (gs_eq, gs_eq_m) = value_num_and_method(&eq.gamma_s, 1.0);
    let (a_eq, a_eq_m) = value_num_and_method(&eq.a, 1.0);

    let pick = |e_val: f64, e_m: String, f_val: f64, f_m: String| {
        if use_eq_responses && e_val.is_finite() {
            (e_val, e_m)
        } else {
            (f_val, f_m)
        }
    };
    let (cp_kj, cp_m) = pick(cp_eq, cp_eq_m, cp_frz, cp_frz_m);
    let (cv_kj, _) = if use_eq_responses && cv_eq.is_finite() {
        (cv_eq, String::new())
    } else {
        (cv_frz, String::new())
    };
    let (cp_cv, _) = if use_eq_responses && cp_cv_eq.is_finite() {
        (cp_cv_eq, String::new())
    } else {
        (cp_cv_frz, String::new())
    };
    let (gamma_s, gs_m) = pick(gs_eq, gs_eq_m, gs_frz, gs_frz_m);
    let (a_primary, a_m) = pick(a_eq, a_eq_m, a_frz, a_frz_m);
    let _ = a_primary;

    // Fallback analytic frozen sound speed only when step-halving response wasn't requested
    let r_spec = gaseq_domain::GAS_CONSTANT_SI / state.bulk_molecular_weight.si();
    let a_frz_final = if a_frz.is_finite() {
        a_frz
    } else if gs_frz.is_finite() {
        (gs_frz * r_spec * state.temperature.si()).sqrt()
    } else {
        f64::NAN
    };

    ThermoStateDto {
        t_k: state.temperature.si(),
        p_pa: state.pressure.si(),
        rho_kg_m3: state.density.si(),
        v_m3_kg: state.specific_volume.si(),
        h_kj_kg: state.enthalpy.si() * 1e-3,
        u_kj_kg: state.internal_energy.si() * 1e-3,
        s_kj_kg_k: state.entropy.si() * 1e-3,
        mw_kg_kmol: state.bulk_molecular_weight.si(),
        cp_kj_kg_k: cp_kj,
        cv_kj_kg_k: cv_kj,
        cp_cv,
        gamma_s,
        a_frz_m_s: a_frz_final,
        a_eq_m_s: a_eq,
        total_mol: Unit::Mole.from_si(state.amount.si()),
        volume_m3: state.volume.si(),
        cp_method: cp_m,
        gamma_s_method: gs_m,
        a_method: a_m,
    }
}

fn build_selection(tc: &ThermoCatalog, disabled: &[String]) -> Result<Selection, Error> {
    if disabled.is_empty() {
        return Ok(Selection::All);
    }
    let allowed: Vec<String> = tc
        .catalog
        .species
        .iter()
        .filter(|s| s.phase == tc.phase_id && !disabled.iter().any(|d| d == &s.raw_name || d == &s.id))
        .map(|s| s.id.clone())
        .collect();
    if allowed.is_empty() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "All product species are disabled; select at least one candidate species.",
        ));
    }
    Ok(Selection::Only(allowed))
}

fn compute_farkas(tc: &ThermoCatalog, feed: &FeedState, selection: &Selection) -> Option<FarkasDto> {
    let selected: Vec<_> = tc
        .catalog
        .species
        .iter()
        .filter(|s| {
            s.phase == tc.phase_id
                && match selection {
                    Selection::All => true,
                    Selection::Only(ids) => ids.iter().any(|id| id == &s.id),
                }
        })
        .collect();
    if selected.is_empty() {
        return None;
    }
    let columns: Vec<_> = selected.iter().map(|s| atom_column(s)).collect();
    let mut exact: [Q; 7] = std::array::from_fn(|_| Q::from(0));
    let phase = feed.phases.first()?;
    for sp in &tc.catalog.species {
        if let Some(amt) = phase.amounts.get(&sp.id) {
            let qn = Q::from_f64(amt.si()).ok()?;
            let col = atom_column(sp);
            for (sum, &k) in exact.iter_mut().zip(&col) {
                *sum = &*sum + &(&qn * &Q::from(i64::from(k)));
            }
        }
    }
    match phase_one_exact(&columns, &exact).ok()? {
        Feasibility::Infeasible(cert) => {
            let y_vector: Vec<(String, String)> = ELEMENTS
                .iter()
                .zip(cert.y.iter())
                .filter(|(_, y)| !y.is_zero())
                .map(|(e, y)| (format!("{e:?}"), format!("{y}")))
                .collect();
            let non_zero = cert
                .column_residuals
                .iter()
                .filter(|r| !r.is_zero())
                .count();
            let summary = format!(
                "Farkas proof ({}) · y·b = {} < 0 with all {} product column residuals >= 0 ({} strictly positive).",
                cert.provenance,
                cert.inventory_dot,
                cert.column_residuals.len(),
                non_zero
            );
            Some(FarkasDto {
                provenance: cert.provenance.to_string(),
                inventory_dot: format!("{}", cert.inventory_dot),
                y_vector,
                non_zero_column_count: non_zero,
                total_columns: cert.column_residuals.len(),
                summary,
            })
        }
        Feasibility::Feasible(_) => None,
    }
}

fn build_spec_and_target(
    tc: &ThermoCatalog,
    req_mode: &str,
    frozen: bool,
    t1_k: f64,
    p1_pa: f64,
    target_t2_k: Option<f64>,
    target_p2_pa: Option<f64>,
    target_v_ratio: Option<f64>,
    target_cr: Option<f64>,
    feed: &[FeedItemDto],
    disabled_products: &[String],
    revision: u64,
) -> Result<(ProblemSpec, MixtureState, Option<f64>, Option<f64>), Error> {
    let feed_state = build_feed_state(tc, t1_k, p1_pa, feed)?;
    let selection = build_selection(tc, disabled_products)?;
    let mut eval_session = CanteraFactory.open(&tc.catalog, DEFAULT_POLICY)?;
    let initial = eval_session.evaluate(&feed_state)?;

    let mode = req_mode.to_ascii_uppercase();
    let (target, used_cr, used_vr) = match mode.as_str() {
        "TP" => {
            let t2 = target_t2_k.unwrap_or(t1_k);
            let p2 = target_p2_pa.unwrap_or(p1_pa);
            (
                Target::Tp(Temperature::new(t2)?, Pressure::new(p2)?),
                None,
                None,
            )
        }
        "HP" => {
            let p2 = target_p2_pa.unwrap_or(p1_pa);
            (Target::Hp(initial.enthalpy, Pressure::new(p2)?), None, None)
        }
        "UV" => {
            let vr = target_v_ratio.unwrap_or(1.0);
            if !vr.is_finite() || vr <= 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "V2/V1 must be finite and > 0",
                ));
            }
            let v2 = initial.specific_volume.si() * vr;
            (
                Target::Uv(initial.internal_energy, SpecificVolume::new(v2)?),
                Some(1.0 / vr),
                Some(vr),
            )
        }
        "SP" => {
            let p2 = target_p2_pa.unwrap_or(p1_pa);
            (Target::Sp(initial.entropy, Pressure::new(p2)?), None, None)
        }
        "SV" => {
            let cr = target_cr.unwrap_or(1.0);
            if !cr.is_finite() || cr <= 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "CR (V1/V2) must be finite and > 0",
                ));
            }
            let v2 = initial.specific_volume.si() / cr;
            (
                Target::Sv(initial.entropy, SpecificVolume::new(v2)?),
                Some(cr),
                Some(1.0 / cr),
            )
        }
        other => {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!("Unsupported mode: {other}"),
            ));
        }
    };

    let spec = ProblemSpec {
        schema_version: "1.0".to_string(),
        id: "desktop-main".to_string(),
        page: "main".to_string(),
        revision: revision.to_string(),
        catalog_hash: tc.catalog.hash.clone(),
        feed: feed_state,
        products: ProductSet {
            gas_phase: tc.phase_id.clone(),
            selection,
            condensed_candidates: Vec::new(),
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        },
        chemistry: if frozen {
            Chemistry::Frozen("feed".to_string())
        } else {
            Chemistry::Equilibrium
        },
        target,
        origin_of_targets: if mode == "TP" {
            TargetOrigin::Explicit
        } else {
            TargetOrigin::Feed
        },
        solver_policy: DEFAULT_POLICY,
        tolerances: DEFAULT_TOLERANCES,
        budget: DEFAULT_BUDGET,
    };

    Ok((spec, initial, used_cr, used_vr))
}

fn error_response(
    engine: &Engine,
    req: &SolveRequest,
    catalog_hash: &str,
    input_hash: &str,
    err: Error,
    initial: Option<ThermoStateDto>,
    phi: PhiDto,
    farkas: Option<FarkasDto>,
    start: Instant,
) -> SolveResponse {
    let kind_name = format!("{:?}", err.kind);
    let label = match err.kind {
        ErrorKind::Infeasible => "Infeasible".to_string(),
        ErrorKind::Cancelled => "Cancelled".to_string(),
        ErrorKind::DataMismatch => "DataMismatch".to_string(),
        ErrorKind::OutOfRange => "Out of range".to_string(),
        _ => format!("Error · {kind_name}"),
    };
    let mut diags = vec![format!("{kind_name}: {}", err.message)];
    if let Some(ref f) = farkas {
        diags.push(f.summary.clone());
    }
    SolveResponse {
        ok: false,
        request_id: req.request_id,
        revision: req.revision,
        error_kind: Some(kind_name),
        status_label: label,
        source_label: format!("Cantera {}", engine.backend_version),
        method_label: "gaseq-domain + Cantera 3.2.0".to_string(),
        backend_version: engine.backend_version.clone(),
        backend_commit: engine.backend_commit.clone(),
        solver_path: "Stopped on error".to_string(),
        mode: req.mode.to_ascii_uppercase(),
        frozen: req.frozen,
        is_live_cantera: true,
        can_transfer_r_from_p: false,
        message: err.message,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        catalog_id: req.catalog_id.clone(),
        catalog_hash: catalog_hash.to_string(),
        input_hash: input_hash.to_string(),
        phi,
        initial,
        final_state: None,
        products: Vec::new(),
        target_residuals: Vec::new(),
        element_balances: Vec::new(),
        stability: "Unassessed".to_string(),
        checks: Vec::new(),
        attempts: Vec::new(),
        target_cr: req.target_cr,
        target_v_ratio: req.target_v_ratio,
        p_ratio: None,
        vp_vr: None,
        np_nr: None,
        delta_t_k: None,
        const_gamma_compare: None,
        farkas,
        diagnostics: diags,
    }
}

pub fn solve_live(engine: &Engine, req: SolveRequest) -> SolveResponse {
    let start = Instant::now();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut sess = engine.session.lock().unwrap();
        if let Some(prev) = sess.active_solve_cancel.take() {
            prev.store(true, Ordering::Release);
        }
        sess.active_solve_cancel = Some(cancel_flag.clone());
        if req.request_id >= sess.latest_request_id {
            sess.latest_request_id = req.request_id;
        }
    }

    let empty_phi = PhiDto {
        status: "Undefined".to_string(),
        value: None,
        suggestions: Vec::new(),
        can_set_phi: false,
        preview_value: None,
    };

    let (tc, _, _) = match load_catalog_raw(&req.catalog_id) {
        Ok(v) => v,
        Err(msg) => {
            return error_response(
                engine,
                &req,
                "",
                "",
                Error::new(ErrorKind::DataMismatch, msg),
                None,
                empty_phi,
                None,
                start,
            );
        }
    };

    let (spec, eval_initial, used_cr, used_vr) = match build_spec_and_target(
        &tc,
        &req.mode,
        req.frozen,
        req.t1_k,
        req.p1_pa,
        req.target_t2_k,
        req.target_p2_pa,
        req.target_v_ratio,
        req.target_cr,
        &req.feed,
        &req.disabled_products,
        req.revision,
    ) {
        Ok(v) => v,
        Err(err) => {
            return error_response(
                engine,
                &req,
                &tc.catalog.hash,
                "",
                err,
                None,
                empty_phi,
                None,
                start,
            );
        }
    };

    let phi = phi_dto(&tc.catalog, &spec.feed);
    let input_hash = transfer::input_hash(&spec);
    let initial_dto_fallback = state_to_dto(&eval_initial, false);

    let control = SolveControl {
        budget: DEFAULT_BUDGET,
        cancelled: &|| cancel_flag.load(Ordering::Acquire),
    };

    let mut outcome = match gaseq_app::solve(&CanteraFactory, &tc.catalog, &spec, &control) {
        Ok(o) => o,
        Err(err) => {
            return error_response(
                engine,
                &req,
                &tc.catalog.hash,
                &input_hash,
                err,
                Some(initial_dto_fallback),
                phi,
                None,
                start,
            );
        }
    };

    if let Err(err) = outcome.status.clone() {
        let farkas = if err.kind == ErrorKind::Infeasible {
            compute_farkas(&tc, &spec.feed, &spec.products.selection)
        } else {
            None
        };
        return error_response(
            engine,
            &req,
            &tc.catalog.hash,
            &input_hash,
            err,
            Some(initial_dto_fallback),
            phi,
            farkas,
            start,
        );
    }

    if cancel_flag.load(Ordering::Acquire) {
        return error_response(
            engine,
            &req,
            &tc.catalog.hash,
            &input_hash,
            Error::new(ErrorKind::Cancelled, "superseded by newer request"),
            Some(initial_dto_fallback),
            phi,
            None,
            start,
        );
    }

    // Populate step-halving responses (cp, cv, cp/cv, gamma_s, a_frz, a_eq)
    if !req.skip_responses && !req.is_stress_tick {
        if let Some(final_checked) = outcome.final_or_stations.first_mut() {
            responses::populate(&CanteraFactory, &tc.catalog, &spec, final_checked, &control);
        }
    }

    let initial_checked = outcome.initial.as_ref().unwrap();
    let final_checked = &outcome.final_or_stations[0];

    let initial_dto = state_to_dto(&initial_checked.state, false);
    let final_dto = state_to_dto(&final_checked.state, !req.frozen);

    let weights = product_weights(&tc);
    let products = match mixture_products(&final_checked.state, &weights, false) {
        Ok(products) => products,
        Err(error) => return error_response(engine, &req, &tc.catalog.hash, &input_hash,
            error, Some(initial_dto), phi, None, start),
    };

    let element_balances: Vec<ElementBalanceDto> = ELEMENTS
        .iter()
        .filter_map(|e| {
            let in_kmol = initial_checked
                .state
                .element_kmol
                .get(e)
                .map(|a| a.si())
                .unwrap_or(0.0);
            let out_kmol = final_checked
                .state
                .element_kmol
                .get(e)
                .map(|a| a.si())
                .unwrap_or(0.0);
            let residual_kmol = final_checked
                .inventory_residuals
                .get(e)
                .copied()
                .unwrap_or(out_kmol - in_kmol);
            if in_kmol > 0.0 || out_kmol > 0.0 || residual_kmol.abs() > 0.0 {
                Some(ElementBalanceDto {
                    element: format!("{e:?}"),
                    in_kmol,
                    out_kmol,
                    residual_kmol,
                })
            } else {
                None
            }
        })
        .collect();

    let target_residuals: Vec<ResidualItemDto> = final_checked
        .target_residuals
        .iter()
        .map(|(k, v)| ResidualItemDto {
            name: k.clone(),
            value: *v,
        })
        .collect();

    let const_gamma_compare = if let Some(cr) = used_cr {
        let g1 = initial_dto.gamma_s;
        if req.mode.eq_ignore_ascii_case("SV") && g1.is_finite() && g1 > 1.0 {
            let t2_c = initial_dto.t_k * cr.powf(g1 - 1.0);
            let p2_c = initial_dto.p_pa * cr.powf(g1);
            Some(ConstGammaCompareDto {
                gamma1: g1,
                t2_const_gamma_k: t2_c,
                p2_const_gamma_pa: p2_c,
                dt_diff_k: final_dto.t_k - t2_c,
                dp_rel_pct: (final_dto.p_pa / p2_c - 1.0) * 100.0,
            })
        } else {
            None
        }
    } else if req.mode.eq_ignore_ascii_case("SP") {
        let g1 = initial_dto.gamma_s;
        let pr = final_dto.p_pa / initial_dto.p_pa;
        if g1.is_finite() && g1 > 1.0 && pr > 0.0 {
            let t2_c = initial_dto.t_k * pr.powf((g1 - 1.0) / g1);
            Some(ConstGammaCompareDto {
                gamma1: g1,
                t2_const_gamma_k: t2_c,
                p2_const_gamma_pa: final_dto.p_pa,
                dt_diff_k: final_dto.t_k - t2_c,
                dp_rel_pct: 0.0,
            })
        } else {
            None
        }
    } else {
        None
    };

    let p_ratio = Some(final_dto.p_pa / initial_dto.p_pa);
    let vp_vr = Some(final_dto.volume_m3 / initial_dto.volume_m3);
    let np_nr = Some(final_dto.total_mol / initial_dto.total_mol);
    let delta_t_k = Some(final_dto.t_k - initial_dto.t_k);

    let snapshot = ProductSnapshot::capture(&spec, outcome.clone()).ok();
    let can_transfer_r_from_p = snapshot.is_some();

    // Commit session state ONLY if this request wasn't superseded (and not a synthetic stress tick)
    if !req.is_stress_tick {
        let mut sess = engine.session.lock().unwrap();
        if req.request_id >= sess.latest_request_id {
            sess.latest_revision = req.revision;
            sess.last_spec = Some(spec.clone());
            sess.last_snapshot = snapshot;
            sess.last_catalog_id = Some(req.catalog_id.clone());
            sess.last_catalog_hash = Some(tc.catalog.hash.clone());
        }
    }

    let mode_upper = req.mode.to_ascii_uppercase();
    let chem_label = if req.frozen { "Frozen" } else { "Eq" };
    let solver_path = if !final_checked.attempts.is_empty() {
        final_checked.attempts.last().cloned().unwrap_or_default()
    } else {
        format!("Cantera {} {mode_upper} {chem_label}", engine.backend_version)
    };

    let mut diags = vec![
        format!(
            "Live solve: Cantera {} ({}) · catalog {}",
            engine.backend_version,
            &engine.backend_commit[..engine.backend_commit.len().min(12)],
            tc.catalog.id
        ),
        format!("Stability: {:?}", final_checked.stability),
    ];
    for c in &final_checked.checks {
        diags.push(format!("check: {c}"));
    }

    SolveResponse {
        ok: true,
        request_id: req.request_id,
        revision: req.revision,
        error_kind: None,
        status_label: format!("Solved · Cantera {}", engine.backend_version),
        source_label: format!("Cantera {} · {mode_upper}", engine.backend_version),
        method_label: format!("Cantera {} ({chem_label})", engine.backend_version),
        backend_version: engine.backend_version.clone(),
        backend_commit: engine.backend_commit.clone(),
        solver_path,
        mode: mode_upper,
        frozen: req.frozen,
        is_live_cantera: true,
        can_transfer_r_from_p,
        message: format!(
            "Solved T₂ = {:.2} K, P₂ = {:.4} bar ({:.1} ms)",
            final_dto.t_k,
            final_dto.p_pa / 1e5,
            outcome.elapsed.as_secs_f64() * 1000.0
        ),
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        catalog_id: req.catalog_id,
        catalog_hash: tc.catalog.hash,
        input_hash,
        phi,
        initial: Some(initial_dto),
        final_state: Some(final_dto),
        products,
        target_residuals,
        element_balances,
        stability: format!("{:?}", final_checked.stability),
        checks: final_checked.checks.clone(),
        attempts: final_checked.attempts.clone(),
        target_cr: used_cr,
        target_v_ratio: used_vr,
        p_ratio,
        vp_vr,
        np_nr,
        delta_t_k,
        const_gamma_compare,
        farkas: None,
        diagnostics: diags,
    }
}

pub fn transfer_p_to_r(engine: &Engine) -> Result<TransferResultDto, String> {
    let (mut spec, snapshot, cat_id) = {
        let sess = engine.session.lock().unwrap();
        let spec = sess
            .last_spec
            .clone()
            .ok_or_else(|| "No solved problem available for R « P".to_string())?;
        let snapshot = sess
            .last_snapshot
            .clone()
            .ok_or_else(|| "No valid checked product snapshot available for R « P".to_string())?;
        let cat_id = sess
            .last_catalog_id
            .clone()
            .unwrap_or_else(|| DEFAULT_CATALOG_FILE.to_string());
        (spec, snapshot, cat_id)
    };

    transfer::products_to_reactants(&mut spec, &snapshot).map_err(|e| e.to_string())?;

    let mut feed: Vec<FeedItemDto> = Vec::new();
    let mut trace_count = 0usize;
    let total_kmol: f64 = spec
        .feed
        .phases
        .iter()
        .flat_map(|p| p.amounts.values().map(|a| a.si()))
        .sum();
    for p in &spec.feed.phases {
        for (id, amt) in &p.amounts {
            let n = amt.si();
            if n > 0.0 && total_kmol > 0.0 && (n / total_kmol) < 1e-6 {
                trace_count += 1;
            }
            feed.push(FeedItemDto {
                raw_name: id.clone(),
                mol: Unit::Mole.from_si(n),
            });
        }
    }
    feed.sort_by(|a, b| {
        b.mol
            .partial_cmp(&a.mol)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let rev: u64 = spec.revision.parse().unwrap_or(1);
    let t1_k = spec.feed.temperature.si();
    let p1_pa = spec.feed.pressure.si();
    let cat_hash = spec.catalog_hash.clone();
    let species_count = feed.len();

    {
        let mut sess = engine.session.lock().unwrap();
        sess.latest_revision = rev;
        sess.last_spec = Some(spec);
        // After transfer, old snapshot no longer matches new revision
        sess.last_snapshot = None;
    }

    Ok(TransferResultDto {
        ok: true,
        revision: rev,
        catalog_id: cat_id,
        catalog_hash: cat_hash,
        t1_k,
        p1_pa,
        feed,
        species_count,
        trace_count,
        message: format!(
            "R « P transferred {species_count} species ({trace_count} trace) at {t1_k:.2} K, {:.4} bar (rev {rev})",
            p1_pa / 1e5
        ),
    })
}

pub fn transfer_r_to_p(
    engine: &Engine,
    catalog_id: &str,
    allowed_species: Vec<String>,
) -> Result<u64, String> {
    let (tc, _, _) = load_catalog_raw(catalog_id)?;
    let mut sess = engine.session.lock().unwrap();
    let mut spec = match sess.last_spec.clone() {
        Some(s) if s.catalog_hash == tc.catalog.hash => s,
        _ => return Err("Solve or initialize a case before R » P".to_string()),
    };
    let selection = if allowed_species.is_empty() {
        Selection::All
    } else {
        Selection::Only(allowed_species)
    };
    transfer::reactants_to_products(&mut spec, &tc.catalog, selection)
        .map_err(|e| e.to_string())?;
    let rev: u64 = spec.revision.parse().unwrap_or(sess.latest_revision + 1);
    sess.latest_revision = rev;
    sess.last_spec = Some(spec);
    Ok(rev)
}

#[cfg(target_os = "windows")]
pub fn process_working_set_bytes() -> Option<u64> {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCounters {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    let mut c = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        PageFaultCount: 0,
        PeakWorkingSetSize: 0,
        WorkingSetSize: 0,
        QuotaPeakPagedPoolUsage: 0,
        QuotaPagedPoolUsage: 0,
        QuotaPeakNonPagedPoolUsage: 0,
        QuotaNonPagedPoolUsage: 0,
        PagefileUsage: 0,
        PeakPagefileUsage: 0,
    };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    if ok != 0 {
        Some(c.WorkingSetSize as u64)
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
pub fn process_working_set_bytes() -> Option<u64> {
    Some(128 * 1024 * 1024)
}

pub fn run_sweep_live(
    engine: &Engine,
    req: SweepRequest,
    cancel: Arc<sweep::Cancellation>,
    mut on_progress: impl FnMut(usize, usize),
) -> SweepResultDto {
    let fail = |msg: String| SweepResultDto {
        ok: false,
        run_id: req.run_id,
        revision: req.revision,
        cancelled: cancel.is_cancelled(),
        axis: req.axis.clone(),
        axis_label: req.axis.clone(),
        axis_unit: req.axis_unit.clone(),
        track_species: req.track_species.clone(),
        spacing: req.spacing.clone(),
        backend_version: engine.backend_version.clone(),
        catalog_hash: String::new(),
        input_hash: String::new(),
        wall_ms: 0.0,
        requested: req.count,
        started: 0,
        succeeded: 0,
        failed: req.count,
        workers: 0,
        max_in_flight: 0,
        message: msg,
        points: Vec::new(),
    };

    let (tc, _, _) = match load_catalog_raw(&req.catalog_id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let (mut spec, _, _, _) = match build_spec_and_target(
        &tc,
        &req.mode,
        req.frozen,
        req.t1_k,
        req.p1_pa,
        req.target_t2_k,
        req.target_p2_pa,
        req.target_v_ratio,
        req.target_cr,
        &req.feed,
        &req.disabled_products,
        req.revision,
    ) {
        Ok(v) => v,
        Err(e) => return fail(e.to_string()),
    };

    // Build stream assignment automatically for Phi sweeps when confirmed/auto
    let (axis, axis_label, start_si, end_si, axis_unit) = match req.axis.as_str() {
        "T" => (
            sweep::Axis::Temperature,
            "Temperature T".to_string(),
            req.start_si,
            req.end_si,
            "K".to_string(),
        ),
        "P" => (
            sweep::Axis::Pressure,
            "Pressure P".to_string(),
            req.start_si,
            req.end_si,
            req.axis_unit.clone(),
        ),
        "Phi" => {
            if let Ok(assess) = assess_phi(&tc.catalog, &spec.feed) {
                if matches!(assess.status(), PhiStatus::Auto | PhiStatus::Confirmed) {
                    spec.feed.streams = assess.streams().to_vec();
                }
            }
            (
                sweep::Axis::Phi,
                "Equivalence ratio Φ".to_string(),
                req.start_si,
                req.end_si,
                "−".to_string(),
            )
        }
        "Amount" => {
            let sp = req
                .axis_species
                .clone()
                .unwrap_or_else(|| "CH4".to_string());
            (
                sweep::Axis::Amount {
                    phase: tc.phase_id.clone(),
                    species: sp.clone(),
                },
                format!("Amount {sp}"),
                Unit::Mole.to_si(req.start_si).unwrap_or(req.start_si),
                Unit::Mole.to_si(req.end_si).unwrap_or(req.end_si),
                "mol".to_string(),
            )
        }
        other => return fail(format!("Unsupported sweep axis: {other}")),
    };

    let spacing = match req.spacing.as_str() {
        "log" | "logarithmic" => sweep::Spacing::Logarithmic,
        _ => sweep::Spacing::Linear,
    };

    let grid = sweep::Grid {
        axis,
        start_si,
        end_si,
        base_si: 0.5 * (start_si + end_si),
        axis_unit: axis_unit.clone(),
        count: req.count.clamp(2, 2000),
        spacing,
    };

    let mem = sweep::MemoryBudget {
        physical_bytes: 8 * 1024 * 1024 * 1024,
        hot_worker_bytes: None,
        observed_bytes: &process_working_set_bytes,
    };

    let input_hash = transfer::input_hash(&spec);
    let result = match sweep::run(
        &CanteraFactory,
        &tc.catalog,
        &spec,
        grid,
        1,
        &mem,
        &cancel,
        |done, total| on_progress(done, total),
    ) {
        Ok(s) => s,
        Err(e) => return fail(e.to_string()),
    };

    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let track = req.track_species.as_str();
    let points: Vec<SweepPointDto> = result
        .points
        .iter()
        .map(|pt| {
            let disp_input = if req.axis == "Amount" {
                Unit::Mole.from_si(pt.input_si)
            } else {
                pt.input_si
            };
            match &pt.result {
                Ok(cs) => {
                    succeeded += 1;
                    let tx = cs
                        .state
                        .phases
                        .iter()
                        .find_map(|ph| ph.mole_fractions.get(track).copied())
                        .unwrap_or(0.0);
                    SweepPointDto {
                        index: pt.index,
                        input_si: disp_input,
                        ok: true,
                        t_k: Some(cs.state.temperature.si()),
                        p_pa: Some(cs.state.pressure.si()),
                        track_x: Some(tx),
                        error_kind: None,
                        error_message: None,
                    }
                }
                Err(e) => {
                    failed += 1;
                    SweepPointDto {
                        index: pt.index,
                        input_si: disp_input,
                        ok: false,
                        t_k: None,
                        p_pa: None,
                        track_x: None,
                        error_kind: Some(format!("{:?}", e.kind)),
                        error_message: Some(e.message.clone()),
                    }
                }
            }
        })
        .collect();

    let was_cancelled = cancel.is_cancelled();
    SweepResultDto {
        ok: !was_cancelled && succeeded > 0,
        run_id: req.run_id,
        revision: req.revision,
        cancelled: was_cancelled,
        axis: req.axis,
        axis_label,
        axis_unit,
        track_species: req.track_species,
        spacing: req.spacing,
        backend_version: result.backend.version,
        catalog_hash: tc.catalog.hash,
        input_hash,
        wall_ms: result.wall.as_secs_f64() * 1000.0,
        requested: req.count,
        started: result.started,
        succeeded,
        failed,
        workers: result.workers,
        max_in_flight: result.max_in_flight,
        message: if was_cancelled {
            format!("Sweep cancelled ({succeeded}/{} completed)", req.count)
        } else {
            format!(
                "Live · Cantera {} sweep: {succeeded}/{} succeeded ({failed} failed, {:.0} ms)",
                engine.backend_version,
                req.count,
                result.wall.as_secs_f64() * 1000.0
            )
        },
        points,
    }
}

pub fn save_project_file(
    engine: &Engine,
    path_str: &str,
    catalog_id: &str,
    mode: &str,
    frozen: bool,
    t1_k: f64,
    p1_pa: f64,
    target_t2_k: Option<f64>,
    target_p2_pa: Option<f64>,
    target_v_ratio: Option<f64>,
    target_cr: Option<f64>,
    feed: &[FeedItemDto],
    disabled_products: &[String],
    revision: u64,
    display_units: J,
    advanced: J,
    legacy_document: Option<String>,
) -> Result<String, String> {
    let path = Path::new(path_str);
    let (tc, _, _) = load_catalog_raw(catalog_id)?;
    let (spec, _, _, _) = build_spec_and_target(
        &tc,
        mode,
        frozen,
        t1_k,
        p1_pa,
        target_t2_k,
        target_p2_pa,
        target_v_ratio,
        target_cr,
        feed,
        disabled_products,
        revision,
    )
    .map_err(|e| e.to_string())?;

    let snapshot = {
        let sess = engine.session.lock().unwrap();
        sess.last_snapshot
            .as_ref()
            .filter(|s| !s.is_stale(&spec))
            .cloned()
    };

    let doc = project_json::document(
        &spec,
        display_units,
        json!({
            "catalog_id": tc.catalog.id,
            "mode_ui": mode.to_ascii_uppercase(),
            "target_cr": target_cr,
            "target_v_ratio": target_v_ratio,
        }),
        snapshot.as_ref(),
    )
    .map_err(|e| e.to_string())?;

    let doc = if let Some(original) = legacy_document {
        use gaseq_app::project::ProjectCodec;
        let original = gaseq_shell::project_json::JsonProject.decode(&original).map_err(|e| e.to_string())?;
        if original["catalog_hash"] != doc["catalog_hash"] {
            return Err("Original project catalog hash has changed".into());
        }
        original
    } else { doc };
    let doc = crate::desktop_project::upgrade(doc, catalog_id, advanced)?;
    let hash = doc["catalog_hash"].as_str().ok_or("Missing provenance hash")?;
    project::save(path, hash, &crate::desktop_project::DesktopProject, &doc).map_err(|e| e.to_string())?;
    Ok(format!("Saved schema 2.0 project to {}", path.display()))
}

pub fn open_project_file(path_str: &str, active_catalog_id: &str) -> ProjectOpenDto {
    let fail = |kind: ErrorKind, msg: String| ProjectOpenDto {
        ok: false,
        path: path_str.to_string(),
        read_only: false,
        error_kind: Some(format!("{kind:?}")),
        message: msg,
        schema_version: None,
        catalog_hash: None,
        revision: None,
        mode: None,
        frozen: None,
        t1_k: None,
        p1_pa: None,
        target_t2_k: None,
        target_p2_pa: None,
        target_v_ratio: None,
        target_cr: None,
        feed: Vec::new(),
        disabled_products: Vec::new(),
        display_units: None,
        has_snapshot: false,
        active_catalog: None,
        advanced: J::Null,
        legacy_document: None,
    };

    let path = Path::new(path_str);
    let input = match std::fs::read_to_string(path) {
        Ok(input) => input,
        Err(error) => return fail(ErrorKind::BackendFailure, error.to_string()),
    };
    let (document, active_catalog) = match crate::desktop_project::bind(&input, active_catalog_id) {
        Ok(result) => result,
        Err(error) => return fail(ErrorKind::DataMismatch, error),
    };
    let (tc, _, _) = match load_catalog_raw(&active_catalog) {
        Ok(v) => v,
        Err(e) => return fail(ErrorKind::DataMismatch, e),
    };
    let schema_ver = document["_desktop_original_schema"].as_str()
        .or_else(|| document["schema_version"].as_str()).map(str::to_string);
    let cat_hash = document["catalog_hash"].as_str().map(str::to_string);
    if document["schema_version"] != "1.0" {
        return ProjectOpenDto {
            ok: true,
            path: path_str.to_string(),
            read_only: true,
            error_kind: None,
            message: format!(
                "Opened future-schema project ({}) in read-only mode",
                schema_ver.clone().unwrap_or_default()
            ),
            schema_version: schema_ver.clone(),
            catalog_hash: cat_hash,
            revision: None,
            mode: None,
            frozen: None,
            t1_k: None,
            p1_pa: None,
            target_t2_k: None,
            target_p2_pa: None,
            target_v_ratio: None,
            target_cr: None,
            feed: Vec::new(),
            disabled_products: Vec::new(),
            display_units: None,
            has_snapshot: false,
        active_catalog: None,
        advanced: J::Null,
        legacy_document: None,
        };
    }

    if cat_hash.as_deref() != Some(&tc.catalog.hash) {
        return fail(ErrorKind::DataMismatch, "Project and active catalog hashes differ".into());
    }
    let spec = match project_json::problem(&document) {
        Ok(s) => s,
        Err(e) => return fail(e.kind, e.message),
    };

    let feed: Vec<FeedItemDto> = spec
        .feed
        .phases
        .iter()
        .flat_map(|p| {
            p.amounts.iter().map(|(id, a)| FeedItemDto {
                raw_name: id.clone(),
                mol: Unit::Mole.from_si(a.si()),
            })
        })
        .collect();

    let disabled_products: Vec<String> = match &spec.products.selection {
        Selection::All => Vec::new(),
        Selection::Only(ids) => tc
            .catalog
            .species
            .iter()
            .filter(|s| s.phase == tc.phase_id && !ids.iter().any(|id| id == &s.id))
            .map(|s| s.raw_name.clone())
            .collect(),
    };

    let (mode, t2, p2, vr, cr) = match spec.target {
        Target::Tp(t, p) => ("TP", Some(t.si()), Some(p.si()), None, None),
        Target::Hp(_, p) => ("HP", None, Some(p.si()), None, None),
        Target::Uv(_, v) => (
            "UV",
            None,
            None,
            document["target_v_ratio"].as_f64().or(Some(v.si())),
            None,
        ),
        Target::Sp(_, p) => ("SP", None, Some(p.si()), None, None),
        Target::Sv(_, _) => (
            "SV",
            None,
            None,
            document["target_v_ratio"].as_f64(),
            document["target_cr"].as_f64(),
        ),
        _ => ("HP", None, None, None, None),
    };

    let has_snapshot = !document["result_snapshot"].is_null();
    ProjectOpenDto {
        ok: true,
        path: path_str.to_string(),
        read_only: false,
        error_kind: None,
        message: format!("Opened schema {} project {}", schema_ver.as_deref().unwrap_or("1.0"), path.display()),
        schema_version: schema_ver.clone(),
        catalog_hash: cat_hash,
        revision: spec.revision.parse().ok(),
        mode: Some(mode.to_string()),
        frozen: Some(matches!(spec.chemistry, Chemistry::Frozen(_))),
        t1_k: Some(spec.feed.temperature.si()),
        p1_pa: Some(spec.feed.pressure.si()),
        target_t2_k: t2,
        target_p2_pa: p2,
        target_v_ratio: vr,
        target_cr: cr,
        feed,
        disabled_products,
        display_units: Some(document["display_units"].clone()),
        has_snapshot,
        active_catalog: Some(active_catalog),
        advanced: document["advanced"].clone(),
        legacy_document: (schema_ver.as_deref() == Some("1.0")).then_some(input),
    }
}

pub fn encode_delimited_cell(value: &str, delim: char) -> String {
    // Formula injection protection: prefix dangerous leading chars with single quote
    // while keeping pure numeric strings (including negative numbers / sci notation) intact.
    let is_numeric = value.trim().parse::<f64>().is_ok();
    let safe = if !is_numeric
        && matches!(
            value.chars().next(),
            Some('=' | '+' | '-' | '@' | '\t' | '\r')
        )
    {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if safe.contains(delim) || safe.contains('"') || safe.contains('\n') || safe.contains('\r') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

#[cfg(test)]
mod phi_tests {
    use super::*;

    fn fixture() -> ThermoCatalog {
        let path = repo_root().join("data/catalogs/nasa22_gas_he.yaml");
        let mut text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        text = text.replacen("      - CH4\n", "      - CH4\n      - C4H10\n", 1);
        // Phi accounting only needs the composition; reuse the CH4 NASA-7 block as a stand-in.
        let start = text.find("  - name: CH4\n").unwrap();
        let end = text[start..].find("  - name: CH3\n").unwrap() + start;
        let block = text[start..end]
            .replace("name: CH4", "name: C4H10")
            .replace("C: 1\n      H: 4", "C: 4\n      H: 10");
        text.push_str(&block);
        ThermoCatalog::parse("phi_fixture", text.as_bytes()).unwrap()
    }

    fn item(name: &str, mol: f64) -> FeedItemDto {
        FeedItemDto { raw_name: name.to_string(), mol }
    }

    fn multi_fuel() -> Vec<FeedItemDto> {
        vec![item("CH4", 1.0), item("C4H10", 0.5), item("O2", 2.0), item("N2", 7.52)]
    }

    fn mol(feed: &[FeedItemDto], name: &str) -> f64 {
        feed.iter().find(|f| f.raw_name == name).unwrap().mol
    }

    fn phi_of(tc: &ThermoCatalog, feed: &[FeedItemDto]) -> f64 {
        phi_inspect_with(tc, 298.15, 101325.0, feed, Some(BTreeMap::new()))
            .unwrap()
            .current_phi
            .unwrap()
    }

    fn roles(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn inspect_multi_fuel_suggests_roles_and_reports_2_625() {
        let tc = fixture();
        let dto = phi_inspect_with(&tc, 298.15, 101325.0, &multi_fuel(), None).unwrap();
        assert_eq!(dto.status, "NeedsConfirmation");
        assert_eq!(dto.code, "PHI_OK");
        assert!((dto.current_phi.unwrap() - 2.625).abs() < 1e-12);
        let by = |n: &str| dto.reactants.iter().find(|r| r.raw_name == n).unwrap().clone();
        assert_eq!((by("CH4").q, by("CH4").suggested_role.as_str()), (2.0, "Fuel"));
        assert_eq!((by("C4H10").q, by("C4H10").suggested_role.as_str()), (6.5, "Fuel"));
        assert_eq!((by("O2").q, by("O2").suggested_role.as_str()), (-1.0, "Oxidizer"));
        assert_eq!((by("N2").q, by("N2").role.as_str()), (0.0, "Diluent"));
        let confirmed = phi_inspect_with(&tc, 298.15, 101325.0, &multi_fuel(), Some(BTreeMap::new())).unwrap();
        assert_eq!(confirmed.status, "Confirmed");
        assert!((confirmed.current_phi.unwrap() - 2.625).abs() < 1e-12);
    }

    #[test]
    fn top_strip_preview_is_available_when_confirmation_is_needed() {
        let tc = fixture();
        let state = build_feed_state(&tc, 298.15, 101325.0, &multi_fuel()).unwrap();
        let dto = phi_dto(&tc.catalog, &state);
        assert_eq!(dto.status, "NeedsConfirmation");
        assert!(dto.value.is_none() && dto.can_set_phi);
        assert!((dto.preview_value.unwrap() - 2.625).abs() < 1e-12);
    }

    #[test]
    fn set_phi_scales_every_fuel_and_keeps_the_fuel_ratio() {
        let tc = fixture();
        let (feed, dto) =
            compute_set_phi_with(&tc, 298.15, 101325.0, &multi_fuel(), 1.0, None, None).unwrap();
        assert!((phi_of(&tc, &feed) - 1.0).abs() < 1e-12);
        assert!((dto.value.unwrap() - 1.0).abs() < 1e-12);
        assert!((mol(&feed, "CH4") / mol(&feed, "C4H10") - 2.0).abs() < 1e-12);
        assert_eq!(mol(&feed, "O2"), 2.0);
        assert_eq!(mol(&feed, "N2"), 7.52);
        assert!((mol(&feed, "CH4") - 1.0 / 2.625).abs() < 1e-12);
    }

    #[test]
    fn set_phi_with_confirmed_roles_and_oxidizer_scaling_keeps_fuel_fixed() {
        let tc = fixture();
        let r = roles(&[("CH4", "Fuel"), ("C4H10", "Fuel"), ("O2", "Oxidizer"), ("N2", "Diluent")]);
        let (feed, dto) = compute_set_phi_with(
            &tc, 298.15, 101325.0, &multi_fuel(), 1.0, Some(r), Some("oxidizer".into()),
        )
        .unwrap();
        assert_eq!(mol(&feed, "CH4"), 1.0);
        assert_eq!(mol(&feed, "C4H10"), 0.5);
        assert!((mol(&feed, "O2") - 5.25).abs() < 1e-12);
        assert!((mol(&feed, "N2") - 19.74).abs() < 1e-12);
        assert!((phi_of(&tc, &feed) - 1.0).abs() < 1e-12);
        assert_eq!(dto.status, "Confirmed");
    }

    #[test]
    fn classic_ch4_air_keeps_automatic_status() {
        let tc = fixture();
        let feed = vec![item("CH4", 1.0), item("O2", 2.0), item("N2", 7.52)];
        let (scaled, dto) = compute_set_phi_with(&tc, 298.15, 101325.0, &feed, 0.5, None, None).unwrap();
        assert_eq!(dto.status, "Auto");
        assert!((mol(&scaled, "CH4") - 0.5).abs() < 1e-12);
        assert_eq!(mol(&scaled, "O2"), 2.0);
    }

    #[test]
    fn user_chosen_role_changes_phi_live() {
        let tc = fixture();
        // C4H10 treated as a diluent is not allowed (q != 0) and explains why.
        let bad = roles(&[("C4H10", "Diluent")]);
        let dto = phi_inspect_with(&tc, 298.15, 101325.0, &multi_fuel(), Some(bad)).unwrap();
        assert!(dto.current_phi.is_none());
        assert_eq!(dto.code, "PHI_DILUENT_REACTIVE");
        // CH4 alone as fuel (C4H10 -> Oxidizer is rejected as mismatch because net q > 0).
        let flipped = roles(&[("C4H10", "Oxidizer")]);
        let dto = phi_inspect_with(&tc, 298.15, 101325.0, &multi_fuel(), Some(flipped)).unwrap();
        assert!(dto.current_phi.is_none());
        assert!(dto.guidance_zh.contains("氧化剂") && dto.guidance_en.contains("oxidizer"));
    }

    #[test]
    fn invalid_inputs_return_wrapped_bilingual_errors_not_raw_rust_strings() {
        let tc = fixture();
        let go = |feed: &[FeedItemDto], target: f64, r: Option<BTreeMap<String, String>>, scale: Option<&str>| {
            compute_set_phi_with(&tc, 298.15, 101325.0, feed, target, r, scale.map(str::to_string))
                .unwrap_err()
        };
        let cases = [
            (go(&multi_fuel(), 0.0, None, None), "PHI_TARGET_RANGE"),
            (go(&multi_fuel(), f64::NAN, None, None), "PHI_TARGET_RANGE"),
            (go(&multi_fuel(), 1.0, None, Some("sideways")), "PHI_SCALE_TARGET_INVALID"),
            (go(&multi_fuel(), 1.0, Some(roles(&[("CH4", "Propellant")])), None), "PHI_ROLE_INVALID"),
            (go(&multi_fuel(), 1.0, Some(roles(&[("O2", "Fuel")])), None), "PHI_NO_OXIDIZER"),
            (go(&[item("O2", 1.0), item("N2", 3.76)], 1.0, None, None), "PHI_NO_FUEL"),
            (go(&[item("CH4", 1.0), item("H3O9", 1.0)], 1.0, None, None), "PHI_SPECIES_MISMATCH"),
            (go(&[item("CH4", 0.0)], 1.0, None, None), "PHI_INVALID_INPUT"),
            (go(&[item("CH4", -1.0), item("O2", 1.0)], 1.0, None, None), "PHI_INVALID_INPUT"),
        ];
        for (message, code) in cases {
            assert!(message.starts_with(&format!("[{code}]")), "{message}");
            assert!(message.contains(" / "), "{message}");
            assert!(!message.starts_with("InvalidInput:") && !message.starts_with("DataMismatch:"), "{message}");
        }
    }
}