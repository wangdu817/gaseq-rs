//! Generates the CC-BY-4.0 compliant cleaned built-in C3Mech V4.2.0 catalog
//! package under `data/catalogs/c3mech_v420/` from the frozen raw source under
//! `evidence/w9/prep/raw_sources/`.
//!
//! Strictly excludes any Burcat data.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use gaseq_domain::sha256::hex_digest;
use gaseq_thermo_db::json::JsonValue;
use gaseq_thermo_db::{CatalogSource, EntryStatus, parse_nasa7_chemkin};

const STD_PREF_PA: f64 = 101_325.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .ok_or("cannot locate repo root")?;
    let raw_dir = repo_root.join("evidence/w9/prep/raw_sources");
    let src_path = raw_dir.join("C3Mech_V4.2.0_SOURCE-C3Mech.THERM");
    let out_dir = repo_root.join("data/catalogs/c3mech_v420");
    fs::create_dir_all(&out_dir)?;

    let raw_bytes = fs::read(&src_path)?;
    let raw_sha256 = hex_digest(&raw_bytes);

    let source = CatalogSource {
        id: "builtin:c3mech_v4.2.0".to_string(),
        label: "C3Mech V4.2.0 (CC-BY-4.0, cleaned)".to_string(),
        license: "CC-BY-4.0".to_string(),
        redistributable: true,
        sha256: raw_sha256.clone(),
        is_builtin: true,
        citation: "See CITATION.cff; Girhe et al. 2026 ChemRxiv https://doi.org/10.26434/chemrxiv.15011965/v1".to_string(),
        usage_terms: "Release candidate (preliminary RC); peer review pending; retain CC-BY-4.0 attribution.".to_string(),
    };

    let parsed = parse_nasa7_chemkin(source, &raw_bytes, false, STD_PREF_PA)?;
    let total_raw = parsed.entries.len();
    let unique_raw_names = parsed.unique_exact_name_count();
    let dup_raw_count = parsed.duplicate_exact_names.len();

    // Index raw lines (1-based) so we can copy clean 4-line blocks verbatim.
    let raw_text = String::from_utf8_lossy(&raw_bytes);
    let raw_lines: Vec<&str> = raw_text.lines().collect();

    let mut clean_dat = String::with_capacity(raw_bytes.len() + 1024);
    clean_dat.push_str("! Gaseq-RS Cleaned Built-in C3Mech V4.2.0 Thermo Catalog\n");
    clean_dat.push_str("! License: CC-BY-4.0 (retain LICENSE, CITATION.cff, USAGE_TERMS.md)\n");
    clean_dat.push_str(&format!("! Source: SUBMODULES/SOURCE-C3Mech.THERM (SHA-256: {raw_sha256})\n"));
    clean_dat.push_str(&format!(
        "! Summary: raw_records={total_raw}, unique_exact_names={unique_raw_names}, duplicate_exact_names={dup_raw_count}, quarantined_excluded={}\n",
        parsed.quarantined_count
    ));
    clean_dat.push_str("! Continuity gate: |dCp/R| <= 1e-2, |dH/(RT)| <= 1e-3, |dS/R| <= 1e-3 at Tmid\n");
    clean_dat.push_str("THERMO ALL\n");
    if let Some([lo, mid, hi]) = parsed.global_temps {
        clean_dat.push_str(&format!("{lo:10.2}{mid:10.2}{hi:10.2}\n"));
    }

    let mut clean_count = 0usize;
    let mut clean_names = std::collections::BTreeSet::new();
    let mut quarantine_items = Vec::new();

    for entry in &parsed.entries {
        if entry.status == EntryStatus::Quarantined || entry.status == EntryStatus::ParseError {
            let mut q = BTreeMap::new();
            q.insert("entry_id".to_string(), JsonValue::String(entry.entry_id.clone()));
            q.insert("raw_name".to_string(), JsonValue::String(entry.raw_name.clone()));
            q.insert("canonical_key".to_string(), JsonValue::String(entry.canonical_key.clone()));
            q.insert("status".to_string(), JsonValue::String(entry.status.as_str().to_string()));
            q.insert(
                "source_line".to_string(),
                JsonValue::Number(entry.source_line.unwrap_or(0) as f64),
            );
            q.insert("t_mid".to_string(), JsonValue::Number(entry.t_mid));
            q.insert("dcp_r".to_string(), JsonValue::Number(entry.continuity.dcp_r));
            q.insert("dh_rt".to_string(), JsonValue::Number(entry.continuity.dh_rt));
            q.insert("ds_r".to_string(), JsonValue::Number(entry.continuity.ds_r));
            let reason = if entry.status == EntryStatus::ParseError {
                "parse_error"
            } else {
                "30+30_continuity_threshold_exceeded"
            };
            q.insert("reason".to_string(), JsonValue::String(reason.to_string()));
            q.insert(
                "record_sha256".to_string(),
                JsonValue::String(entry.record_sha256.clone()),
            );
            quarantine_items.push(JsonValue::Object(q));
            continue;
        }

        let ln1 = entry.source_line.ok_or("missing source line")?;
        // Collect exact 4 non-empty, non-comment lines starting at ln1 (1-based)
        let mut collected = Vec::with_capacity(4);
        let mut idx = ln1 - 1;
        while idx < raw_lines.len() && collected.len() < 4 {
            let line = raw_lines[idx];
            let s = line.trim();
            if collected.is_empty() || (!s.is_empty() && !s.starts_with('!')) {
                collected.push(line);
            }
            idx += 1;
        }
        if collected.len() != 4 {
            return Err(format!("failed to collect 4 lines for {} at line {ln1}", entry.raw_name).into());
        }
        for line in collected {
            clean_dat.push_str(line);
            clean_dat.push('\n');
        }
        clean_count += 1;
        clean_names.insert(entry.raw_name.clone());
    }
    clean_dat.push_str("END\n");

    let clean_path = out_dir.join("c3mech_v420_clean.dat");
    fs::write(&clean_path, clean_dat.as_bytes())?;
    let clean_sha256 = hex_digest(clean_dat.as_bytes());

    // Re-parse our clean artifact to prove 0 quarantined and 0 parse errors!
    let verify_src = CatalogSource::new(
        "builtin:c3mech_v4.2.0",
        "C3Mech V4.2.0 clean",
        "CC-BY-4.0",
        true,
        &clean_sha256,
        true,
    );
    let reparsed = parse_nasa7_chemkin(verify_src, clean_dat.as_bytes(), false, STD_PREF_PA)?;
    if reparsed.quarantined_count != 0 || reparsed.parse_error_count != 0 {
        return Err(format!(
            "clean catalog self-check failed: quarantined={}, parse_errors={}",
            reparsed.quarantined_count, reparsed.parse_error_count
        )
        .into());
    }

    // Write quarantine list
    let mut q_root = BTreeMap::new();
    q_root.insert("schema".to_string(), JsonValue::String("gaseq-rs.quarantine.v1".to_string()));
    q_root.insert("source_id".to_string(), JsonValue::String("builtin:c3mech_v4.2.0".to_string()));
    q_root.insert("source_sha256".to_string(), JsonValue::String(raw_sha256.clone()));
    q_root.insert("quarantined_count".to_string(), JsonValue::Number(quarantine_items.len() as f64));
    q_root.insert("thresholds".to_string(), {
        let mut t = BTreeMap::new();
        t.insert("dcp_r_max".to_string(), JsonValue::Number(1e-2));
        t.insert("dh_rt_max".to_string(), JsonValue::Number(1e-3));
        t.insert("ds_r_max".to_string(), JsonValue::Number(1e-3));
        JsonValue::Object(t)
    });
    q_root.insert("entries".to_string(), JsonValue::Array(quarantine_items));
    let q_json = JsonValue::Object(q_root).to_json_string(true)? + "\n";
    let q_path = out_dir.join("c3mech_v420_quarantine.json");
    fs::write(&q_path, q_json.as_bytes())?;
    let q_sha256 = hex_digest(q_json.as_bytes());

    // Copy CC-BY-4.0 metadata verbatim
    let mut copied_files = BTreeMap::new();
    for (src_name, dst_name) in [
        ("c3mech_LICENSE", "LICENSE"),
        ("c3mech_CITATION.cff", "CITATION.cff"),
        ("c3mech_v420_USAGE_TERMS.md", "USAGE_TERMS.md"),
    ] {
        let src_f = raw_dir.join(src_name);
        let dst_f = out_dir.join(dst_name);
        let b = fs::read(&src_f)?;
        fs::write(&dst_f, &b)?;
        copied_files.insert(dst_name.to_string(), JsonValue::String(hex_digest(&b)));
    }

    // Write manifest
    let mut manifest = BTreeMap::new();
    manifest.insert("schema".to_string(), JsonValue::String("gaseq-rs.catalog-package.v2".to_string()));
    manifest.insert("catalog_id".to_string(), JsonValue::String("builtin:c3mech_v4.2.0".to_string()));
    manifest.insert("version".to_string(), JsonValue::String("V4.2.0-rc.3".to_string()));
    manifest.insert("license".to_string(), JsonValue::String("CC-BY-4.0".to_string()));
    manifest.insert("redistributable".to_string(), JsonValue::Bool(true));
    manifest.insert("contains_burcat_data".to_string(), JsonValue::Bool(false));
    manifest.insert("source_commit".to_string(), JsonValue::String("c44ea80f437a9d93a0081145f54883c6e7ffb000".to_string()));
    manifest.insert("source_file".to_string(), JsonValue::String("SUBMODULES/SOURCE-C3Mech.THERM".to_string()));
    manifest.insert("source_sha256".to_string(), JsonValue::String(raw_sha256));
    manifest.insert("clean_file".to_string(), JsonValue::String("c3mech_v420_clean.dat".to_string()));
    manifest.insert("clean_sha256".to_string(), JsonValue::String(clean_sha256.clone()));
    manifest.insert("clean_bytes".to_string(), JsonValue::Number(clean_dat.len() as f64));
    manifest.insert("quarantine_file".to_string(), JsonValue::String("c3mech_v420_quarantine.json".to_string()));
    manifest.insert("quarantine_sha256".to_string(), JsonValue::String(q_sha256));
    manifest.insert("reference_pressure_pa".to_string(), JsonValue::Number(STD_PREF_PA));
    manifest.insert("raw_record_count".to_string(), JsonValue::Number(total_raw as f64));
    manifest.insert("raw_unique_exact_names".to_string(), JsonValue::Number(unique_raw_names as f64));
    manifest.insert("raw_duplicate_exact_names".to_string(), JsonValue::Number(dup_raw_count as f64));
    manifest.insert("quarantined_count".to_string(), JsonValue::Number(parsed.quarantined_count as f64));
    manifest.insert("parse_error_count".to_string(), JsonValue::Number(parsed.parse_error_count as f64));
    manifest.insert("clean_record_count".to_string(), JsonValue::Number(clean_count as f64));
    manifest.insert("clean_unique_exact_names".to_string(), JsonValue::Number(clean_names.len() as f64));
    manifest.insert("clean_duplicate_exact_names".to_string(), JsonValue::Number(reparsed.duplicate_exact_names.len() as f64));
    manifest.insert("attribution_files_sha256".to_string(), JsonValue::Object(copied_files));

    let manifest_json = JsonValue::Object(manifest).to_json_string(true)? + "\n";
    let manifest_path = out_dir.join("c3mech_v420_manifest.json");
    fs::write(&manifest_path, manifest_json.as_bytes())?;

    println!("Generated clean C3Mech V4.2.0 package at {}", out_dir.display());
    println!("  raw_records={total_raw}, unique_raw={unique_raw_names}, dup_raw={dup_raw_count}, quarantined={}", parsed.quarantined_count);
    println!("  clean_records={clean_count}, clean_unique={}, clean_dup={}", clean_names.len(), reparsed.duplicate_exact_names.len());
    println!("  clean_sha256={clean_sha256}");
    Ok(())
}
