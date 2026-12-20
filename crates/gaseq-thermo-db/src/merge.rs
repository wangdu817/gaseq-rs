//! Multi-catalog selection, merging, priority ordering, per-species conflict
//! arbitration, curve comparison sampling, deterministic `merged_catalog_hash`,
//! and Cantera 3.2.0 thermo-only YAML export.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::nasa7::{CP_JUMP_LIMIT, H_JUMP_LIMIT, S_JUMP_LIMIT, evaluate_entry};
use crate::types::{
    CatalogMode, CatalogSource, EntryStatus, FilterMode, OverrideSpec, ParsedCatalog,
    ThermoDbError, ThermoDbErrorKind, ThermoEntry,
};
use gaseq_domain::sha256::hex_digest;

/// Default temperature grid (K) for conflict quantification and UI curves (298.15–3000 K).
pub const CONFLICT_SAMPLE_TEMPS_K: [f64; 9] = [
    298.15, 400.0, 600.0, 800.0, 1000.0, 1500.0, 2000.0, 2500.0, 3000.0,
];

/// Default conservative alias table connecting known identical species names across
/// NASA-22, C3Mech V4.2.0, and Burcat.
///
/// Crucially, `C2H2 Vinylidene` is NEVER mapped to `C2H2`.
pub fn default_alias_table() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("AR".to_string(), "Ar".to_string());
    m.insert("HE".to_string(), "He".to_string());
    m.insert("C2H2,acetylene".to_string(), "C2H2".to_string());
    m.insert("C2H2,ACETYLENE".to_string(), "C2H2".to_string());
    m
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThermoSample {
    pub cp_r: f64,
    pub h_rt: f64,
    pub s_r: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThermoDelta {
    pub dcp_r: f64,
    pub dh_rt: f64,
    pub ds_r: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CurvePoint {
    pub t_k: f64,
    pub values_by_source: BTreeMap<String, ThermoSample>,
    pub delta_vs_winner: BTreeMap<String, ThermoDelta>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConflictCandidate {
    pub source_id: String,
    pub entry_id: String,
    pub raw_name: String,
    pub note: String,
    pub record_sha256: String,
    pub status: EntryStatus,
    pub t_low: f64,
    pub t_mid: f64,
    pub t_high: f64,
    pub max_dcp_vs_winner: f64,
    pub max_dh_vs_winner: f64,
    pub max_ds_vs_winner: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpeciesConflict {
    pub species_key: String,
    pub winner_source_id: String,
    pub winner_entry_id: String,
    pub overridden: bool,
    pub candidates: Vec<ConflictCandidate>,
    pub max_dcp_r: f64,
    pub max_dh_rt: f64,
    pub max_ds_r: f64,
    pub significant: bool,
    pub curve_points: Vec<CurvePoint>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConflictReport {
    pub conflicts: Vec<SpeciesConflict>,
    pub significant_count: usize,
    pub exact_count: usize,
    pub quarantined_excluded_count: usize,
    pub parse_error_excluded_count: usize,
    pub phase_or_ion_excluded_count: usize,
}

impl ConflictReport {
    pub fn find(&self, species_key: &str) -> Option<&SpeciesConflict> {
        let up = species_key.to_ascii_uppercase();
        self.conflicts
            .iter()
            .find(|c| c.species_key.to_ascii_uppercase() == up)
    }
}

#[derive(Clone, Debug)]
pub struct MergedCatalog {
    pub mode: CatalogMode,
    pub filter: FilterMode,
    pub entries: BTreeMap<String, ThermoEntry>,
    pub active_entries_ordered: Vec<ThermoEntry>,
    pub source_manifests: Vec<CatalogSource>,
    pub conflict_report: ConflictReport,
    pub merged_catalog_hash: String,
}

/// Resolve a species `canonical_key` through the explicit alias table (case-insensitive).
fn resolve_alias_key(
    canonical_key: &str,
    alias_table: &BTreeMap<String, String>,
) -> String {
    if let Some(mapped) = alias_table.get(canonical_key) {
        return mapped.clone();
    }
    let up = canonical_key.to_ascii_uppercase();
    for (k, v) in alias_table {
        if k.to_ascii_uppercase() == up {
            return v.clone();
        }
    }
    canonical_key.to_string()
}

fn passes_filter(entry: &ThermoEntry, filter: &FilterMode) -> bool {
    match filter {
        FilterMode::All => true,
        FilterMode::IdealNeutralGas => entry.phase.is_gas() && !entry.is_ion,
        FilterMode::IncludeCondensed { allow_species } => {
            if entry.is_ion {
                return false;
            }
            if entry.phase.is_gas() {
                return true;
            }
            if entry.phase.is_condensed() {
                let up = entry.canonical_key.to_ascii_uppercase();
                return allow_species
                    .iter()
                    .any(|s| s.to_ascii_uppercase() == up);
            }
            false
        }
    }
}

/// Select a single representative entry per `(source, species_key)` when a source
/// contains exact duplicates (e.g. C3Mech V4.2.0's 49 duplicate species names).
/// Prefers non-quarantined entries, then earliest occurrence (deterministic).
fn pick_preferred_entry<'a>(candidates: &[&'a ThermoEntry]) -> &'a ThermoEntry {
    let mut best = candidates[0];
    let rank = |e: &ThermoEntry| -> (u8, u8, usize) {
        let status_rank = match e.status {
            EntryStatus::Clean => 0,
            EntryStatus::Warning => 1,
            EntryStatus::Quarantined => 2,
            EntryStatus::ParseError => 3,
        };
        let note_rank = if e.note.is_empty() {
            0
        } else if e.note.to_ascii_uppercase().contains("REF ELEMENT") {
            1
        } else if e.note.to_ascii_uppercase().contains("RRHO") {
            2
        } else {
            3
        };
        (status_rank, note_rank, e.source_line.unwrap_or(usize::MAX))
    };
    for &c in &candidates[1..] {
        if rank(c) < rank(best) {
            best = c;
        }
    }
    best
}

/// Compute deterministic `merged_catalog_hash` (SHA-256) over merge mode parameters
/// and canonically sorted `(species_key, source_id, entry_id, record_sha256)` tuples.
pub fn compute_merged_catalog_hash(
    mode: &CatalogMode,
    filter: &FilterMode,
    active_entries: &BTreeMap<String, ThermoEntry>,
) -> String {
    let mut buf = Vec::with_capacity(active_entries.len() * 96 + 256);
    buf.extend_from_slice(b"gaseq-rs.merged-catalog.v2\0");

    match mode {
        CatalogMode::Single { source_id } => {
            buf.extend_from_slice(b"mode:single\0");
            push_str(&mut buf, source_id);
        }
        CatalogMode::Merged {
            priority_order,
            alias_table,
            per_species_override,
            allow_quarantined,
        } => {
            buf.extend_from_slice(b"mode:merged\0");
            buf.push(u8::from(*allow_quarantined));
            push_u64(&mut buf, priority_order.len() as u64);
            for s in priority_order {
                push_str(&mut buf, s);
            }
            push_u64(&mut buf, alias_table.len() as u64);
            for (k, v) in alias_table {
                push_str(&mut buf, k);
                push_str(&mut buf, v);
            }
            push_u64(&mut buf, per_species_override.len() as u64);
            for (k, ov) in per_species_override {
                push_str(&mut buf, k);
                push_str(&mut buf, &ov.source_id);
                push_str(&mut buf, ov.entry_id.as_deref().unwrap_or(""));
            }
        }
    }

    match filter {
        FilterMode::IdealNeutralGas => buf.extend_from_slice(b"filter:ideal_neutral_gas\0"),
        FilterMode::All => buf.extend_from_slice(b"filter:all\0"),
        FilterMode::IncludeCondensed { allow_species } => {
            buf.extend_from_slice(b"filter:include_condensed\0");
            push_u64(&mut buf, allow_species.len() as u64);
            for s in allow_species {
                push_str(&mut buf, s);
            }
        }
    }

    push_u64(&mut buf, active_entries.len() as u64);
    for (key, entry) in active_entries {
        push_str(&mut buf, key);
        push_str(&mut buf, &entry.source_id);
        push_str(&mut buf, &entry.entry_id);
        push_str(&mut buf, &entry.record_sha256);
    }

    hex_digest(&buf)
}

fn push_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn push_str(buf: &mut Vec<u8>, s: &str) {
    push_u64(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

/// Merge multiple parsed catalogs according to `CatalogMode` and `FilterMode`.
pub fn merge_catalogs(
    catalogs: &[&ParsedCatalog],
    mode: &CatalogMode,
    filter: &FilterMode,
) -> Result<MergedCatalog, ThermoDbError> {
    let mut by_source: BTreeMap<&str, &ParsedCatalog> = BTreeMap::new();
    for cat in catalogs {
        if by_source.insert(cat.source.id.as_str(), *cat).is_some() {
            return Err(ThermoDbError::new(
                ThermoDbErrorKind::MergeError,
                format!("duplicate catalog source_id '{}'", cat.source.id),
            ));
        }
    }

    let (ordered_sources, alias_table, overrides, allow_quarantined): (
        Vec<&ParsedCatalog>,
        BTreeMap<String, String>,
        BTreeMap<String, OverrideSpec>,
        bool,
    ) = match mode {
        CatalogMode::Single { source_id } => {
            let cat = by_source.get(source_id.as_str()).ok_or_else(|| {
                ThermoDbError::new(
                    ThermoDbErrorKind::NotFound,
                    format!("single mode source_id '{source_id}' not found"),
                )
            })?;
            (vec![*cat], BTreeMap::new(), BTreeMap::new(), false)
        }
        CatalogMode::Merged {
            priority_order,
            alias_table,
            per_species_override,
            allow_quarantined,
        } => {
            let mut list = Vec::new();
            let mut seen = BTreeSet::new();
            for sid in priority_order {
                if let Some(&cat) = by_source.get(sid.as_str()) {
                    if seen.insert(cat.source.id.as_str()) {
                        list.push(cat);
                    }
                }
            }
            if list.is_empty() {
                return Err(ThermoDbError::new(
                    ThermoDbErrorKind::MergeError,
                    "priority_order matched no provided catalogs",
                ));
            }
            (
                list,
                alias_table.clone(),
                per_species_override.clone(),
                *allow_quarantined,
            )
        }
    };

    let mut quarantined_excluded_count = 0usize;
    let mut parse_error_excluded_count = 0usize;
    let mut phase_or_ion_excluded_count = 0usize;

    // Group eligible entries by normalized merge key (case-insensitive) -> list of (source_rank, entry)
    // Preserve display key from highest-priority source (or alias target).
    let mut groups: BTreeMap<String, (String, BTreeMap<usize, Vec<&ThermoEntry>>)> =
        BTreeMap::new();

    for (src_rank, cat) in ordered_sources.iter().enumerate() {
        for entry in &cat.entries {
            if entry.status == EntryStatus::ParseError {
                parse_error_excluded_count += 1;
                continue;
            }
            if entry.status == EntryStatus::Quarantined && !allow_quarantined {
                quarantined_excluded_count += 1;
                continue;
            }
            if !passes_filter(entry, filter) {
                phase_or_ion_excluded_count += 1;
                continue;
            }
            let merged_label = resolve_alias_key(&entry.canonical_key, &alias_table);
            let group_key = merged_label.to_ascii_uppercase();
            let slot = groups
                .entry(group_key)
                .or_insert_with(|| (merged_label, BTreeMap::new()));
            slot.1.entry(src_rank).or_default().push(entry);
        }
    }

    let mut active_map: BTreeMap<String, ThermoEntry> = BTreeMap::new();
    let mut conflicts: Vec<SpeciesConflict> = Vec::new();
    let mut significant_count = 0usize;
    let mut exact_count = 0usize;

    for (group_key, (display_key, by_rank)) in &groups {
        let mut chosen_per_source: Vec<(usize, &ThermoEntry)> = Vec::with_capacity(by_rank.len());
        for (&rank, list) in by_rank {
            chosen_per_source.push((rank, pick_preferred_entry(list)));
        }
        chosen_per_source.sort_by_key(|(r, _)| *r);

        // Apply per_species_override if present (match case-insensitively on species key).
        let override_spec = overrides
            .iter()
            .find(|(k, _)| k.to_ascii_uppercase() == *group_key)
            .map(|(_, v)| v);

        let (winner, overridden) = if let Some(ov) = override_spec {
            let found = if let Some(ref eid) = ov.entry_id {
                chosen_per_source
                    .iter()
                    .find(|(_, e)| e.source_id == ov.source_id && &e.entry_id == eid)
                    .map(|(_, e)| *e)
                    .or_else(|| {
                        // Also allow overriding directly to a quarantined entry inside a source catalog
                        by_source.get(ov.source_id.as_str()).and_then(|cat| {
                            cat.find_by_entry_id(eid)
                        })
                    })
            } else {
                chosen_per_source
                    .iter()
                    .find(|(_, e)| e.source_id == ov.source_id)
                    .map(|(_, e)| *e)
            };
            let w = found.ok_or_else(|| {
                ThermoDbError::new(
                    ThermoDbErrorKind::NotFound,
                    format!(
                        "per_species_override for '{display_key}' references missing source '{}' / entry {:?}",
                        ov.source_id, ov.entry_id
                    ),
                )
            })?;
            (w, true)
        } else {
            (chosen_per_source[0].1, false)
        };

        active_map.insert(display_key.clone(), winner.clone());

        // Cross-source conflict report when >=2 sources provide this species.
        if chosen_per_source.len() >= 2 {
            let mut curve_points = Vec::with_capacity(CONFLICT_SAMPLE_TEMPS_K.len());
            let mut max_dcp_global = 0.0f64;
            let mut max_dh_global = 0.0f64;
            let mut max_ds_global = 0.0f64;
            let mut per_src_max: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();

            for &t in &CONFLICT_SAMPLE_TEMPS_K {
                let Some((w_cp, w_h, w_s)) = evaluate_entry(winner, t) else {
                    continue;
                };
                let mut values_by_source = BTreeMap::new();
                let mut delta_vs_winner = BTreeMap::new();
                values_by_source.insert(
                    winner.source_id.clone(),
                    ThermoSample {
                        cp_r: w_cp,
                        h_rt: w_h,
                        s_r: w_s,
                    },
                );
                for &(_, cand) in &chosen_per_source {
                    if cand.source_id == winner.source_id {
                        continue;
                    }
                    if let Some((cp, h, s)) = evaluate_entry(cand, t) {
                        values_by_source.insert(
                            cand.source_id.clone(),
                            ThermoSample {
                                cp_r: cp,
                                h_rt: h,
                                s_r: s,
                            },
                        );
                        let dcp = (cp - w_cp).abs();
                        let dh = (h - w_h).abs();
                        let ds = (s - w_s).abs();
                        delta_vs_winner.insert(
                            cand.source_id.clone(),
                            ThermoDelta {
                                dcp_r: cp - w_cp,
                                dh_rt: h - w_h,
                                ds_r: s - w_s,
                            },
                        );
                        max_dcp_global = max_dcp_global.max(dcp);
                        max_dh_global = max_dh_global.max(dh);
                        max_ds_global = max_ds_global.max(ds);
                        let rec = per_src_max
                            .entry(cand.source_id.clone())
                            .or_insert((0.0, 0.0, 0.0));
                        rec.0 = rec.0.max(dcp);
                        rec.1 = rec.1.max(dh);
                        rec.2 = rec.2.max(ds);
                    }
                }
                curve_points.push(CurvePoint {
                    t_k: t,
                    values_by_source,
                    delta_vs_winner,
                });
            }

            let significant = max_dcp_global > CP_JUMP_LIMIT
                || max_dh_global > H_JUMP_LIMIT
                || max_ds_global > S_JUMP_LIMIT;
            if significant {
                significant_count += 1;
            } else {
                exact_count += 1;
            }

            let candidates = chosen_per_source
                .iter()
                .map(|(_, e)| {
                    let (dc, dh, ds) = per_src_max
                        .get(&e.source_id)
                        .copied()
                        .unwrap_or((0.0, 0.0, 0.0));
                    ConflictCandidate {
                        source_id: e.source_id.clone(),
                        entry_id: e.entry_id.clone(),
                        raw_name: e.raw_name.clone(),
                        note: e.note.clone(),
                        record_sha256: e.record_sha256.clone(),
                        status: e.status,
                        t_low: e.t_low,
                        t_mid: e.t_mid,
                        t_high: e.t_high,
                        max_dcp_vs_winner: dc,
                        max_dh_vs_winner: dh,
                        max_ds_vs_winner: ds,
                    }
                })
                .collect();

            conflicts.push(SpeciesConflict {
                species_key: display_key.clone(),
                winner_source_id: winner.source_id.clone(),
                winner_entry_id: winner.entry_id.clone(),
                overridden,
                candidates,
                max_dcp_r: max_dcp_global,
                max_dh_rt: max_dh_global,
                max_ds_r: max_ds_global,
                significant,
                curve_points,
            });
        }
    }

    let merged_catalog_hash = compute_merged_catalog_hash(mode, filter, &active_map);
    let active_entries_ordered: Vec<ThermoEntry> = active_map.values().cloned().collect();
    let source_manifests: Vec<CatalogSource> = ordered_sources
        .iter()
        .map(|c| c.source.clone())
        .collect();

    Ok(MergedCatalog {
        mode: mode.clone(),
        filter: filter.clone(),
        entries: active_map,
        active_entries_ordered,
        source_manifests,
        conflict_report: ConflictReport {
            conflicts,
            significant_count,
            exact_count,
            quarantined_excluded_count,
            parse_error_excluded_count,
            phase_or_ion_excluded_count,
        },
        merged_catalog_hash,
    })
}

fn yaml_quote(s: &str) -> String {
    let needs_quote = s.is_empty()
        || s.contains([
            ',', ':', '#', '[', ']', '{', '}', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`',
            ' ', '\t', '+', '-', '(', ')',
        ])
        || matches!(
            s.to_ascii_uppercase().as_str(),
            "NO" | "YES" | "ON" | "OFF" | "TRUE" | "FALSE" | "NULL" | "N" | "Y" | "C" | "O" | "H"
        )
        || s.parse::<f64>().is_ok();
    if needs_quote {
        let escaped = s.replace('\'', "''");
        format!("'{escaped}'")
    } else {
        s.to_string()
    }
}

fn fmt_yaml_f64(v: f64) -> String {
    let norm = if v == 0.0 { 0.0 } else { v };
    let s = format!("{norm}");
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        format!("{s}.0")
    } else {
        s
    }
}

fn normalize_yaml_element(sym: &str) -> String {
    let up = sym.to_ascii_uppercase();
    match up.as_str() {
        "AR" => "Ar".to_string(),
        "HE" => "He".to_string(),
        "CL" => "Cl".to_string(),
        "BR" => "Br".to_string(),
        "SI" => "Si".to_string(),
        "AL" => "Al".to_string(),
        "FE" => "Fe".to_string(),
        "NE" => "Ne".to_string(),
        "KR" => "Kr".to_string(),
        "XE" => "Xe".to_string(),
        "NA" => "Na".to_string(),
        "MG" => "Mg".to_string(),
        "CA" => "Ca".to_string(),
        "LI" => "Li".to_string(),
        _ => sym.to_string(),
    }
}

/// Emit a valid, self-contained Cantera 3.2.0 thermo-only YAML string from a `MergedCatalog`.
///
/// Includes `source_id`, `entry_id`, and `record_sha256` comments on every species record
/// and exact shortest round-trip `f64` NASA-7 coefficients.
pub fn emit_cantera_yaml(
    merged: &MergedCatalog,
    phase_name: &str,
    species_subset: Option<&[&str]>,
) -> Result<String, ThermoDbError> {
    let selected: Vec<(&str, &ThermoEntry)> = match species_subset {
        Some(list) => {
            let mut v = Vec::with_capacity(list.len());
            for &name in list {
                let entry = merged
                    .entries
                    .get(name)
                    .or_else(|| {
                        let up = name.to_ascii_uppercase();
                        merged
                            .entries
                            .iter()
                            .find(|(k, _)| k.to_ascii_uppercase() == up)
                            .map(|(_, e)| e)
                    })
                    .ok_or_else(|| {
                        ThermoDbError::new(
                            ThermoDbErrorKind::NotFound,
                            format!("requested species '{name}' not in merged catalog"),
                        )
                    })?;
                v.push((name, entry));
            }
            v
        }
        None => merged
            .entries
            .iter()
            .map(|(k, e)| (k.as_str(), e))
            .collect(),
    };

    if selected.is_empty() {
        return Err(ThermoDbError::new(
            ThermoDbErrorKind::InvalidInput,
            "cannot emit Cantera YAML with zero species",
        ));
    }

    let mut gas_species: Vec<(&str, &ThermoEntry)> = Vec::new();
    let mut condensed_species: Vec<(&str, &ThermoEntry)> = Vec::new();
    let mut gas_elements = BTreeSet::new();
    let mut cond_elements = BTreeSet::new();

    for (name, entry) in &selected {
        if entry.phase.is_condensed() {
            condensed_species.push((*name, *entry));
            for el in entry.elements.keys() {
                cond_elements.insert(normalize_yaml_element(el));
            }
        } else {
            gas_species.push((*name, *entry));
            for el in entry.elements.keys() {
                gas_elements.insert(normalize_yaml_element(el));
            }
        }
    }

    let mut out = String::with_capacity(selected.len() * 512 + 512);
    let _ = writeln!(
        out,
        "description: Gaseq-RS merged thermo-only catalog (Cantera 3.2.0 YAML)"
    );
    let _ = writeln!(out, "generator: gaseq-thermo-db");
    let _ = writeln!(out, "cantera-version: 3.2.0");
    let _ = writeln!(out, "source-sha256: {}", merged.merged_catalog_hash);
    out.push_str("phases:\n");

    if !gas_species.is_empty() {
        let _ = writeln!(out, "  - name: {}", yaml_quote(phase_name));
        out.push_str("    thermo: ideal-gas\n");
        out.push_str("    elements:\n");
        for el in &gas_elements {
            let _ = writeln!(out, "      - {}", yaml_quote(el));
        }
        out.push_str("    species:\n");
        for (name, _) in &gas_species {
            let _ = writeln!(out, "      - {}", yaml_quote(name));
        }
        let default_sp = gas_species[0];
        let default_t = if default_sp.1.t_low <= 300.0 && 300.0 <= default_sp.1.t_high {
            300.0
        } else {
            default_sp.1.t_low
        };
        out.push_str("    state:\n");
        let _ = writeln!(out, "      T: {}", fmt_yaml_f64(default_t));
        out.push_str("      P: 101325.0\n");
        out.push_str("      X:\n");
        let _ = writeln!(out, "        {}: 1.0", yaml_quote(default_sp.0));
    }

    if !condensed_species.is_empty() {
        let cond_phase_name = if gas_species.is_empty() {
            phase_name.to_string()
        } else {
            format!("{phase_name}_condensed")
        };
        let _ = writeln!(out, "  - name: {}", yaml_quote(&cond_phase_name));
        out.push_str("    thermo: fixed-stoichiometry\n");
        out.push_str("    elements:\n");
        for el in &cond_elements {
            let _ = writeln!(out, "      - {}", yaml_quote(el));
        }
        out.push_str("    species:\n");
        for (name, _) in &condensed_species {
            let _ = writeln!(out, "      - {}", yaml_quote(name));
        }
        let first_c = condensed_species[0].1;
        let default_t = if first_c.t_low <= 300.0 && 300.0 <= first_c.t_high {
            300.0
        } else {
            first_c.t_low
        };
        out.push_str("    state:\n");
        let _ = writeln!(out, "      T: {}", fmt_yaml_f64(default_t));
        out.push_str("      P: 101325.0\n");
    }

    out.push_str("species:\n");
    for (name, entry) in &selected {
        let _ = writeln!(
            out,
            "  # source_id: {} | entry_id: {} | record_sha256: {}",
            entry.source_id, entry.entry_id, entry.record_sha256
        );
        let _ = writeln!(out, "  - name: {}", yaml_quote(name));
        out.push_str("    composition:\n");
        for (el, cnt) in &entry.elements {
            let el_norm = normalize_yaml_element(el);
            let cnt_str = if (cnt - cnt.round()).abs() < 1e-12 && *cnt >= 0.0 {
                format!("{}", cnt.round() as i64)
            } else {
                fmt_yaml_f64(*cnt)
            };
            let _ = writeln!(out, "      {}: {cnt_str}", yaml_quote(&el_norm));
        }
        out.push_str("    thermo:\n");
        out.push_str("      model: NASA7\n");
        out.push_str("      temperature-ranges:\n");
        let _ = writeln!(out, "        - {}", fmt_yaml_f64(entry.t_low));
        let _ = writeln!(out, "        - {}", fmt_yaml_f64(entry.t_mid));
        let _ = writeln!(out, "        - {}", fmt_yaml_f64(entry.t_high));
        out.push_str("      data:\n");
        for seg in [&entry.coeffs_low, &entry.coeffs_high] {
            for (i, c) in seg.iter().enumerate() {
                if i == 0 {
                    let _ = writeln!(out, "        -   - {}", fmt_yaml_f64(*c));
                } else {
                    let _ = writeln!(out, "            - {}", fmt_yaml_f64(*c));
                }
            }
        }
        let _ = writeln!(
            out,
            "      reference-pressure: {}",
            fmt_yaml_f64(entry.p_ref_pa)
        );
        if !entry.note.is_empty() {
            let _ = writeln!(out, "      note: {}", yaml_quote(&entry.note));
        }
        if entry.phase.is_condensed() {
            out.push_str("    equation-of-state:\n");
            out.push_str("      model: constant-volume\n");
            out.push_str("      density: 2160.0 kg/m^3\n");
        }
    }

    Ok(out)
}
