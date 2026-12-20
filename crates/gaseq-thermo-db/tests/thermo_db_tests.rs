use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use gaseq_thermo_db::{
    CatalogMode, CatalogProvenanceV2, CatalogSource, EntryStatus, FilterMode, OverrideSpec,
    PhaseKind, ProjectDocument, SpeciesDraft, ThermoDbErrorKind, add_species, default_alias_table,
    delete_species, emit_cantera_yaml, evaluate_entry, load_project_json, merge_catalogs,
    parse_cantera_yaml_catalog, parse_nasa7_chemkin, restore_offline_entries, save_project_json_v2,
    split_burcat_name_and_note, update_species,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn load_nasa22() -> gaseq_thermo_db::ParsedCatalog {
    let p = repo_root().join("data/catalogs/nasa22_gas_he.yaml");
    let bytes = fs::read(&p).expect("read nasa22_gas_he.yaml");
    let src = CatalogSource::new(
        "builtin:nasa22",
        "NASA-22 (Cantera 3.2.0)",
        "BSD-3-Clause",
        true,
        "",
        true,
    );
    parse_cantera_yaml_catalog(src, &bytes).expect("parse nasa22_gas_he.yaml")
}

fn load_c3mech_raw() -> gaseq_thermo_db::ParsedCatalog {
    let p = repo_root().join("evidence/w9/prep/raw_sources/C3Mech_V4.2.0_SOURCE-C3Mech.THERM");
    let bytes = fs::read(&p).expect("read C3Mech V4.2.0");
    let src = CatalogSource::new(
        "builtin:c3mech_v4.2.0",
        "C3Mech V4.2.0",
        "CC-BY-4.0",
        true,
        "",
        true,
    );
    parse_nasa7_chemkin(src, &bytes, false, 101_325.0).expect("parse C3Mech V4.2.0")
}

fn load_burcat_local() -> gaseq_thermo_db::ParsedCatalog {
    let p = repo_root().join("evidence/w9/prep/raw_sources/burcat_THERM.DAT");
    let bytes = fs::read(&p).expect("read local Burcat THERM.DAT");
    let src = CatalogSource::new(
        "import:burcat_local",
        "Burcat ReSpecTh 2026-03 (local import)",
        "Non-commercial / user-supplied",
        false,
        "",
        false,
    );
    parse_nasa7_chemkin(src, &bytes, true, 101_325.0).expect("parse Burcat THERM.DAT")
}

#[test]
fn test_c3mech_v420_full_parse_counts_and_unique_entry_ids() {
    let c3 = load_c3mech_raw();
    assert_eq!(c3.entries.len(), 5334, "C3Mech V4.2.0 must parse 5,334 records");
    assert_eq!(c3.unique_exact_name_count(), 5285, "expected 5,285 unique exact names");
    assert_eq!(
        c3.duplicate_exact_names.len(),
        49,
        "expected 49 exact duplicate species names"
    );
    assert_eq!(
        c3.quarantined_count, 219,
        "expected 219 continuity-quarantined entries"
    );
    assert_eq!(c3.skipped_records, 0, "expected 0 skipped records");
    assert_eq!(c3.parse_error_count, 0, "expected 0 parse errors");

    // Verify deterministic content-addressed entry_id with NO #2/#3 suffixes:
    // any two entries sharing an entry_id MUST have identical record_sha256.
    // Of the 49 exact duplicate species names in C3Mech V4.2.0:
    // 39 have distinct scientific coefficients (distinct entry_ids),
    // and 10 are scientifically identical (formatting-only diff -> idempotent entry_id).
    let mut id_to_sha: BTreeMap<&str, &str> = BTreeMap::new();
    let mut idempotent_dups = 0usize;
    for e in &c3.entries {
        assert!(!e.entry_id.contains("#2"), "forbidden #2 suffix in {}", e.entry_id);
        assert!(!e.entry_id.contains("#3"), "forbidden #3 suffix in {}", e.entry_id);
        if let Some(prev_sha) = id_to_sha.insert(e.entry_id.as_str(), e.record_sha256.as_str()) {
            assert_eq!(
                prev_sha, e.record_sha256,
                "hash collision between distinct records for entry_id {}",
                e.entry_id
            );
            idempotent_dups += 1;
        }
    }
    assert_eq!(idempotent_dups, 10, "expected 10 scientifically identical duplicates");
    assert_eq!(
        id_to_sha.len(),
        5334 - 10,
        "expected 5,324 unique content-addressed entry_ids (5,285 + 39 distinct dups)"
    );
    assert!(c3.find_by_canonical_key("NC5H12").len() == 2);
    let nc5: Vec<_> = c3.find_by_canonical_key("NC5H12");
    assert_ne!(nc5[0].entry_id, nc5[1].entry_id);
}

#[test]
fn test_burcat_safe_header_and_no_vinylidene_collision() {
    // Unit checks for split_burcat_name_and_note
    assert_eq!(
        split_burcat_name_and_note("CH4    RRHO"),
        ("CH4".to_string(), "RRHO".to_string(), false)
    );
    assert_eq!(
        split_burcat_name_and_note("O2 REF ELEMENT"),
        ("O2".to_string(), "REF ELEMENT".to_string(), false)
    );
    assert_eq!(
        split_burcat_name_and_note("H2  REF ELEMENT"),
        ("H2".to_string(), "REF ELEMENT".to_string(), false)
    );
    assert_eq!(
        split_burcat_name_and_note("OH HYDROXYL RADI"),
        ("OH".to_string(), "HYDROXYL RADI".to_string(), false)
    );
    assert_eq!(
        split_burcat_name_and_note("C2H2 acetylene"),
        ("C2H2".to_string(), "acetylene".to_string(), false)
    );
    let (v_key, v_note, v_flag) = split_burcat_name_and_note("C2H2 Vinylidene");
    assert_eq!(v_key, "C2H2 Vinylidene");
    assert_eq!(v_note, "Vinylidene");
    assert!(v_flag);
    assert_ne!(v_key, "C2H2");

    // Full Burcat import check
    let bu = load_burcat_local();
    assert_eq!(bu.entries.len(), 3387, "Burcat must parse 3,387 records");
    assert_eq!(bu.skipped_records, 6, "3 bad_temp_range + 3 bad_coeffs skipped");
    assert_eq!(bu.quarantined_count, 321, "expected 321 continuity-quarantined entries");
    assert_eq!(
        bu.parse_error_count, 5,
        "strict element slot check catches AIR + 4 misaligned slots (C12H20O10, C12H22O11, HT, NE)"
    );

    let total_anomalies: usize = bu.anomaly_counts.values().sum();
    assert_eq!(total_anomalies, 16, "expected 16 strict anomalies: {:?}", bu.anomaly_counts);
    assert_eq!(bu.anomaly_counts.get("bad_element_slot").copied(), Some(5));
    assert_eq!(bu.anomaly_counts.get("bad_temp_range").copied(), Some(3));
    assert_eq!(bu.anomaly_counts.get("missing_tmid_1000").copied(), Some(5));
    assert_eq!(bu.anomaly_counts.get("bad_coeffs").copied(), Some(3));

    // Confirm Vinylidene never collides with acetylene in parsed or merged catalog
    let vinyl = bu.find_by_canonical_key("C2H2 Vinylidene");
    assert_eq!(vinyl.len(), 1);
    let acet = bu.find_by_canonical_key("C2H2");
    assert_eq!(acet.len(), 1);
    assert_eq!(acet[0].raw_name, "C2H2 acetylene");
    assert_ne!(vinyl[0].entry_id, acet[0].entry_id);

    // Check AIR is isolated with ParseError
    let air = bu.find_by_canonical_key("AIR");
    assert_eq!(air.len(), 1);
    assert_eq!(air[0].status, EntryStatus::ParseError);
}

#[test]
fn test_merge_conflict_quantification_and_override_changes_hash_and_yaml() {
    let n22 = load_nasa22();
    let c3 = load_c3mech_raw();
    let bu = load_burcat_local();

    let mode_base = CatalogMode::Merged {
        priority_order: vec![
            "builtin:nasa22".to_string(),
            "builtin:c3mech_v4.2.0".to_string(),
            "import:burcat_local".to_string(),
        ],
        alias_table: default_alias_table(),
        per_species_override: BTreeMap::new(),
        allow_quarantined: false,
    };

    let merged_base = merge_catalogs(&[&n22, &c3, &bu], &mode_base, &FilterMode::IdealNeutralGas)
        .expect("merge base");

    // C2H2 Vinylidene must remain its own distinct species, NOT merged into C2H2!
    assert!(merged_base.entries.contains_key("C2H2"));
    assert!(merged_base.entries.contains_key("C2H2 Vinylidene"));
    let c2h2_conflict = merged_base.conflict_report.find("C2H2").expect("C2H2 conflict");
    assert!(
        c2h2_conflict.max_dh_rt < 1e-3,
        "C2H2 conflict polluted by Vinylidene! max_dh_rt={}",
        c2h2_conflict.max_dh_rt
    );

    // Quantify key species differences matching W9-PREP
    let ch4 = merged_base.conflict_report.find("CH4").expect("CH4 conflict");
    assert!(ch4.significant && ch4.max_dcp_r > 0.3);
    let oh = merged_base.conflict_report.find("OH").expect("OH conflict");
    assert!(oh.significant && (oh.max_dh_rt - 0.82572).abs() < 0.01);
    let no = merged_base.conflict_report.find("NO").expect("NO conflict");
    assert!(no.significant && no.max_dh_rt > 0.25);
    let h2 = merged_base.conflict_report.find("H2").expect("H2 conflict");
    assert!(h2.significant && (h2.max_dcp_r - 0.04495).abs() < 0.005);

    // Check C3H8 (between C3 and Burcat)
    let c3h8 = merged_base.conflict_report.find("C3H8").expect("C3H8 conflict");
    assert!(c3h8.significant && (c3h8.max_dh_rt - 0.3703).abs() < 0.01);

    // Verify per_species_override changes winner, merged_catalog_hash, and emitted YAML
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "CH4".to_string(),
        OverrideSpec {
            source_id: "builtin:c3mech_v4.2.0".to_string(),
            entry_id: None,
            reason: "Use C3Mech V4.2.0 CH4".to_string(),
        },
    );
    overrides.insert(
        "H2".to_string(),
        OverrideSpec {
            source_id: "import:burcat_local".to_string(),
            entry_id: None,
            reason: "Use Burcat 2017 H2".to_string(),
        },
    );
    let mode_ov = CatalogMode::Merged {
        priority_order: vec![
            "builtin:nasa22".to_string(),
            "builtin:c3mech_v4.2.0".to_string(),
            "import:burcat_local".to_string(),
        ],
        alias_table: default_alias_table(),
        per_species_override: overrides,
        allow_quarantined: false,
    };
    let merged_ov = merge_catalogs(&[&n22, &c3, &bu], &mode_ov, &FilterMode::IdealNeutralGas)
        .expect("merge with override");

    assert_ne!(merged_base.merged_catalog_hash, merged_ov.merged_catalog_hash);
    assert_eq!(merged_ov.entries["CH4"].source_id, "builtin:c3mech_v4.2.0");
    assert_eq!(merged_ov.entries["H2"].source_id, "import:burcat_local");
    assert_eq!(merged_ov.entries["O2"].source_id, "builtin:nasa22");

    // Emit compact subset YAML (NASA-22 core with overridden CH4 from C3Mech and H2 from Burcat)
    let subset: Vec<&str> = vec![
        "H2", "O2", "H", "O", "OH", "H2O", "HO2", "H2O2", "CO", "CO2", "CH4", "CH3", "C",
        "C2H4", "C2H2", "N2", "NO", "NO2", "N", "NH3", "Ar", "He",
    ];
    let yaml_base = emit_cantera_yaml(&merged_base, "gas", Some(&subset)).expect("emit base yaml");
    let yaml_ov = emit_cantera_yaml(&merged_ov, "gas", Some(&subset)).expect("emit ov yaml");
    assert_ne!(yaml_base, yaml_ov);
    assert!(yaml_ov.contains("source_id: builtin:c3mech_v4.2.0"));
    assert!(yaml_ov.contains("source_id: import:burcat_local"));
    assert!(yaml_ov.contains("source_id: builtin:nasa22"));

    // Save sample merged YAML into evidence folder for Cantera 3.2.0 validation
    let ev_dir = repo_root().join("evidence/w9/w9_t1_thermo_db");
    fs::create_dir_all(&ev_dir).expect("create evidence dir");
    fs::write(ev_dir.join("merged_sample_cantera.yaml"), yaml_ov.as_bytes())
        .expect("write merged_sample_cantera.yaml");
}

#[test]
fn test_single_species_crud_and_continuity_gate() {
    let mut cat = load_nasa22();
    let initial_len = cat.entries.len();

    let mut elems = BTreeMap::new();
    elems.insert("C".to_string(), 1.0);
    elems.insert("H".to_string(), 4.0);

    // 1. Add valid custom species (constant Cp -> perfectly continuous)
    let good = SpeciesDraft {
        canonical_key: "TEST_CH4_CUSTOM".to_string(),
        raw_name: Some("TEST_CH4_CUSTOM".to_string()),
        note: "unit test".to_string(),
        phase: PhaseKind::Gas,
        elements: elems.clone(),
        t_low: 200.0,
        t_mid: 1000.0,
        t_high: 5000.0,
        coeffs_low: [4.0, 0.0, 0.0, 0.0, 0.0, -9000.0, 1.0],
        coeffs_high: [4.0, 0.0, 0.0, 0.0, 0.0, -9000.0, 1.0],
        p_ref_pa: 101_325.0,
        allow_quarantined: false,
    };
    let added = add_species(&mut cat, good.clone()).expect("add valid species");
    assert_eq!(cat.entries.len(), initial_len + 1);
    assert!(added.entry_id.starts_with("builtin:nasa22:TEST_CH4_CUSTOM:"));

    // 2. Reject duplicate exact entry
    assert_eq!(
        add_species(&mut cat, good.clone()).unwrap_err().kind,
        ThermoDbErrorKind::DuplicateEntry
    );

    // 3. Reject 30+30 continuity failure
    let mut bad_cont = good.clone();
    bad_cont.canonical_key = "BAD_JUMP".to_string();
    bad_cont.coeffs_high[0] = 4.5; // ΔCp/R = 0.5 >> 1e-2
    assert_eq!(
        add_species(&mut cat, bad_cont).unwrap_err().kind,
        ThermoDbErrorKind::ContinuityQuarantined
    );

    // 4. Reject invalid temperature range & non-finite coeffs & empty elements
    let mut bad_temp = good.clone();
    bad_temp.canonical_key = "BAD_T".to_string();
    bad_temp.t_mid = 100.0;
    assert_eq!(
        add_species(&mut cat, bad_temp).unwrap_err().kind,
        ThermoDbErrorKind::ValidationFailed
    );

    let mut bad_nan = good.clone();
    bad_nan.canonical_key = "BAD_NAN".to_string();
    bad_nan.coeffs_low[2] = f64::NAN;
    assert_eq!(
        add_species(&mut cat, bad_nan).unwrap_err().kind,
        ThermoDbErrorKind::ValidationFailed
    );

    let mut bad_elem = good.clone();
    bad_elem.canonical_key = "BAD_EL".to_string();
    bad_elem.elements.clear();
    assert_eq!(
        add_species(&mut cat, bad_elem).unwrap_err().kind,
        ThermoDbErrorKind::ValidationFailed
    );

    // 5. Update species
    let mut updated_draft = good;
    updated_draft.coeffs_low[0] = 4.25;
    updated_draft.coeffs_high[0] = 4.25;
    let updated =
        update_species(&mut cat, &added.entry_id, updated_draft).expect("update valid species");
    assert_ne!(updated.entry_id, added.entry_id);
    assert_eq!(cat.entries.len(), initial_len + 1);

    // 6. Delete species
    let removed = delete_species(&mut cat, &updated.entry_id).expect("delete species");
    assert_eq!(removed.entry_id, updated.entry_id);
    assert_eq!(cat.entries.len(), initial_len);
}

#[test]
fn test_schema_v1_upgrade_and_v2_offline_snapshot_roundtrip() {
    // 1. Lossless read + upgrade of real schema 1.0 project file
    let v1_path = repo_root().join("evidence/w5/w5_ui/verify_b05.gaseq.json");
    let v1_text = fs::read_to_string(&v1_path).expect("read verify_b05.gaseq.json");
    let doc_v1 = load_project_json(&v1_text).expect("load schema 1.0");
    assert_eq!(doc_v1.original_schema_version, "1.0");
    assert_eq!(doc_v1.schema_version, "2.0");
    assert_eq!(doc_v1.catalog_id.as_deref(), Some("nasa22_gas_he.yaml"));
    assert!(doc_v1.raw_fields.contains_key("result_snapshot"));

    // 2. Build merged catalog using NASA-22 + C3Mech CH4 + Burcat H2
    let n22 = load_nasa22();
    let c3 = load_c3mech_raw();
    let bu = load_burcat_local();
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "CH4".to_string(),
        OverrideSpec {
            source_id: "builtin:c3mech_v4.2.0".to_string(),
            entry_id: None,
            reason: "C3Mech CH4".to_string(),
        },
    );
    overrides.insert(
        "H2".to_string(),
        OverrideSpec {
            source_id: "import:burcat_local".to_string(),
            entry_id: None,
            reason: "Burcat H2".to_string(),
        },
    );
    let mode = CatalogMode::Merged {
        priority_order: vec![
            "builtin:nasa22".to_string(),
            "builtin:c3mech_v4.2.0".to_string(),
            "import:burcat_local".to_string(),
        ],
        alias_table: default_alias_table(),
        per_species_override: overrides,
        allow_quarantined: false,
    };
    let merged = merge_catalogs(&[&n22, &c3, &bu], &mode, &FilterMode::IdealNeutralGas)
        .expect("merge for schema 2.0");
    let expected_h2 = merged.entries["H2"].clone();

    let prov = CatalogProvenanceV2::from_merged(&merged);
    // Verify non-builtin Burcat H2 has full embedded 14-coeff snapshot, builtin NASA-22 does not
    let h2_prov = prov
        .species_provenance
        .iter()
        .find(|p| p.species_key == "H2")
        .expect("H2 provenance");
    assert!(!h2_prov.is_builtin);
    assert!(h2_prov.snapshot.is_some());
    let o2_prov = prov
        .species_provenance
        .iter()
        .find(|p| p.species_key == "O2")
        .expect("O2 provenance");
    assert!(o2_prov.is_builtin);
    assert!(o2_prov.snapshot.is_none());

    let doc_v2 = ProjectDocument {
        original_schema_version: "2.0".to_string(),
        schema_version: "2.0".to_string(),
        catalog_hash: prov.merged_catalog_hash.clone(),
        catalog_id: None,
        raw_fields: doc_v1.raw_fields.clone(),
        provenance: prov,
    };

    // Save -> reload deterministically
    let saved_a = save_project_json_v2(&doc_v2).expect("save v2 A");
    let reloaded = load_project_json(&saved_a).expect("reload v2");
    let saved_b = save_project_json_v2(&reloaded).expect("save v2 B");
    assert_eq!(saved_a, saved_b, "schema 2.0 serialization must be deterministic");
    assert_eq!(reloaded.schema_version, "2.0");
    assert_eq!(
        reloaded.provenance.merged_catalog_hash,
        merged.merged_catalog_hash
    );

    // 3. OFFLINE REPLAY: pass ONLY builtins (&[&n22, &c3]) — Burcat file is GONE!
    let restored = restore_offline_entries(&reloaded, &[&n22, &c3])
        .expect("offline replay without Burcat must succeed");
    let restored_h2 = &restored["H2"];
    assert_eq!(restored_h2.entry_id, expected_h2.entry_id);
    assert_eq!(restored_h2.coeffs_low, expected_h2.coeffs_low);
    assert_eq!(restored_h2.coeffs_high, expected_h2.coeffs_high);
    for t in [298.15, 500.0, 1000.0, 1500.0, 2500.0, 3000.0] {
        let a = evaluate_entry(&expected_h2, t).unwrap();
        let b = evaluate_entry(restored_h2, t).unwrap();
        assert_eq!(a, b, "offline snapshot thermo mismatch at T={t} K");
    }

    // 4. Reject future schema version
    let future = r#"{"schema_version":"9.0","catalog_hash":"abc"}"#;
    assert_eq!(
        load_project_json(future).unwrap_err().kind,
        ThermoDbErrorKind::UnsupportedVersion
    );
}
