use crate::types::{ContinuityJump, SpeciesDraft, ThermoDbError, ThermoDbErrorKind, ThermoEntry};
use gaseq_domain::sha256::hex_digest;

/// FINAL_SPEC §4.6 / W1-T3 `30+30` continuity thresholds at `T_mid`.
pub const CP_JUMP_LIMIT: f64 = 1e-2;
pub const H_JUMP_LIMIT: f64 = 1e-3;
pub const S_JUMP_LIMIT: f64 = 1e-3;

/// Standard reference pressure (1 atm in Pa).
pub const STD_REF_PRESSURE_PA: f64 = 101_325.0;

/// Evaluate dimensionless `(Cp/R, H/(RT), S/R)` from 7 NASA-7 coefficients at `t` (K).
pub fn evaluate_nasa7_dimless(coeffs: &[f64; 7], t: f64) -> (f64, f64, f64) {
    let [a1, a2, a3, a4, a5, a6, a7] = *coeffs;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;
    let cp_r = a1 + a2 * t + a3 * t2 + a4 * t3 + a5 * t4;
    let h_rt = a1 + a2 * t / 2.0 + a3 * t2 / 3.0 + a4 * t3 / 4.0 + a5 * t4 / 5.0 + a6 / t;
    let s_r = a1 * t.ln() + a2 * t + a3 * t2 / 2.0 + a4 * t3 / 3.0 + a5 * t4 / 4.0 + a7;
    (cp_r, h_rt, s_r)
}

/// Evaluate a `ThermoEntry` at temperature `t` (K), returning `None` if out of range.
pub fn evaluate_entry(entry: &ThermoEntry, t: f64) -> Option<(f64, f64, f64)> {
    if !t.is_finite() || t <= 0.0 {
        return None;
    }
    if t < entry.t_low - 1e-6 || t > entry.t_high + 1e-6 {
        return None;
    }
    let coeffs = if t <= entry.t_mid {
        &entry.coeffs_low
    } else {
        &entry.coeffs_high
    };
    let res = evaluate_nasa7_dimless(coeffs, t);
    if res.0.is_finite() && res.1.is_finite() && res.2.is_finite() {
        Some(res)
    } else {
        None
    }
}

/// Compute `30+30` continuity jump at `t_mid` between low-T and high-T NASA-7 segments.
pub fn check_continuity(
    coeffs_low: &[f64; 7],
    coeffs_high: &[f64; 7],
    t_mid: f64,
) -> ContinuityJump {
    if !t_mid.is_finite() || t_mid <= 0.0 {
        return ContinuityJump {
            dcp_r: f64::INFINITY,
            dh_rt: f64::INFINITY,
            ds_r: f64::INFINITY,
            exceeds_limit: true,
        };
    }
    let (cp_l, h_l, s_l) = evaluate_nasa7_dimless(coeffs_low, t_mid);
    let (cp_h, h_h, s_h) = evaluate_nasa7_dimless(coeffs_high, t_mid);
    let dcp_r = (cp_h - cp_l).abs();
    let dh_rt = (h_h - h_l).abs();
    let ds_r = (s_h - s_l).abs();
    let exceeds_limit = !dcp_r.is_finite()
        || !dh_rt.is_finite()
        || !ds_r.is_finite()
        || dcp_r > CP_JUMP_LIMIT
        || dh_rt > H_JUMP_LIMIT
        || ds_r > S_JUMP_LIMIT;
    ContinuityJump {
        dcp_r,
        dh_rt,
        ds_r,
        exceeds_limit,
    }
}

/// Strict Fortran-style float parser for fixed-column NASA-7 coefficient fields.
/// Accepts `E`/`e`/`D`/`d` exponent markers, rejects internal whitespace inside exponents
/// (e.g. `'0.00000000E 00'` or `'0.0       E+00'`) and non-finite results.
pub fn parse_fortran_float(raw: &str) -> Result<f64, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("empty numeric field".to_string());
    }
    if s.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err(format!("embedded whitespace in float '{s}'"));
    }
    let normalized = s.replace(['D', 'd'], "E");
    let v = normalized
        .parse::<f64>()
        .map_err(|e| format!("invalid float '{s}': {e}"))?;
    if !v.is_finite() {
        return Err(format!("non-finite float '{s}'"));
    }
    Ok(v)
}

/// Canonical deterministic SHA-256 fingerprint of a NASA-7 record's scientific contents.
/// Encodes byte lengths and IEEE-754 big-endian bit patterns (per FINAL_SPEC §3.2).
pub fn compute_record_sha256(
    raw_name: &str,
    canonical_key: &str,
    phase_code: char,
    elements: &std::collections::BTreeMap<String, f64>,
    t_low: f64,
    t_mid: f64,
    t_high: f64,
    coeffs_low: &[f64; 7],
    coeffs_high: &[f64; 7],
    p_ref_pa: f64,
) -> String {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"gaseq-rs.nasa7.record.v1\0");
    push_str(&mut buf, raw_name);
    push_str(&mut buf, canonical_key);
    buf.push(phase_code as u8);
    buf.extend_from_slice(&(elements.len() as u64).to_be_bytes());
    for (el, cnt) in elements {
        push_str(&mut buf, el);
        push_f64(&mut buf, *cnt);
    }
    push_f64(&mut buf, t_low);
    push_f64(&mut buf, t_mid);
    push_f64(&mut buf, t_high);
    for c in coeffs_low {
        push_f64(&mut buf, *c);
    }
    for c in coeffs_high {
        push_f64(&mut buf, *c);
    }
    push_f64(&mut buf, p_ref_pa);
    hex_digest(&buf)
}

fn push_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u64).to_be_bytes());
    buf.extend_from_slice(s.as_bytes());
}

fn push_f64(buf: &mut Vec<u8>, v: f64) {
    // Normalize -0.0 to +0.0 for canonical hashing.
    let norm = if v == 0.0 { 0.0 } else { v };
    buf.extend_from_slice(&norm.to_be_bytes());
}

/// Deterministic `entry_id = "{source_id}:{canonical_key}:{record_sha256_8hex}"`.
/// Never uses `#2/#3` ordinal suffixes.
pub fn make_entry_id(source_id: &str, canonical_key: &str, record_sha256: &str) -> String {
    let short_hash = if record_sha256.len() >= 8 {
        &record_sha256[..8]
    } else {
        record_sha256
    };
    format!("{source_id}:{canonical_key}:{short_hash}")
}

/// Validate a `SpeciesDraft` against all structural and `30+30` continuity rules.
pub fn validate_draft(draft: &SpeciesDraft) -> Result<ContinuityJump, ThermoDbError> {
    let mut errors = Vec::new();

    if draft.canonical_key.trim().is_empty() {
        errors.push("canonical_key must not be empty".to_string());
    }
    if draft.canonical_key.contains('\n') || draft.canonical_key.contains('\r') {
        errors.push("canonical_key must not contain newlines".to_string());
    }
    if draft.elements.is_empty() {
        errors.push("elements composition must not be empty".to_string());
    } else {
        for (sym, cnt) in &draft.elements {
            if sym.trim().is_empty() || !sym.chars().all(|c| c.is_ascii_alphabetic()) {
                errors.push(format!("invalid element symbol '{sym}'"));
            }
            if !cnt.is_finite() || *cnt == 0.0 {
                errors.push(format!("invalid atom count {cnt} for element '{sym}'"));
            }
        }
    }
    if !draft.t_low.is_finite()
        || !draft.t_mid.is_finite()
        || !draft.t_high.is_finite()
        || !(0.0 < draft.t_low && draft.t_low < draft.t_mid && draft.t_mid < draft.t_high)
    {
        errors.push(format!(
            "temperature range must satisfy 0 < Tlow < Tmid < Thigh (got Tlow={}, Tmid={}, Thigh={})",
            draft.t_low, draft.t_mid, draft.t_high
        ));
    }
    for (i, c) in draft.coeffs_low.iter().enumerate() {
        if !c.is_finite() {
            errors.push(format!("coeffs_low[{i}] is not finite ({c})"));
        }
    }
    for (i, c) in draft.coeffs_high.iter().enumerate() {
        if !c.is_finite() {
            errors.push(format!("coeffs_high[{i}] is not finite ({c})"));
        }
    }
    if !draft.p_ref_pa.is_finite() || draft.p_ref_pa <= 0.0 {
        errors.push(format!("p_ref_pa must be finite and > 0 (got {})", draft.p_ref_pa));
    }

    if !errors.is_empty() {
        return Err(ThermoDbError::with_details(
            ThermoDbErrorKind::ValidationFailed,
            format!("validation failed for species '{}'", draft.canonical_key),
            errors,
        ));
    }

    let jump = check_continuity(&draft.coeffs_low, &draft.coeffs_high, draft.t_mid);
    if jump.exceeds_limit && !draft.allow_quarantined {
        return Err(ThermoDbError::with_details(
            ThermoDbErrorKind::ContinuityQuarantined,
            format!(
                "species '{}' failed 30+30 continuity gate at Tmid={} K",
                draft.canonical_key, draft.t_mid
            ),
            vec![
                format!("|dCp/R|={:.6e} (limit {:.1e})", jump.dcp_r, CP_JUMP_LIMIT),
                format!("|dH/(RT)|={:.6e} (limit {:.1e})", jump.dh_rt, H_JUMP_LIMIT),
                format!("|dS/R|={:.6e} (limit {:.1e})", jump.ds_r, S_JUMP_LIMIT),
            ],
        ));
    }
    Ok(jump)
}

/// Validate an existing `ThermoEntry` (re-checks finite coefficients, ranges, elements, continuity).
pub fn validate_entry(entry: &ThermoEntry) -> Result<ContinuityJump, ThermoDbError> {
    let draft = SpeciesDraft {
        canonical_key: entry.canonical_key.clone(),
        raw_name: Some(entry.raw_name.clone()),
        note: entry.note.clone(),
        phase: entry.phase,
        elements: entry.elements.clone(),
        t_low: entry.t_low,
        t_mid: entry.t_mid,
        t_high: entry.t_high,
        coeffs_low: entry.coeffs_low,
        coeffs_high: entry.coeffs_high,
        p_ref_pa: entry.p_ref_pa,
        allow_quarantined: true,
    };
    validate_draft(&draft)
}

/// Detect whether a species entry represents an ionic species.
pub fn detect_ion(canonical_key: &str, elements: &std::collections::BTreeMap<String, f64>) -> bool {
    if elements.contains_key("E") {
        return true;
    }
    canonical_key.contains('+') || canonical_key.ends_with('-')
}
