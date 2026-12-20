use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gaseq_domain::catalog::ThermoCatalog;
use gaseq_domain::phi::{PhiStatus, assess_phi};
use gaseq_domain::sha256;
use gaseq_domain::solver::{RootOptions, bounded_brent};
use gaseq_domain::thermo::{evaluate_nasa7, species_range, temperature_domain};
use gaseq_domain::{
    Amount, Catalog, CatalogSpecies, Element, FeedPhase, FeedState, GAS_CONSTANT_SI, Pressure,
    SpeciesAmounts, Temperature, Unit,
};
use serde::{Deserialize, Serialize};

pub const B05_CEA_EXPECTED_SHA256: &str =
    "9f42df4f1d5d76cd54592092b38eb85abdf11ff291a2a6fd4ead4b7271e2c27a";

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
    pub catalog_hash: String,
    pub source_hash: String,
    pub species_count: usize,
    pub bounds_k: [f64; 2],
    pub species: Vec<SpeciesDto>,
    pub read_only: bool,
    pub layer: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct B05Product {
    pub raw_name: String,
    pub mole_fraction: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct B05ReferenceDto {
    pub file_name: String,
    pub sha256: String,
    pub sha256_verified: bool,
    pub iterations: u32,
    pub warnings: Vec<String>,
    pub below_trace_species: Vec<String>,
    pub t_k: f64,
    pub p_pa: f64,
    pub rho_kg_m3: f64,
    pub h_kj_kg: f64,
    pub u_kj_kg: f64,
    pub s_kj_kg_k: f64,
    pub mw_kg_kmol: f64,
    pub cp_kj_kg_k: f64,
    pub gamma_s: f64,
    pub sound_speed_m_s: f64,
    pub products: Vec<B05Product>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedItemDto {
    pub raw_name: String,
    pub mol: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolveRequest {
    pub catalog_id: String,
    pub mode: String, // "TP", "HP", "UV", "SP", "SV"
    pub frozen: bool,
    pub t1_k: f64,
    pub p1_pa: f64,
    /// TP: target T2 (K)
    pub target_t2_k: Option<f64>,
    /// TP/HP/SP: target P2 (Pa)
    pub target_p2_pa: Option<f64>,
    /// UV: V2/V1 ratio
    pub target_v_ratio: Option<f64>,
    /// SV: CR = V1/V2
    pub target_cr: Option<f64>,
    pub feed: Vec<FeedItemDto>,
    #[serde(default)]
    pub disabled_products: Vec<String>,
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
    pub a_m_s: f64,
    pub total_mol: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ElementBalanceDto {
    pub element: String,
    pub in_kmol: f64,
    pub out_kmol: f64,
    pub residual_kmol: f64,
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
pub struct PhiDto {
    pub status: String,
    pub value: Option<f64>,
    pub suggestions: Vec<String>,
    pub can_set_phi: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolveResponse {
    pub ok: bool,
    pub status_label: String,
    pub source_label: String,
    pub method_label: String,
    pub solver_path: String,
    pub mode: String,
    pub frozen: bool,
    pub equilibrium_pending: bool,
    pub is_b05_reference: bool,
    pub message: String,
    pub elapsed_ms: f64,
    pub catalog_hash: String,
    pub input_hash: String,
    pub phi: PhiDto,
    pub initial: ThermoStateDto,
    pub final_state: Option<ThermoStateDto>,
    pub products: Vec<B05Product>,
    pub residual_name: String,
    pub residual_value: Option<f64>,
    pub residual_unit: String,
    pub target_cr: Option<f64>,
    pub target_v_ratio: Option<f64>,
    pub p_ratio: Option<f64>,
    pub delta_t_k: Option<f64>,
    pub element_balances: Vec<ElementBalanceDto>,
    pub const_gamma_compare: Option<ConstGammaCompareDto>,
    pub diagnostics: Vec<String>,
}

pub fn repo_root() -> PathBuf {
    // spikes/w3_tauri_shell -> ../.. == E:\gaseq-rust\gaseq-rs
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

pub fn catalog_path(catalog_id: &str) -> Result<PathBuf, String> {
    let file = match catalog_id {
        "nasa22_gas_he.yaml" | "nasa22" => "nasa22_gas_he.yaml",
        "nasa21_gas.yaml" | "nasa21" => "nasa21_gas.yaml",
        other => return Err(format!("Unsupported read-only catalog: {other}")),
    };
    Ok(repo_root().join("data/catalogs").join(file))
}

fn species_zh(raw_name: &str) -> &'static str {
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

/// Extract per-species source notes directly from the YAML text (ThermoCatalog keeps source hash).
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

pub fn load_catalog_raw(catalog_id: &str) -> Result<(ThermoCatalog, Vec<u8>), String> {
    let path = catalog_path(catalog_id)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("nasa22_gas_he.yaml");
    let cat = ThermoCatalog::parse(file_name, &bytes).map_err(|e| e.to_string())?;
    Ok((cat, bytes))
}

pub fn load_catalog_dto(catalog_id: &str) -> Result<CatalogDto, String> {
    let (tc, bytes) = load_catalog_raw(catalog_id)?;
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
        catalog_hash: tc.catalog.hash,
        source_hash: tc.source_hash,
        species_count: tc.catalog.species.len(),
        bounds_k: [tc.catalog.bounds.0.si(), tc.catalog.bounds.1.si()],
        species,
        read_only: true,
        layer: "Layer 0 · Read only".to_string(),
    })
}

fn parse_cea_num(token: &str) -> Option<f64> {
    let s = token.trim();
    if let Ok(v) = s.parse::<f64>() {
        return Some(v);
    }
    // NASA CEA shorthand: e.g. 1.4828-1 or 3.6075-3 or 1.23+2
    if let Some(pos) = s[1..].find(['-', '+']).map(|i| i + 1) {
        let mantissa = &s[..pos];
        let exp = &s[pos..];
        let fixed = format!("{mantissa}e{exp}");
        return fixed.parse::<f64>().ok();
    }
    None
}

pub fn load_b05_reference() -> Result<B05ReferenceDto, String> {
    let path = repo_root().join("evidence/w2/cea_ref/raw_out/B05_CH4_air_phi1p0_1bar_HP.out");
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let hash = sha256::hex_digest(&bytes);
    let verified = hash == B05_CEA_EXPECTED_SHA256;
    let text = String::from_utf8_lossy(&bytes);

    let mut iterations = 0u32;
    let mut warnings = Vec::new();
    let mut below_trace_species = Vec::new();
    let mut products = Vec::new();

    let mut t_k = 0.0;
    let mut p_bar = 0.0;
    let mut rho = 0.0;
    let mut h_kj = 0.0;
    let mut u_kj = 0.0;
    let mut s_kj = 0.0;
    let mut mw = 0.0;
    let mut cp = 0.0;
    let mut gamma_s = 0.0;
    let mut son = 0.0;

    let mut in_mole = false;
    let mut in_below = false;
    let mut in_point = false;

    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("WARNING!!") {
            warnings.push(t.to_string());
            continue;
        }
        if t.starts_with("POINT ITN") {
            in_point = true;
            continue;
        }
        if in_point && !t.is_empty() {
            let cols: Vec<&str> = t.split_whitespace().collect();
            if cols.len() >= 2 {
                if let Ok(itn) = cols[1].parse::<u32>() {
                    iterations = itn;
                }
            }
            in_point = false;
        }
        if t == "MOLE FRACTIONS" {
            in_mole = true;
            continue;
        }
        if in_mole {
            if t.starts_with('*') || t.contains("PRODUCTS WHICH WERE CONSIDERED") {
                in_mole = false;
            } else if !t.is_empty() {
                let cols: Vec<&str> = t.split_whitespace().collect();
                if cols.len() == 2 {
                    if let Some(x) = parse_cea_num(cols[1]) {
                        products.push(B05Product {
                            raw_name: cols[0].to_string(),
                            mole_fraction: x,
                        });
                    }
                }
            }
            continue;
        }
        if t.starts_with("WERE LESS THAN") {
            in_below = true;
            continue;
        }
        if in_below {
            if !t.is_empty() {
                for tok in t.split_whitespace() {
                    below_trace_species.push(tok.to_string());
                }
            } else if !below_trace_species.is_empty() {
                in_below = false;
            }
            continue;
        }
        let assign = |prefix: &str, out: &mut f64| {
            if let Some(rest) = t.strip_prefix(prefix) {
                if let Some(tok) = rest.split_whitespace().next() {
                    if let Some(v) = parse_cea_num(tok) {
                        *out = v;
                    }
                }
            }
        };
        assign("P, BAR", &mut p_bar);
        assign("T, K", &mut t_k);
        assign("RHO, KG/CU M", &mut rho);
        assign("H, KJ/KG", &mut h_kj);
        assign("U, KJ/KG", &mut u_kj);
        assign("S, KJ/(KG)(K)", &mut s_kj);
        assign("M, (1/n)", &mut mw);
        assign("Cp, KJ/(KG)(K)", &mut cp);
        assign("GAMMAs", &mut gamma_s);
        assign("SON VEL,M/SEC", &mut son);
    }

    products.sort_by(|a, b| {
        b.mole_fraction
            .partial_cmp(&a.mole_fraction)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(B05ReferenceDto {
        file_name: "B05_CH4_air_phi1p0_1bar_HP.out".to_string(),
        sha256: hash,
        sha256_verified: verified,
        iterations,
        warnings,
        below_trace_species,
        t_k,
        p_pa: p_bar * 100_000.0,
        rho_kg_m3: rho,
        h_kj_kg: h_kj,
        u_kj_kg: u_kj,
        s_kj_kg_k: s_kj,
        mw_kg_kmol: mw,
        cp_kj_kg_k: cp,
        gamma_s,
        sound_speed_m_s: son,
        products,
    })
}

fn build_feed_state(
    catalog: &Catalog,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
) -> Result<(FeedState, Vec<(CatalogSpecies, f64)>), String> {
    if !t1_k.is_finite() || t1_k <= 0.0 {
        return Err("Invalid initial temperature T1 (must be finite and > 0 K)".to_string());
    }
    if !p1_pa.is_finite() || p1_pa <= 0.0 {
        return Err("Invalid initial pressure P1 (must be finite and > 0 Pa)".to_string());
    }
    let mut amounts = SpeciesAmounts::new();
    let mut resolved = Vec::new();
    for item in feed {
        if !item.mol.is_finite() || item.mol < 0.0 {
            return Err(format!("Invalid mole amount for {}", item.raw_name));
        }
        if item.mol == 0.0 {
            continue;
        }
        let sp = catalog
            .species
            .iter()
            .find(|s| s.raw_name == item.raw_name)
            .ok_or_else(|| format!("Species '{}' not found in {}", item.raw_name, catalog.id))?;
        let kmol = Unit::Mole.to_si(item.mol).map_err(|e| e.to_string())?;
        let prev = amounts
            .get(&sp.id)
            .map(|a| a.si())
            .unwrap_or(0.0);
        amounts.insert(
            sp.id.clone(),
            Amount::new(prev + kmol).map_err(|e| e.to_string())?,
        );
        resolved.push((sp.clone(), kmol));
    }
    if resolved.is_empty() {
        return Err("Feed must contain at least one species with amount > 0 mol".to_string());
    }
    // Deduplicate resolved by id
    let mut by_id: BTreeMap<String, (CatalogSpecies, f64)> = BTreeMap::new();
    for (sp, kmol) in resolved {
        by_id
            .entry(sp.id.clone())
            .and_modify(|(_, v)| *v += kmol)
            .or_insert((sp, kmol));
    }
    let unique: Vec<(CatalogSpecies, f64)> = by_id.into_values().collect();
    let state = FeedState {
        temperature: Temperature::new(t1_k).map_err(|e| e.to_string())?,
        pressure: Pressure::new(p1_pa).map_err(|e| e.to_string())?,
        phases: vec![FeedPhase {
            phase_id: "gas".to_string(),
            amounts,
        }],
        streams: Vec::new(),
        initial_velocity: None,
    };
    Ok((state, unique))
}

fn phi_dto(catalog: &Catalog, feed_state: &FeedState) -> PhiDto {
    match assess_phi(catalog, feed_state) {
        Ok(a) => PhiDto {
            status: format!("{:?}", a.status()),
            value: a.value(),
            suggestions: a.suggestions().to_vec(),
            can_set_phi: matches!(a.status(), PhiStatus::Auto | PhiStatus::Confirmed)
                && a.value().is_some_and(|v| v.is_finite() && v > 0.0),
        },
        Err(e) => PhiDto {
            status: "Error".to_string(),
            value: None,
            suggestions: vec![e.to_string()],
            can_set_phi: false,
        },
    }
}

pub fn compute_set_phi(
    catalog_id: &str,
    t1_k: f64,
    p1_pa: f64,
    feed: &[FeedItemDto],
    target_phi: f64,
) -> Result<(Vec<FeedItemDto>, PhiDto), String> {
    if !target_phi.is_finite() || target_phi <= 0.0 || target_phi > 100.0 {
        return Err("Target Φ must be in (0, 100]".to_string());
    }
    let (tc, _) = load_catalog_raw(catalog_id)?;
    let (feed_state, _) = build_feed_state(&tc.catalog, t1_k, p1_pa, feed)?;
    let assessment = assess_phi(&tc.catalog, &feed_state).map_err(|e| e.to_string())?;
    let updated_streams = assessment
        .set_phi(target_phi)
        .map_err(|e| e.to_string())?;
    let mut new_kmol: BTreeMap<String, f64> = BTreeMap::new();
    for s in updated_streams {
        for (id, amt) in s.amounts {
            *new_kmol.entry(id).or_insert(0.0) += amt.si();
        }
    }
    let new_feed: Vec<FeedItemDto> = feed
        .iter()
        .map(|item| {
            let mol = new_kmol
                .get(&item.raw_name)
                .map(|kmol| Unit::Mole.from_si(*kmol))
                .unwrap_or(item.mol);
            FeedItemDto {
                raw_name: item.raw_name.clone(),
                mol,
            }
        })
        .collect();
    let (new_state, _) = build_feed_state(&tc.catalog, t1_k, p1_pa, &new_feed)?;
    let dto = phi_dto(&tc.catalog, &new_state);
    Ok((new_feed, dto))
}

/// Evaluate exact variable-cp(T) ideal-gas frozen mixture state via gaseq_domain::thermo::evaluate_nasa7.
pub fn eval_frozen_mixture(
    items: &[(CatalogSpecies, f64)],
    t_k: f64,
    p_pa: f64,
) -> Result<ThermoStateDto, String> {
    if !t_k.is_finite() || t_k <= 0.0 {
        return Err(format!("Temperature {t_k} K must be > 0"));
    }
    if !p_pa.is_finite() || p_pa <= 0.0 {
        return Err(format!("Pressure {p_pa} Pa must be > 0"));
    }
    let n_tot: f64 = items.iter().map(|(_, n)| *n).sum();
    if !n_tot.is_finite() || n_tot <= 0.0 {
        return Err("Total feed amount must be finite and positive".to_string());
    }
    let mut mw_mix = 0.0;
    let mut cp_molar_mix = 0.0;
    let mut h_molar_mix = 0.0;
    let mut s_molar_mix = 0.0;

    for (sp, n_i) in items {
        let x_i = *n_i / n_tot;
        if x_i <= 0.0 {
            continue;
        }
        let tv = evaluate_nasa7(sp, t_k, None).map_err(|e| e.to_string())?;
        let p_partial = x_i * p_pa;
        let s_i = gaseq_domain::ideal_gas_reference_entropy(
            tv.s_molar_std,
            sp.reference_pressure.si(),
            p_partial,
        )
        .map_err(|e| e.to_string())?;
        mw_mix += x_i * sp.molecular_weight.si();
        cp_molar_mix += x_i * tv.cp_molar;
        h_molar_mix += x_i * tv.h_molar;
        s_molar_mix += x_i * s_i;
    }

    let r_spec = GAS_CONSTANT_SI / mw_mix; // J/(kg·K)
    let cp_j = cp_molar_mix / mw_mix;
    let cv_j = cp_j - r_spec;
    if cv_j <= 0.0 || !cv_j.is_finite() {
        return Err(format!("Non-physical cv = {cv_j} J/(kg·K) at T = {t_k} K"));
    }
    let gamma = cp_j / cv_j;
    let h_j = h_molar_mix / mw_mix;
    let u_j = h_j - r_spec * t_k;
    let s_j = s_molar_mix / mw_mix;
    let v = r_spec * t_k / p_pa;
    let rho = 1.0 / v;
    let a = (gamma * r_spec * t_k).sqrt();

    Ok(ThermoStateDto {
        t_k,
        p_pa,
        rho_kg_m3: rho,
        v_m3_kg: v,
        h_kj_kg: h_j / 1000.0,
        u_kj_kg: u_j / 1000.0,
        s_kj_kg_k: s_j / 1000.0,
        mw_kg_kmol: mw_mix,
        cp_kj_kg_k: cp_j / 1000.0,
        cv_kj_kg_k: cv_j / 1000.0,
        cp_cv: gamma,
        gamma_s: gamma,
        a_m_s: a,
        total_mol: Unit::Mole.from_si(n_tot),
    })
}

/// Build continuous NASA-7 temperature segments respecting species mid-point breakpoints.
fn temperature_segments(items: &[(CatalogSpecies, f64)]) -> Result<Vec<(f64, f64)>, String> {
    let refs: Vec<&CatalogSpecies> = items.iter().map(|(s, _)| s).collect();
    let domain = temperature_domain(refs.iter().copied()).map_err(|e| e.to_string())?;
    let mut knots = vec![domain.lower, domain.upper];
    for sp in &refs {
        let [lo, mid, hi] = species_range(sp).map_err(|e| e.to_string())?;
        if mid > domain.lower && mid < domain.upper && mid != lo && mid != hi {
            knots.push(mid);
        }
    }
    knots.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    knots.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    Ok(knots.windows(2).map(|w| (w[0], w[1])).collect())
}

fn element_balances(items: &[(CatalogSpecies, f64)]) -> Vec<ElementBalanceDto> {
    let all_elems = [
        Element::C,
        Element::H,
        Element::O,
        Element::N,
        Element::Ar,
        Element::He,
    ];
    all_elems
        .iter()
        .filter_map(|e| {
            let total: f64 = items
                .iter()
                .map(|(sp, kmol)| f64::from(sp.atoms.get(e).copied().unwrap_or(0)) * kmol)
                .sum();
            if total > 0.0 || matches!(e, Element::C | Element::H | Element::O | Element::N) {
                Some(ElementBalanceDto {
                    element: format!("{e:?}"),
                    in_kmol: total,
                    out_kmol: total,
                    residual_kmol: 0.0,
                })
            } else {
                None
            }
        })
        .collect()
}

fn is_exact_b05(req: &SolveRequest) -> bool {
    if req.mode != "HP" || req.frozen {
        return false;
    }
    if (req.t1_k - 298.15).abs() > 1e-6 || (req.p1_pa - 100_000.0).abs() > 1e-3 {
        return false;
    }
    let p2 = req.target_p2_pa.unwrap_or(req.p1_pa);
    if (p2 - 100_000.0).abs() > 1e-3 {
        return false;
    }
    if !req.disabled_products.is_empty() {
        return false;
    }
    let mut map: BTreeMap<&str, f64> = BTreeMap::new();
    for item in &req.feed {
        if item.mol > 0.0 {
            *map.entry(item.raw_name.as_str()).or_insert(0.0) += item.mol;
        }
    }
    map.len() == 3
        && map.get("CH4").is_some_and(|v| (v - 1.0).abs() < 1e-9)
        && map.get("O2").is_some_and(|v| (v - 2.0).abs() < 1e-9)
        && map.get("N2").is_some_and(|v| (v - 7.52).abs() < 1e-9)
}

pub fn solve_request(req: &SolveRequest) -> SolveResponse {
    let start = std::time::Instant::now();
    let input_json = serde_json::to_string(req).unwrap_or_default();
    let input_hash = sha256::hex_digest(input_json.as_bytes());

    let (tc, _) = match load_catalog_raw(&req.catalog_id) {
        Ok(c) => c,
        Err(e) => return error_response(req, "", &input_hash, e, start),
    };
    let (feed_state, resolved) = match build_feed_state(&tc.catalog, req.t1_k, req.p1_pa, &req.feed)
    {
        Ok(v) => v,
        Err(e) => return error_response(req, &tc.catalog.hash, &input_hash, e, start),
    };
    let phi = phi_dto(&tc.catalog, &feed_state);

    let initial = match eval_frozen_mixture(&resolved, req.t1_k, req.p1_pa) {
        Ok(s) => s,
        Err(e) => return error_response(req, &tc.catalog.hash, &input_hash, e, start),
    };
    let n_tot: f64 = resolved.iter().map(|(_, n)| *n).sum();
    let frozen_products: Vec<B05Product> = {
        let mut p: Vec<B05Product> = resolved
            .iter()
            .map(|(sp, kmol)| B05Product {
                raw_name: sp.raw_name.clone(),
                mole_fraction: kmol / n_tot,
            })
            .collect();
        p.sort_by(|a, b| {
            b.mole_fraction
                .partial_cmp(&a.mole_fraction)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        p
    };

    // Equilibrium branch (W3-T2 Cantera backend not linked in W3 UI spike)
    if !req.frozen {
        if is_exact_b05(req) {
            if let Ok(b05) = load_b05_reference() {
                let mut diags = vec![
                    format!(
                        "B05 CEA2 reference loaded ({}, SHA-256 verified={})",
                        b05.file_name, b05.sha256_verified
                    ),
                    format!(
                        "Feed properties computed live via gaseq-domain NASA-7 ({})",
                        tc.catalog.id
                    ),
                    "W3-T2 Cantera 3.2 backend merge pending: live equilibrium recalculation is intentionally decoupled from W3 UI shell.".to_string(),
                ];
                for w in &b05.warnings {
                    diags.push(w.clone());
                }
                let final_state = ThermoStateDto {
                    t_k: b05.t_k,
                    p_pa: b05.p_pa,
                    rho_kg_m3: b05.rho_kg_m3,
                    v_m3_kg: 1.0 / b05.rho_kg_m3,
                    h_kj_kg: b05.h_kj_kg,
                    u_kj_kg: b05.u_kj_kg,
                    s_kj_kg_k: b05.s_kj_kg_k,
                    mw_kg_kmol: b05.mw_kg_kmol,
                    cp_kj_kg_k: b05.cp_kj_kg_k,
                    cv_kj_kg_k: f64::NAN,
                    cp_cv: f64::NAN,
                    gamma_s: b05.gamma_s,
                    a_m_s: b05.sound_speed_m_s,
                    total_mol: initial.total_mol * (initial.mw_kg_kmol / b05.mw_kg_kmol),
                };
                return SolveResponse {
                    ok: true,
                    status_label: "Solved · B05 Ref".to_string(),
                    source_label: "CEA2 · HP".to_string(),
                    method_label: "CEA2 B05 Ref / NASA-7 Feed".to_string(),
                    solver_path: "Reference Snapshot (B05)".to_string(),
                    mode: req.mode.clone(),
                    frozen: false,
                    equilibrium_pending: false,
                    is_b05_reference: true,
                    message: format!(
                        "B05 CEA2 reference · T₂ = {:.2} K · ITN {} (Cantera 3.2 merge pending for live edits)",
                        b05.t_k, b05.iterations
                    ),
                    elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                    catalog_hash: tc.catalog.hash,
                    input_hash,
                    phi,
                    initial,
                    final_state: Some(final_state),
                    products: b05.products,
                    residual_name: "Element residuals".to_string(),
                    residual_value: None,
                    residual_unit: "Not reported (CEA printout)".to_string(),
                    target_cr: None,
                    target_v_ratio: None,
                    p_ratio: Some(1.0),
                    delta_t_k: Some(b05.t_k - req.t1_k),
                    element_balances: Vec::new(), // Honest: CEA2 printout lacks raw element residual vector
                    const_gamma_compare: None,
                    diagnostics: diags,
                };
            }
        }
        return SolveResponse {
            ok: false,
            status_label: "Backend Pending".to_string(),
            source_label: "W3-T2 Pending".to_string(),
            method_label: "Cantera 3.2 merge pending".to_string(),
            solver_path: "Equilibrium requires W3-T2 backend".to_string(),
            mode: req.mode.clone(),
            frozen: false,
            equilibrium_pending: true,
            is_b05_reference: false,
            message: "W3-T2 Cantera 3.2 backend merge pending · enable Frozen for live variable-cp(T) NASA-7 solving, or Restore B05 for the CEA2 HP reference snapshot.".to_string(),
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            catalog_hash: tc.catalog.hash,
            input_hash,
            phi,
            initial,
            final_state: None,
            products: Vec::new(),
            residual_name: "N/A".to_string(),
            residual_value: None,
            residual_unit: "".to_string(),
            target_cr: req.target_cr,
            target_v_ratio: req.target_v_ratio,
            p_ratio: None,
            delta_t_k: None,
            element_balances: Vec::new(),
            const_gamma_compare: None,
            diagnostics: vec![
                "W3-UI-IMPL is strictly isolated from crates/gaseq-backend-cantera (parallel W3-T2 work).".to_string(),
                "Live equilibrium solves for modified/non-B05 states are intentionally blocked rather than faked.".to_string(),
                "Toggle Frozen = ON to run the real gaseq-domain variable-cp(T) NASA-7 solver for TP/HP/UV/SP/SV(CR).".to_string(),
            ],
        };
    }

    // Frozen branch: REAL variable-cp(T) NASA-7 solver via gaseq-domain!
    let segments = match temperature_segments(&resolved) {
        Ok(s) => s,
        Err(e) => return error_response(req, &tc.catalog.hash, &input_hash, e, start),
    };
    let r_spec = GAS_CONSTANT_SI / initial.mw_kg_kmol;
    let opts = RootOptions {
        x_relative: 1e-11,
        residual: 1e-10,
    };

    let solve_res: Result<
        (
            ThermoStateDto,
            &'static str,
            f64,
            &'static str,
            Option<f64>,
            Option<f64>,
            Option<ConstGammaCompareDto>,
        ),
        String,
    > = match req.mode.as_str() {
        "TP" => {
            let t2 = req.target_t2_k.unwrap_or(req.t1_k);
            let p2 = req.target_p2_pa.unwrap_or(req.p1_pa);
            eval_frozen_mixture(&resolved, t2, p2).map(|st| {
                let res = (st.t_k - t2).abs();
                (st, "|T₂ − T_target|", res, "K", None, None, None)
            })
        }
        "HP" => {
            let p2 = req.target_p2_pa.unwrap_or(req.p1_pa);
            let h1 = initial.h_kj_kg;
            let h_scale = h1.abs().max(1.0);
            bounded_brent(
                &segments,
                RootOptions {
                    x_relative: opts.x_relative,
                    residual: 1e-9 * h_scale,
                },
                |t| {
                    eval_frozen_mixture(&resolved, t, p2)
                        .map(|s| s.h_kj_kg - h1)
                        .map_err(|m| gaseq_domain::Error::new(gaseq_domain::ErrorKind::OutOfRange, m))
                },
            )
            .map_err(|e| e.to_string())
            .and_then(|t2| {
                let st = eval_frozen_mixture(&resolved, t2, p2)?;
                let res = (st.h_kj_kg - h1).abs();
                Ok((st, "|h₂ − h₁|", res, "kJ/kg", None, None, None))
            })
        }
        "UV" => {
            let vr = req.target_v_ratio.unwrap_or(1.0);
            if !vr.is_finite() || vr <= 0.0 {
                Err("UV target V₂/V₁ must be finite and > 0".to_string())
            } else {
                let v2 = initial.v_m3_kg * vr;
                let u1 = initial.u_kj_kg;
                let u_scale = u1.abs().max(1.0);
                bounded_brent(
                    &segments,
                    RootOptions {
                        x_relative: opts.x_relative,
                        residual: 1e-9 * u_scale,
                    },
                    |t| {
                        let p_t = r_spec * t / v2;
                        eval_frozen_mixture(&resolved, t, p_t)
                            .map(|s| s.u_kj_kg - u1)
                            .map_err(|m| {
                                gaseq_domain::Error::new(gaseq_domain::ErrorKind::OutOfRange, m)
                            })
                    },
                )
                .map_err(|e| e.to_string())
                .and_then(|t2| {
                    let p2 = r_spec * t2 / v2;
                    let st = eval_frozen_mixture(&resolved, t2, p2)?;
                    let res = (st.u_kj_kg - u1).abs();
                    Ok((st, "|u₂ − u₁|", res, "kJ/kg", Some(1.0 / vr), Some(vr), None))
                })
            }
        }
        "SP" => {
            let p2 = req.target_p2_pa.unwrap_or(req.p1_pa);
            let s1 = initial.s_kj_kg_k;
            let s_scale = s1.abs().max(1.0);
            bounded_brent(
                &segments,
                RootOptions {
                    x_relative: opts.x_relative,
                    residual: 1e-10 * s_scale,
                },
                |t| {
                    eval_frozen_mixture(&resolved, t, p2)
                        .map(|s| s.s_kj_kg_k - s1)
                        .map_err(|m| gaseq_domain::Error::new(gaseq_domain::ErrorKind::OutOfRange, m))
                },
            )
            .map_err(|e| e.to_string())
            .and_then(|t2| {
                let st = eval_frozen_mixture(&resolved, t2, p2)?;
                let res = (st.s_kj_kg_k - s1).abs();
                let pr = p2 / req.p1_pa;
                let g1 = initial.gamma_s;
                let t2_cg = req.t1_k * pr.powf((g1 - 1.0) / g1);
                let cmp = ConstGammaCompareDto {
                    gamma1: g1,
                    t2_const_gamma_k: t2_cg,
                    p2_const_gamma_pa: p2,
                    dt_diff_k: st.t_k - t2_cg,
                    dp_rel_pct: 0.0,
                };
                Ok((st, "|s₂ − s₁|", res, "kJ/(kg·K)", None, None, Some(cmp)))
            })
        }
        "SV" => {
            let cr = req
                .target_cr
                .or_else(|| req.target_v_ratio.map(|vr| 1.0 / vr))
                .unwrap_or(1.0);
            if !cr.is_finite() || cr <= 0.0 {
                Err("SV compression ratio CR = V₁/V₂ must be finite and > 0".to_string())
            } else {
                let v2 = initial.v_m3_kg / cr;
                let s1 = initial.s_kj_kg_k;
                let s_scale = s1.abs().max(1.0);
                bounded_brent(
                    &segments,
                    RootOptions {
                        x_relative: opts.x_relative,
                        residual: 1e-10 * s_scale,
                    },
                    |t| {
                        let p_t = r_spec * t / v2;
                        eval_frozen_mixture(&resolved, t, p_t)
                            .map(|s| s.s_kj_kg_k - s1)
                            .map_err(|m| {
                                gaseq_domain::Error::new(gaseq_domain::ErrorKind::OutOfRange, m)
                            })
                    },
                )
                .map_err(|e| e.to_string())
                .and_then(|t2| {
                    let p2 = r_spec * t2 / v2;
                    let st = eval_frozen_mixture(&resolved, t2, p2)?;
                    let res = (st.s_kj_kg_k - s1).abs();
                    let g1 = initial.gamma_s;
                    let t2_cg = req.t1_k * cr.powf(g1 - 1.0);
                    let p2_cg = req.p1_pa * cr.powf(g1);
                    let cmp = ConstGammaCompareDto {
                        gamma1: g1,
                        t2_const_gamma_k: t2_cg,
                        p2_const_gamma_pa: p2_cg,
                        dt_diff_k: st.t_k - t2_cg,
                        dp_rel_pct: (st.p_pa - p2_cg) / p2_cg * 100.0,
                    };
                    Ok((
                        st,
                        "|s₂ − s₁|",
                        res,
                        "kJ/(kg·K)",
                        Some(cr),
                        Some(1.0 / cr),
                        Some(cmp),
                    ))
                })
            }
        }
        other => Err(format!("Unsupported problem type: {other}")),
    };

    match solve_res {
        Ok((final_state, res_name, res_val, res_unit, out_cr, out_vr, cmp)) => {
            let p_ratio = final_state.p_pa / initial.p_pa;
            let v_ratio = final_state.v_m3_kg / initial.v_m3_kg;
            let cr_val = out_cr.or_else(|| Some(1.0 / v_ratio));
            let dt = final_state.t_k - initial.t_k;
            let mut diags = vec![
                format!(
                    "gaseq-domain NASA-7 variable-cp(T) Frozen {} solver converged",
                    req.mode
                ),
                format!("Catalog: {} (SHA-256 {})", tc.catalog.id, &tc.catalog.hash[..16]),
                format!("Residual: {res_name} = {res_val:.3e} {res_unit}"),
                format!(
                    "ΔT = {:+.2} K · P₂/P₁ = {:.4} · V₂/V₁ = {:.4} · CR = {:.4}",
                    dt,
                    p_ratio,
                    v_ratio,
                    cr_val.unwrap_or(1.0)
                ),
            ];
            if let Some(c) = &cmp {
                diags.push(format!(
                    "vs const-γ₁ ({:.4}): T₂_const = {:.2} K (Δ = {:+.2} K), P₂_const = {:.4} bar ({:+.2}%)",
                    c.gamma1,
                    c.t2_const_gamma_k,
                    c.dt_diff_k,
                    c.p2_const_gamma_pa / 100_000.0,
                    c.dp_rel_pct
                ));
            }
            SolveResponse {
                ok: true,
                status_label: format!("Solved · Frozen {}", req.mode),
                source_label: format!("NASA-7 · {} Frozen", req.mode),
                method_label: "gaseq-domain var-cp(T)".to_string(),
                solver_path: format!("bounded_brent · NASA-7 Frozen {}", req.mode),
                mode: req.mode.clone(),
                frozen: true,
                equilibrium_pending: false,
                is_b05_reference: false,
                message: format!(
                    "Frozen {} · T₂ = {:.2} K · P₂ = {:.4} bar · {} = {:.2e} {}",
                    req.mode,
                    final_state.t_k,
                    final_state.p_pa / 100_000.0,
                    res_name,
                    res_val,
                    res_unit
                ),
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                catalog_hash: tc.catalog.hash,
                input_hash,
                phi,
                initial,
                final_state: Some(final_state),
                products: frozen_products,
                residual_name: res_name.to_string(),
                residual_value: Some(res_val),
                residual_unit: res_unit.to_string(),
                target_cr: cr_val,
                target_v_ratio: out_vr.or(Some(v_ratio)),
                p_ratio: Some(p_ratio),
                delta_t_k: Some(dt),
                element_balances: element_balances(&resolved),
                const_gamma_compare: cmp,
                diagnostics: diags,
            }
        }
        Err(msg) => error_response(req, &tc.catalog.hash, &input_hash, msg, start),
    }
}

fn error_response(
    req: &SolveRequest,
    catalog_hash: &str,
    input_hash: &str,
    msg: String,
    start: std::time::Instant,
) -> SolveResponse {
    SolveResponse {
        ok: false,
        status_label: "Error".to_string(),
        source_label: "Solver Error".to_string(),
        method_label: "gaseq-domain".to_string(),
        solver_path: "Rejected".to_string(),
        mode: req.mode.clone(),
        frozen: req.frozen,
        equilibrium_pending: false,
        is_b05_reference: false,
        message: msg.clone(),
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        catalog_hash: catalog_hash.to_string(),
        input_hash: input_hash.to_string(),
        phi: PhiDto {
            status: "Undefined".to_string(),
            value: None,
            suggestions: vec![],
            can_set_phi: false,
        },
        initial: ThermoStateDto {
            t_k: req.t1_k,
            p_pa: req.p1_pa,
            rho_kg_m3: f64::NAN,
            v_m3_kg: f64::NAN,
            h_kj_kg: f64::NAN,
            u_kj_kg: f64::NAN,
            s_kj_kg_k: f64::NAN,
            mw_kg_kmol: f64::NAN,
            cp_kj_kg_k: f64::NAN,
            cv_kj_kg_k: f64::NAN,
            cp_cv: f64::NAN,
            gamma_s: f64::NAN,
            a_m_s: f64::NAN,
            total_mol: 0.0,
        },
        final_state: None,
        products: Vec::new(),
        residual_name: "Error".to_string(),
        residual_value: None,
        residual_unit: "".to_string(),
        target_cr: req.target_cr,
        target_v_ratio: req.target_v_ratio,
        p_ratio: None,
        delta_t_k: None,
        element_balances: Vec::new(),
        const_gamma_compare: None,
        diagnostics: vec![msg],
    }
}

/// RFC 4180 + formula-injection guarded CSV/TSV cell encoder.
pub fn encode_delimited_cell(raw: &str, delim: char) -> String {
    let guarded = if raw
        .as_bytes()
        .first()
        .is_some_and(|b| matches!(*b, b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r'))
        && raw.parse::<f64>().is_err()
    {
        format!("'{raw}")
    } else {
        raw.to_string()
    };
    if delim == ',' && guarded.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else if delim == '\t' && guarded.contains(['\t', '\r', '\n', '"']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b05_feed() -> Vec<FeedItemDto> {
        vec![
            FeedItemDto {
                raw_name: "CH4".to_string(),
                mol: 1.0,
            },
            FeedItemDto {
                raw_name: "O2".to_string(),
                mol: 2.0,
            },
            FeedItemDto {
                raw_name: "N2".to_string(),
                mol: 7.52,
            },
        ]
    }

    #[test]
    fn loads_nasa22_with_acetylene_and_he() {
        let dto = load_catalog_dto("nasa22_gas_he.yaml").expect("load nasa22");
        assert_eq!(dto.species_count, 22);
        let c2h2 = dto
            .species
            .iter()
            .find(|s| s.raw_name == "C2H2,acetylene")
            .expect("comma name preserved");
        assert_eq!(c2h2.zh, "乙炔");
        let he = dto
            .species
            .iter()
            .find(|s| s.raw_name == "He")
            .expect("He present");
        assert!(he.single_range);
        assert_eq!(he.ranges, vec![200.0, 6000.0]);
    }

    #[test]
    fn parses_and_verifies_b05_cea_reference() {
        let b05 = load_b05_reference().expect("load B05");
        assert!(b05.sha256_verified, "SHA mismatch: {}", b05.sha256);
        assert_eq!(b05.iterations, 14);
        assert_eq!(b05.products.len(), 15);
        assert!((b05.t_k - 2224.78).abs() < 1e-6);
        assert!((b05.gamma_s - 1.1853).abs() < 1e-6);
        assert!(b05.below_trace_species.contains(&"C2H2,acetylene".to_string()));
    }

    #[test]
    fn solves_b05_sv_cr10_frozen_variable_cp() {
        let req = SolveRequest {
            catalog_id: "nasa22_gas_he.yaml".to_string(),
            mode: "SV".to_string(),
            frozen: true,
            t1_k: 298.15,
            p1_pa: 100_000.0,
            target_t2_k: None,
            target_p2_pa: None,
            target_v_ratio: Some(0.1),
            target_cr: Some(10.0),
            feed: b05_feed(),
            disabled_products: vec![],
        };
        let res = solve_request(&req);
        assert!(res.ok, "SV CR=10 failed: {}", res.message);
        let s1 = &res.initial;
        let s2 = res.final_state.as_ref().expect("final state");
        let ds = (s2.s_kj_kg_k - s1.s_kj_kg_k).abs();
        let cr_actual = s1.v_m3_kg / s2.v_m3_kg;
        assert!(ds < 1e-8, "entropy residual too large: {ds:e}");
        assert!((cr_actual - 10.0).abs() < 1e-9, "CR mismatch: {cr_actual}");
        let cmp = res.const_gamma_compare.as_ref().expect("const gamma cmp");
        println!(
            "SV CR=10 Frozen (CH4+2O2+7.52N2 @ 298.15K, 1bar): T2={:.4} K, P2={:.4} bar ({:.2} Pa), v2={:.6} m3/kg, rho2={:.6} kg/m3, s1={:.8}, s2={:.8}, |ds|={:.3e} kJ/(kg·K), cp1={:.6}, cp2={:.6}, g1={:.6}, g2={:.6}, a1={:.4}, a2={:.4}",
            s2.t_k,
            s2.p_pa / 1e5,
            s2.p_pa,
            s2.v_m3_kg,
            s2.rho_kg_m3,
            s1.s_kj_kg_k,
            s2.s_kj_kg_k,
            ds,
            s1.cp_kj_kg_k,
            s2.cp_kj_kg_k,
            s1.gamma_s,
            s2.gamma_s,
            s1.a_m_s,
            s2.a_m_s,
        );
        println!(
            "vs const-gamma1 ({:.6}): T2_const={:.4} K (diff={:+.4} K), P2_const={:.4} bar ({:+.3}%)",
            cmp.gamma1,
            cmp.t2_const_gamma_k,
            cmp.dt_diff_k,
            cmp.p2_const_gamma_pa / 1e5,
            cmp.dp_rel_pct
        );
        // Variable cp increases with T, so true T2 MUST be strictly lower than constant-gamma1 estimate!
        assert!(s2.t_k < cmp.t2_const_gamma_k);
        assert!(s2.cp_kj_kg_k > s1.cp_kj_kg_k);
        assert!(s2.gamma_s < s1.gamma_s);
    }

    #[test]
    fn solves_all_five_frozen_modes() {
        for mode in ["TP", "HP", "UV", "SP", "SV"] {
            let req = SolveRequest {
                catalog_id: "nasa22_gas_he.yaml".to_string(),
                mode: mode.to_string(),
                frozen: true,
                t1_k: 298.15,
                p1_pa: 100_000.0,
                target_t2_k: Some(600.0),
                target_p2_pa: Some(1_000_000.0),
                target_v_ratio: Some(0.5),
                target_cr: Some(10.0),
                feed: b05_feed(),
                disabled_products: vec![],
            };
            let res = solve_request(&req);
            assert!(res.ok, "{mode} failed: {}", res.message);
            let r = res.residual_value.expect("residual");
            assert!(r < 1e-7, "{mode} residual {r:e}");
        }
    }

    #[test]
    fn phi_and_set_phi_work_via_gaseq_domain() {
        let (feed2, phi2) =
            compute_set_phi("nasa22_gas_he.yaml", 298.15, 100_000.0, &b05_feed(), 0.8)
                .expect("set_phi");
        assert!((phi2.value.unwrap() - 0.8).abs() < 1e-12);
        assert!((feed2[0].mol - 0.8).abs() < 1e-12);
        assert!((feed2[1].mol - 2.0).abs() < 1e-12);
        assert!((feed2[2].mol - 7.52).abs() < 1e-12);
    }

    #[test]
    fn csv_tsv_preserves_comma_names_and_negatives() {
        assert_eq!(
            encode_delimited_cell("C2H2,acetylene", ','),
            "\"C2H2,acetylene\""
        );
        assert_eq!(encode_delimited_cell("C2H2,acetylene", '\t'), "C2H2,acetylene");
        assert_eq!(encode_delimited_cell("-256.6167", ','), "-256.6167");
        assert_eq!(encode_delimited_cell("-1.23e-9", ','), "-1.23e-9");
        assert_eq!(encode_delimited_cell("=SUM(A1)", ','), "'=SUM(A1)");
    }
}
