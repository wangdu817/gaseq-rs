//! Strict fixed-column NASA-7 parser (CHEMKIN / C3Mech / Burcat),
//! Cantera 3.2.0 YAML adapter, and validated single-species CRUD operations.
use std::collections::BTreeMap;

use crate::nasa7::{
    STD_REF_PRESSURE_PA, check_continuity, compute_record_sha256, detect_ion, make_entry_id,
    parse_fortran_float, validate_draft,
};
use crate::types::{
    CatalogSource, DiagnosticSeverity, EntryStatus, ParseDiagnostic, ParsedCatalog, PhaseKind,
    SpeciesDraft, ThermoDbError, ThermoDbErrorKind, ThermoEntry,
};
use gaseq_domain::catalog::ThermoCatalog;
use gaseq_domain::sha256::hex_digest;

/// Safely split Burcat cols 1..18 into `(canonical_key, note, has_variant_note)`.
///
/// Crucially, this NEVER blindly takes `split_whitespace().next()` for species
/// with isomer / electronic-state / conformer qualifiers such as:
/// - `C2H2 Vinylidene`  -> `("C2H2 Vinylidene", "Vinylidene", true)` (NEVER collides with acetylene!)
/// - `O2 singlet`       -> `("O2 singlet", "singlet", true)`
/// - `OH A 2Sigma+`     -> `("OH A 2Sigma+", "A 2Sigma+", true)`
/// - `CH4 ANHARMONIC`   -> `("CH4 ANHARMONIC", "ANHARMONIC", true)`
///
/// Recognized non-isomer annotation suffixes map to the base head token:
/// - `CH4    RRHO`      -> `("CH4", "RRHO", false)`
/// - `O2 REF ELEMENT`   -> `("O2", "REF ELEMENT", false)`
/// - `H2  REF ELEMENT`  -> `("H2", "REF ELEMENT", false)`
/// - `OH HYDROXYL RADI` -> `("OH", "HYDROXYL RADI", false)`
/// - `C2H2 acetylene`   -> `("C2H2", "acetylene", false)`
pub fn split_burcat_name_and_note(raw_name: &str) -> (String, String, bool) {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new(), false);
    }
    let Some(ws_idx) = trimmed.find(|c: char| c.is_ascii_whitespace()) else {
        return (trimmed.to_string(), String::new(), false);
    };
    let head = &trimmed[..ws_idx];
    let rest = trimmed[ws_idx..].trim();
    if rest.is_empty() {
        return (head.to_string(), String::new(), false);
    }
    // Collapse internal runs of whitespace in note for deterministic canonical comparison.
    let norm_rest = rest
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let norm_rest_upper = norm_rest.to_ascii_uppercase();
    let head_upper = head.to_ascii_uppercase();

    let is_benign_note = matches!(
        norm_rest_upper.as_str(),
        "REF ELEMENT"
            | "REF ELEME"
            | "REF ELEMEN"
            | "REFERENCE ELE"
            | "REF.ELEM"
            | "REF. ELEM"
            | "RRHO"
            | "HYDROXYL RADI"
    ) || (head_upper == "C2H2" && norm_rest_upper == "ACETYLENE");

    if is_benign_note {
        (head.to_string(), norm_rest, false)
    } else {
        (format!("{head} {norm_rest}"), norm_rest, true)
    }
}

/// Safely slice a fixed-column ASCII line without panicking on short lines.
fn slice_cols(line: &str, start: usize, end: usize) -> &str {
    let bytes = line.as_bytes();
    if start >= bytes.len() {
        return "";
    }
    let hi = end.min(bytes.len());
    // Input is ASCII/Latin-1 decoded losslessly to UTF-8 via byte->char mapping.
    // Find valid UTF-8 char boundaries defensively.
    let mut s = start;
    while s < bytes.len() && !line.is_char_boundary(s) {
        s += 1;
    }
    let mut e = hi;
    while e > s && !line.is_char_boundary(e) {
        e -= 1;
    }
    if s >= e { "" } else { &line[s..e] }
}

/// Decode raw bytes as ASCII/Latin-1 cleanly (no panic on non-UTF-8 Burcat comments).
fn decode_latin1(bytes: &[u8]) -> String {
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    bytes.iter().map(|&b| b as char).collect()
}

fn is_global_temp_line(s: &str) -> bool {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 3 {
        return false;
    }
    parts.iter().all(|p| {
        p.chars()
            .all(|c| c.is_ascii_digit() || c == '.')
            && p.parse::<f64>().is_ok()
    })
}

fn parse_element_slot(slot: &str) -> Result<Option<(String, f64)>, String> {
    if slot.len() < 3 {
        return Ok(None);
    }
    let sym = slice_cols(slot, 0, 2).trim();
    let cnt_s = slice_cols(slot, 2, 5).trim();
    if sym.is_empty() {
        if cnt_s.is_empty() || cnt_s == "0" || cnt_s == "0." {
            return Ok(None);
        }
        return Err(format!("count '{cnt_s}' with empty element symbol"));
    }
    if !sym.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!("invalid element symbol '{sym}'"));
    }
    let cnt = cnt_s
        .parse::<f64>()
        .map_err(|_| format!("invalid element count '{cnt_s}' for '{sym}'"))?;
    if !cnt.is_finite() {
        return Err(format!("non-finite element count for '{sym}'"));
    }
    if cnt == 0.0 {
        Ok(None)
    } else {
        Ok(Some((sym.to_ascii_uppercase(), cnt)))
    }
}

/// Parse a CHEMKIN / C3Mech / Burcat fixed-column 4-line NASA-7 file.
///
/// - `burcat_mode`: enables Burcat cols 1..18 remark-safe splitting
///   (`C2H2 Vinylidene` stays distinct from `C2H2` / `C2H2,acetylene`).
/// - Malformed records are isolated as diagnostics (`anomaly_counts` / `parse_error`)
///   and never panic.
/// - `30+30` continuity violations at `Tmid` are marked `EntryStatus::Quarantined`.
/// - Exact duplicate species names receive distinct `entry_id`s using the 8-hex
///   record SHA-256 prefix (never `#2/#3`).
pub fn parse_nasa7_chemkin(
    mut source: CatalogSource,
    bytes: &[u8],
    burcat_mode: bool,
    p_ref_pa: f64,
) -> Result<ParsedCatalog, ThermoDbError> {
    if !p_ref_pa.is_finite() || p_ref_pa <= 0.0 {
        return Err(ThermoDbError::new(
            ThermoDbErrorKind::InvalidInput,
            format!("invalid reference pressure p_ref_pa={p_ref_pa}"),
        ));
    }
    if source.sha256.is_empty() {
        source.sha256 = hex_digest(bytes);
    }

    let text = decode_latin1(bytes);
    let lines: Vec<&str> = text.lines().collect();

    let mut header_lines = Vec::new();
    let mut global_temps: Option<[f64; 3]> = None;
    let mut entries = Vec::new();
    let mut diagnostics = Vec::new();
    let mut anomaly_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut skipped_records = 0usize;

    let mut in_thermo = false;
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i];
        let s = raw.trim();
        if !in_thermo {
            if s.to_ascii_uppercase().starts_with("THERMO") {
                in_thermo = true;
                i += 1;
                continue;
            }
            header_lines.push(raw.to_string());
            i += 1;
            continue;
        }
        if s.is_empty() || s.starts_with('!') {
            i += 1;
            continue;
        }
        if s.to_ascii_uppercase().starts_with("END") {
            break;
        }
        if global_temps.is_none() && is_global_temp_line(s) {
            let mut vals = s.split_whitespace().map(|p| p.parse::<f64>().unwrap());
            global_temps = Some([
                vals.next().unwrap(),
                vals.next().unwrap(),
                vals.next().unwrap(),
            ]);
            i += 1;
            continue;
        }

        // Detect record start: col 80 (index 79) == '1'
        if slice_cols(raw, 79, 80) == "1" {
            let mut block: Vec<(usize, &str)> = Vec::with_capacity(4);
            block.push((i + 1, raw));
            let mut j = i + 1;
            while j < lines.len() && block.len() < 4 {
                let nxt = lines[j];
                let ns = nxt.trim();
                if ns.is_empty() || ns.starts_with('!') {
                    j += 1;
                    continue;
                }
                block.push((j + 1, nxt));
                j += 1;
            }
            if block.len() < 4 {
                skipped_records += 1;
                *anomaly_counts
                    .entry("truncated_record".to_string())
                    .or_insert(0) += 1;
                diagnostics.push(ParseDiagnostic {
                    line: i + 1,
                    col_range: "1-80".to_string(),
                    kind: "truncated_record".to_string(),
                    severity: DiagnosticSeverity::Error,
                    name: slice_cols(raw, 0, 18).trim().to_string(),
                    field: "record".to_string(),
                    raw_value: slice_cols(raw, 0, 80).to_string(),
                    message: "NASA-7 record has fewer than 4 lines".to_string(),
                });
                i = j;
                continue;
            }

            let (ln1_no, l1) = block[0];
            let (_, l2) = block[1];
            let (_, l3) = block[2];
            let (_, l4) = block[3];

            let raw_name = slice_cols(l1, 0, 18).trim();
            let header_meta = slice_cols(l1, 18, 24).trim().to_string();
            let mut warnings = Vec::new();
            let mut has_error = false;

            if slice_cols(l2, 79, 80) != "2"
                || slice_cols(l3, 79, 80) != "3"
                || slice_cols(l4, 79, 80) != "4"
            {
                *anomaly_counts
                    .entry("bad_line_marker".to_string())
                    .or_insert(0) += 1;
                warnings.push("bad_line_marker".to_string());
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "80".to_string(),
                    kind: "bad_line_marker".to_string(),
                    severity: DiagnosticSeverity::Warning,
                    name: raw_name.to_string(),
                    field: "line_marker".to_string(),
                    raw_value: format!(
                        "{}/{}/{}",
                        slice_cols(l2, 79, 80),
                        slice_cols(l3, 79, 80),
                        slice_cols(l4, 79, 80)
                    ),
                    message: "expected line markers 2/3/4 at column 80".to_string(),
                });
            }

            // Species key + note disambiguation
            let (canonical_key, note, has_variant_note) = if burcat_mode {
                split_burcat_name_and_note(raw_name)
            } else {
                (raw_name.to_string(), String::new(), false)
            };

            // Element slots cols 24..44 (4 × 5 chars)
            let elem_raw = slice_cols(l1, 24, 44);
            let mut elements: BTreeMap<String, f64> = BTreeMap::new();
            let mut elem_bad = false;
            for k in (0..20).step_by(5) {
                let slot = slice_cols(elem_raw, k, k + 5);
                match parse_element_slot(slot) {
                    Ok(Some((sym, cnt))) => {
                        elements.insert(sym, cnt);
                    }
                    Ok(None) => {}
                    Err(_) => {
                        elem_bad = true;
                    }
                }
            }
            // Extended 5th element slot cols 73..78 (Burcat / newer CHEMKIN convention)
            let ext_slot = slice_cols(l1, 73, 78);
            if !ext_slot.trim().is_empty() {
                if let Ok(Some((sym, cnt))) = parse_element_slot(ext_slot) {
                    elements.insert(sym, cnt);
                }
            }
            if elem_bad {
                has_error = true;
                *anomaly_counts
                    .entry("bad_element_slot".to_string())
                    .or_insert(0) += 1;
                warnings.push(format!("bad_element_slot:{elem_raw}"));
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "25-44".to_string(),
                    kind: "bad_element_slot".to_string(),
                    severity: DiagnosticSeverity::Error,
                    name: raw_name.to_string(),
                    field: "elements".to_string(),
                    raw_value: elem_raw.to_string(),
                    message: format!("malformed element field '{elem_raw}'"),
                });
            }

            // Phase marker col 45 (index 44)
            let raw_phase = slice_cols(l1, 44, 45).chars().next().unwrap_or(' ');
            if raw_phase.is_ascii_lowercase() {
                *anomaly_counts
                    .entry("lowercase_phase".to_string())
                    .or_insert(0) += 1;
                warnings.push(format!("lowercase_phase:{raw_phase}"));
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "45".to_string(),
                    kind: "lowercase_phase".to_string(),
                    severity: DiagnosticSeverity::Warning,
                    name: raw_name.to_string(),
                    field: "phase".to_string(),
                    raw_value: raw_phase.to_string(),
                    message: format!(
                        "lowercase phase marker '{raw_phase}' normalized to '{}'",
                        raw_phase.to_ascii_uppercase()
                    ),
                });
            }
            let phase = PhaseKind::from_char(raw_phase);

            // Temperatures cols 45..73
            let t_low_s = slice_cols(l1, 45, 55).trim();
            let t_high_s = slice_cols(l1, 55, 65).trim();
            let t_mid_s = slice_cols(l1, 65, 73).trim();
            let (t_low, t_high) = match (
                parse_fortran_float(t_low_s),
                parse_fortran_float(t_high_s),
            ) {
                (Ok(lo), Ok(hi)) => (lo, hi),
                _ => {
                    skipped_records += 1;
                    *anomaly_counts
                        .entry("bad_temp_range".to_string())
                        .or_insert(0) += 1;
                    diagnostics.push(ParseDiagnostic {
                        line: ln1_no,
                        col_range: "46-73".to_string(),
                        kind: "bad_temp_range".to_string(),
                        severity: DiagnosticSeverity::Error,
                        name: raw_name.to_string(),
                        field: "temperatures".to_string(),
                        raw_value: slice_cols(l1, 45, 73).to_string(),
                        message: "invalid Tlow/Thigh field".to_string(),
                    });
                    i = j;
                    continue;
                }
            };
            let t_mid = if !t_mid_s.is_empty() {
                match parse_fortran_float(t_mid_s) {
                    Ok(m) => m,
                    Err(e) => {
                        skipped_records += 1;
                        *anomaly_counts
                            .entry("bad_temp_range".to_string())
                            .or_insert(0) += 1;
                        diagnostics.push(ParseDiagnostic {
                            line: ln1_no,
                            col_range: "66-73".to_string(),
                            kind: "bad_temp_range".to_string(),
                            severity: DiagnosticSeverity::Error,
                            name: raw_name.to_string(),
                            field: "t_mid".to_string(),
                            raw_value: slice_cols(l1, 45, 73).to_string(),
                            message: format!("invalid Tmid: {e}"),
                        });
                        i = j;
                        continue;
                    }
                }
            } else if let Some(gt) = global_temps.filter(|gt| t_low < gt[1] && gt[1] < t_high) {
                *anomaly_counts
                    .entry("missing_tmid_fallback".to_string())
                    .or_insert(0) += 1;
                warnings.push(format!("missing_tmid_fallback:{}", gt[1]));
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "66-73".to_string(),
                    kind: "missing_tmid_fallback".to_string(),
                    severity: DiagnosticSeverity::Warning,
                    name: raw_name.to_string(),
                    field: "t_mid".to_string(),
                    raw_value: String::new(),
                    message: format!("missing Tmid; used global Tmid={} K", gt[1]),
                });
                gt[1]
            } else {
                *anomaly_counts
                    .entry("missing_tmid_1000".to_string())
                    .or_insert(0) += 1;
                warnings.push("missing_tmid_1000".to_string());
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "66-73".to_string(),
                    kind: "missing_tmid_1000".to_string(),
                    severity: DiagnosticSeverity::Warning,
                    name: raw_name.to_string(),
                    field: "t_mid".to_string(),
                    raw_value: String::new(),
                    message: "missing Tmid; fallback to 1000.0 K".to_string(),
                });
                1000.0
            };

            // Coefficients (high: l2[0..75] + l3[0..30], low: l3[30..75] + l4[0..60])
            let mut c_hi = [0.0f64; 7];
            let mut c_lo = [0.0f64; 7];
            let mut coeff_err: Option<String> = None;
            let hi_slices = [
                slice_cols(l2, 0, 15),
                slice_cols(l2, 15, 30),
                slice_cols(l2, 30, 45),
                slice_cols(l2, 45, 60),
                slice_cols(l2, 60, 75),
                slice_cols(l3, 0, 15),
                slice_cols(l3, 15, 30),
            ];
            let lo_slices = [
                slice_cols(l3, 30, 45),
                slice_cols(l3, 45, 60),
                slice_cols(l3, 60, 75),
                slice_cols(l4, 0, 15),
                slice_cols(l4, 15, 30),
                slice_cols(l4, 30, 45),
                slice_cols(l4, 45, 60),
            ];
            for (idx, sl) in hi_slices.iter().enumerate() {
                match parse_fortran_float(sl) {
                    Ok(v) => c_hi[idx] = v,
                    Err(e) => {
                        coeff_err = Some(format!("high[{idx}]: {e}"));
                        break;
                    }
                }
            }
            if coeff_err.is_none() {
                for (idx, sl) in lo_slices.iter().enumerate() {
                    match parse_fortran_float(sl) {
                        Ok(v) => c_lo[idx] = v,
                        Err(e) => {
                            coeff_err = Some(format!("low[{idx}]: {e}"));
                            break;
                        }
                    }
                }
            }
            if let Some(err) = coeff_err {
                skipped_records += 1;
                *anomaly_counts.entry("bad_coeffs".to_string()).or_insert(0) += 1;
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "1-75".to_string(),
                    kind: "bad_coeffs".to_string(),
                    severity: DiagnosticSeverity::Error,
                    name: raw_name.to_string(),
                    field: "coefficients".to_string(),
                    raw_value: err.clone(),
                    message: format!("invalid NASA-7 coefficient: {err}"),
                });
                i = j;
                continue;
            }

            let continuity = check_continuity(&c_lo, &c_hi, t_mid);
            let status = if has_error {
                EntryStatus::ParseError
            } else if continuity.exceeds_limit {
                diagnostics.push(ParseDiagnostic {
                    line: ln1_no,
                    col_range: "1-75".to_string(),
                    kind: "continuity_fail".to_string(),
                    severity: DiagnosticSeverity::Quarantine,
                    name: raw_name.to_string(),
                    field: "continuity".to_string(),
                    raw_value: format!(
                        "Tmid={t_mid} dCp={:.6} dH={:.6} dS={:.6}",
                        continuity.dcp_r, continuity.dh_rt, continuity.ds_r
                    ),
                    message: "30+30 continuity threshold exceeded at Tmid".to_string(),
                });
                EntryStatus::Quarantined
            } else if !warnings.is_empty() {
                EntryStatus::Warning
            } else {
                EntryStatus::Clean
            };

            let record_sha256 = compute_record_sha256(
                raw_name,
                &canonical_key,
                phase.code(),
                &elements,
                t_low,
                t_mid,
                t_high,
                &c_lo,
                &c_hi,
                p_ref_pa,
            );
            let entry_id = make_entry_id(&source.id, &canonical_key, &record_sha256);
            let is_ion = detect_ion(&canonical_key, &elements);
            let name_key = canonical_key.to_ascii_uppercase();

            entries.push(ThermoEntry {
                entry_id,
                source_id: source.id.clone(),
                canonical_key,
                name_key,
                raw_name: raw_name.to_string(),
                note,
                has_variant_note,
                phase,
                raw_phase,
                elements,
                is_ion,
                t_low,
                t_mid,
                t_high,
                coeffs_low: c_lo,
                coeffs_high: c_hi,
                p_ref_pa,
                source_line: Some(ln1_no),
                record_sha256,
                status,
                continuity,
                warnings,
                header_meta,
            });
            i = j;
            continue;
        }
        i += 1;
    }

    let mut catalog = ParsedCatalog {
        source,
        global_temps,
        header_lines,
        entries,
        diagnostics,
        anomaly_counts,
        duplicate_exact_names: BTreeMap::new(),
        skipped_records,
        quarantined_count: 0,
        parse_error_count: 0,
    };
    catalog.recompute_counters();
    Ok(catalog)
}

/// Parse a locked self-contained Cantera 3.2.0 thermo-only YAML catalog (e.g.
/// `nasa22_gas_he.yaml` or `graphite_c.yaml`) via `gaseq-domain::catalog::ThermoCatalog`.
pub fn parse_cantera_yaml_catalog(
    mut source: CatalogSource,
    bytes: &[u8],
) -> Result<ParsedCatalog, ThermoDbError> {
    let tc = ThermoCatalog::parse(&source.id, bytes).map_err(|e| {
        ThermoDbError::new(
            ThermoDbErrorKind::ParseError,
            format!("failed to parse Cantera YAML '{}': {e}", source.id),
        )
    })?;
    if source.sha256.is_empty() {
        source.sha256 = tc.catalog.hash.clone();
    }
    let phase = match tc.catalog.eos {
        gaseq_domain::Eos::IdealGas => PhaseKind::Gas,
        gaseq_domain::Eos::Catalog => PhaseKind::Solid,
    };
    let mut entries = Vec::with_capacity(tc.catalog.species.len());
    for sp in &tc.catalog.species {
        let (t_low, t_mid, t_high, coeffs_low, coeffs_high) =
            if sp.coefficients.len() == 14 && sp.ranges.len() == 3 {
                let mut cl = [0.0f64; 7];
                let mut ch = [0.0f64; 7];
                cl.copy_from_slice(&sp.coefficients[..7]);
                ch.copy_from_slice(&sp.coefficients[7..14]);
                (sp.ranges[0].si(), sp.ranges[1].si(), sp.ranges[2].si(), cl, ch)
            } else if sp.coefficients.len() == 7 && sp.ranges.len() == 2 {
                let mut seg = [0.0f64; 7];
                seg.copy_from_slice(&sp.coefficients[..7]);
                let lo = sp.ranges[0].si();
                let hi = sp.ranges[1].si();
                let mid = if lo < 1000.0 && 1000.0 < hi {
                    1000.0
                } else {
                    0.5 * (lo + hi)
                };
                (lo, mid, hi, seg, seg)
            } else {
                return Err(ThermoDbError::new(
                    ThermoDbErrorKind::ParseError,
                    format!(
                        "species '{}' has unsupported NASA7 segment layout ({} coeffs, {} range bounds)",
                        sp.id,
                        sp.coefficients.len(),
                        sp.ranges.len()
                    ),
                ));
            };
        let p_ref_pa = sp.reference_pressure.si();
        let mut elements = BTreeMap::new();
        for (&el, &cnt) in &sp.atoms {
            let sym = match el {
                gaseq_domain::Element::C => "C",
                gaseq_domain::Element::H => "H",
                gaseq_domain::Element::O => "O",
                gaseq_domain::Element::N => "N",
                gaseq_domain::Element::S => "S",
                gaseq_domain::Element::Ar => "Ar",
                gaseq_domain::Element::He => "He",
            };
            elements.insert(sym.to_string(), f64::from(cnt));
        }
        let continuity = check_continuity(&coeffs_low, &coeffs_high, t_mid);
        let status = if continuity.exceeds_limit {
            EntryStatus::Quarantined
        } else {
            EntryStatus::Clean
        };
        let record_sha256 = compute_record_sha256(
            &sp.raw_name,
            &sp.id,
            phase.code(),
            &elements,
            t_low,
            t_mid,
            t_high,
            &coeffs_low,
            &coeffs_high,
            p_ref_pa,
        );
        let entry_id = make_entry_id(&source.id, &sp.id, &record_sha256);
        let is_ion = detect_ion(&sp.id, &elements);
        entries.push(ThermoEntry {
            entry_id,
            source_id: source.id.clone(),
            canonical_key: sp.id.clone(),
            name_key: sp.id.to_ascii_uppercase(),
            raw_name: sp.raw_name.clone(),
            note: String::new(),
            has_variant_note: false,
            phase,
            raw_phase: phase.code(),
            elements,
            is_ion,
            t_low,
            t_mid,
            t_high,
            coeffs_low,
            coeffs_high,
            p_ref_pa,
            source_line: None,
            record_sha256,
            status,
            continuity,
            warnings: Vec::new(),
            header_meta: String::new(),
        });
    }

    let mut catalog = ParsedCatalog {
        source,
        global_temps: None,
        header_lines: Vec::new(),
        entries,
        diagnostics: Vec::new(),
        anomaly_counts: BTreeMap::new(),
        duplicate_exact_names: BTreeMap::new(),
        skipped_records: 0,
        quarantined_count: 0,
        parse_error_count: 0,
    };
    catalog.recompute_counters();
    Ok(catalog)
}

/// Build a validated `ThermoEntry` from a `SpeciesDraft` for CRUD operations.
fn build_entry_from_draft(source_id: &str, draft: SpeciesDraft) -> Result<ThermoEntry, ThermoDbError> {
    let continuity = validate_draft(&draft)?;
    let raw_name = draft
        .raw_name
        .unwrap_or_else(|| draft.canonical_key.clone());
    let status = if continuity.exceeds_limit {
        EntryStatus::Quarantined
    } else {
        EntryStatus::Clean
    };
    let record_sha256 = compute_record_sha256(
        &raw_name,
        &draft.canonical_key,
        draft.phase.code(),
        &draft.elements,
        draft.t_low,
        draft.t_mid,
        draft.t_high,
        &draft.coeffs_low,
        &draft.coeffs_high,
        draft.p_ref_pa,
    );
    let entry_id = make_entry_id(source_id, &draft.canonical_key, &record_sha256);
    let is_ion = detect_ion(&draft.canonical_key, &draft.elements);
    let name_key = draft.canonical_key.to_ascii_uppercase();
    Ok(ThermoEntry {
        entry_id,
        source_id: source_id.to_string(),
        canonical_key: draft.canonical_key,
        name_key,
        raw_name,
        note: draft.note,
        has_variant_note: false,
        phase: draft.phase,
        raw_phase: draft.phase.code(),
        elements: draft.elements,
        is_ion,
        t_low: draft.t_low,
        t_mid: draft.t_mid,
        t_high: draft.t_high,
        coeffs_low: draft.coeffs_low,
        coeffs_high: draft.coeffs_high,
        p_ref_pa: draft.p_ref_pa,
        source_line: None,
        record_sha256,
        status,
        continuity,
        warnings: Vec::new(),
        header_meta: "CRUD".to_string(),
    })
}

/// Add a validated species entry to `catalog`.
/// Rejects invalid composition, bad temp ranges, non-finite coeffs, `30+30` continuity
/// failures (unless `draft.allow_quarantined == true`), and exact `entry_id` duplicates.
pub fn add_species(catalog: &mut ParsedCatalog, draft: SpeciesDraft) -> Result<ThermoEntry, ThermoDbError> {
    let entry = build_entry_from_draft(&catalog.source.id, draft)?;
    if catalog.entries.iter().any(|e| e.entry_id == entry.entry_id) {
        return Err(ThermoDbError::new(
            ThermoDbErrorKind::DuplicateEntry,
            format!("duplicate entry_id '{}'", entry.entry_id),
        ));
    }
    catalog.entries.push(entry.clone());
    catalog.recompute_counters();
    recompute_source_hash(catalog);
    Ok(entry)
}

/// Replace an existing species entry identified by `entry_id` with a validated `draft`.
pub fn update_species(
    catalog: &mut ParsedCatalog,
    entry_id: &str,
    draft: SpeciesDraft,
) -> Result<ThermoEntry, ThermoDbError> {
    let idx = catalog
        .entries
        .iter()
        .position(|e| e.entry_id == entry_id)
        .ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::NotFound,
                format!("entry_id '{entry_id}' not found"),
            )
        })?;
    let updated = build_entry_from_draft(&catalog.source.id, draft)?;
    if updated.entry_id != entry_id
        && catalog.entries.iter().any(|e| e.entry_id == updated.entry_id)
    {
        return Err(ThermoDbError::new(
            ThermoDbErrorKind::DuplicateEntry,
            format!("updated entry_id '{}' collides with existing entry", updated.entry_id),
        ));
    }
    catalog.entries[idx] = updated.clone();
    catalog.recompute_counters();
    recompute_source_hash(catalog);
    Ok(updated)
}

/// Remove a species entry identified by `entry_id` and return the deleted record.
pub fn delete_species(catalog: &mut ParsedCatalog, entry_id: &str) -> Result<ThermoEntry, ThermoDbError> {
    let idx = catalog
        .entries
        .iter()
        .position(|e| e.entry_id == entry_id)
        .ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::NotFound,
                format!("entry_id '{entry_id}' not found"),
            )
        })?;
    let removed = catalog.entries.remove(idx);
    catalog.recompute_counters();
    recompute_source_hash(catalog);
    Ok(removed)
}

fn recompute_source_hash(catalog: &mut ParsedCatalog) {
    let mut ids: Vec<&str> = catalog.entries.iter().map(|e| e.record_sha256.as_str()).collect();
    ids.sort_unstable();
    let mut buf = Vec::new();
    buf.extend_from_slice(b"gaseq-rs.catalog.sha256.v1\0");
    buf.extend_from_slice(catalog.source.id.as_bytes());
    buf.push(0);
    for id in ids {
        buf.extend_from_slice(id.as_bytes());
        buf.push(b'\n');
    }
    catalog.source.sha256 = hex_digest(&buf);
}

/// Format a standard `CatalogSource` helper for tests and callers.
pub fn default_nasa22_p_ref_pa() -> f64 {
    STD_REF_PRESSURE_PA
}
