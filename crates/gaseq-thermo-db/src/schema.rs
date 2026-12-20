//! `.gaseq.json` `schema 2.0` provenance persistence with lossless `schema 1.0`
//! upgrade and offline NASA-7 snapshot embedding for non-builtin sources.
use std::collections::BTreeMap;

use crate::json::{JsonValue, parse_json};
use crate::merge::MergedCatalog;
use crate::nasa7::{check_continuity, compute_record_sha256, detect_ion};
use crate::types::{
    CatalogMode, EntryStatus, OverrideSpec, ParsedCatalog, PhaseKind, ThermoDbError,
    ThermoDbErrorKind, ThermoEntry,
};

pub const SCHEMA_V1: &str = "1.0";
pub const SCHEMA_V2: &str = "2.0";

/// Embedded full-precision NASA-7 snapshot for offline lossless replay when a
/// non-builtin source (e.g. `import:burcat_local`, `custom:user`) is removed or moved.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddedThermoSnapshot {
    pub raw_name: String,
    pub canonical_key: String,
    pub note: String,
    pub has_variant_note: bool,
    pub phase: PhaseKind,
    pub elements: BTreeMap<String, f64>,
    pub t_low: f64,
    pub t_mid: f64,
    pub t_high: f64,
    pub coeffs_low: [f64; 7],
    pub coeffs_high: [f64; 7],
    pub p_ref_pa: f64,
    pub record_sha256: String,
}

impl EmbeddedThermoSnapshot {
    pub fn from_entry(entry: &ThermoEntry) -> Self {
        Self {
            raw_name: entry.raw_name.clone(),
            canonical_key: entry.canonical_key.clone(),
            note: entry.note.clone(),
            has_variant_note: entry.has_variant_note,
            phase: entry.phase,
            elements: entry.elements.clone(),
            t_low: entry.t_low,
            t_mid: entry.t_mid,
            t_high: entry.t_high,
            coeffs_low: entry.coeffs_low,
            coeffs_high: entry.coeffs_high,
            p_ref_pa: entry.p_ref_pa,
            record_sha256: entry.record_sha256.clone(),
        }
    }

    pub fn verify_and_materialize(
        &self,
        source_id: &str,
        entry_id: &str,
    ) -> Result<ThermoEntry, ThermoDbError> {
        let recomputed = compute_record_sha256(
            &self.raw_name,
            &self.canonical_key,
            self.phase.code(),
            &self.elements,
            self.t_low,
            self.t_mid,
            self.t_high,
            &self.coeffs_low,
            &self.coeffs_high,
            self.p_ref_pa,
        );
        if recomputed != self.record_sha256 {
            return Err(ThermoDbError::new(
                ThermoDbErrorKind::DataMismatch,
                format!(
                    "embedded snapshot SHA-256 mismatch for '{entry_id}': expected {}, got {recomputed}",
                    self.record_sha256
                ),
            ));
        }
        let continuity = check_continuity(&self.coeffs_low, &self.coeffs_high, self.t_mid);
        let status = if continuity.exceeds_limit {
            EntryStatus::Quarantined
        } else {
            EntryStatus::Clean
        };
        let is_ion = detect_ion(&self.canonical_key, &self.elements);
        Ok(ThermoEntry {
            entry_id: entry_id.to_string(),
            source_id: source_id.to_string(),
            canonical_key: self.canonical_key.clone(),
            name_key: self.canonical_key.to_ascii_uppercase(),
            raw_name: self.raw_name.clone(),
            note: self.note.clone(),
            has_variant_note: self.has_variant_note,
            phase: self.phase,
            raw_phase: self.phase.code(),
            elements: self.elements.clone(),
            is_ion,
            t_low: self.t_low,
            t_mid: self.t_mid,
            t_high: self.t_high,
            coeffs_low: self.coeffs_low,
            coeffs_high: self.coeffs_high,
            p_ref_pa: self.p_ref_pa,
            source_line: None,
            record_sha256: self.record_sha256.clone(),
            status,
            continuity,
            warnings: Vec::new(),
            header_meta: "SNAPSHOT".to_string(),
        })
    }
}

/// Per-species provenance record inside `.gaseq.json` `schema 2.0`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeciesProvenance {
    pub species_key: String,
    pub source_id: String,
    pub entry_id: String,
    pub p_ref_pa: f64,
    pub record_sha256: String,
    pub is_builtin: bool,
    pub snapshot: Option<EmbeddedThermoSnapshot>,
}

/// `schema 2.0` catalog provenance bundle.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogProvenanceV2 {
    pub catalog_mode: String, // "single" | "merged"
    pub single_source_id: Option<String>,
    pub priority_order: Vec<String>,
    pub alias_table: BTreeMap<String, String>,
    pub per_species_override: BTreeMap<String, OverrideSpec>,
    pub allow_quarantined: bool,
    pub merged_catalog_hash: String,
    pub species_provenance: Vec<SpeciesProvenance>,
}

impl CatalogProvenanceV2 {
    /// Build a `schema 2.0` provenance bundle from a `MergedCatalog`, automatically
    /// embedding 14 `f64` NASA-7 coefficient snapshots for all non-builtin entries.
    pub fn from_merged(merged: &MergedCatalog) -> Self {
        let builtin_map: BTreeMap<&str, bool> = merged
            .source_manifests
            .iter()
            .map(|s| (s.id.as_str(), s.is_builtin))
            .collect();

        let (catalog_mode, single_source_id, priority_order, alias_table, per_species_override, allow_quarantined) =
            match &merged.mode {
                CatalogMode::Single { source_id } => (
                    "single".to_string(),
                    Some(source_id.clone()),
                    vec![source_id.clone()],
                    BTreeMap::new(),
                    BTreeMap::new(),
                    false,
                ),
                CatalogMode::Merged {
                    priority_order,
                    alias_table,
                    per_species_override,
                    allow_quarantined,
                } => (
                    "merged".to_string(),
                    None,
                    priority_order.clone(),
                    alias_table.clone(),
                    per_species_override.clone(),
                    *allow_quarantined,
                ),
            };

        let species_provenance = merged
            .entries
            .iter()
            .map(|(species_key, entry)| {
                let is_builtin = builtin_map
                    .get(entry.source_id.as_str())
                    .copied()
                    .unwrap_or(false);
                let snapshot = if is_builtin {
                    None
                } else {
                    Some(EmbeddedThermoSnapshot::from_entry(entry))
                };
                SpeciesProvenance {
                    species_key: species_key.clone(),
                    source_id: entry.source_id.clone(),
                    entry_id: entry.entry_id.clone(),
                    p_ref_pa: entry.p_ref_pa,
                    record_sha256: entry.record_sha256.clone(),
                    is_builtin,
                    snapshot,
                }
            })
            .collect();

        Self {
            catalog_mode,
            single_source_id,
            priority_order,
            alias_table,
            per_species_override,
            allow_quarantined,
            merged_catalog_hash: merged.merged_catalog_hash.clone(),
            species_provenance,
        }
    }
}

/// In-memory representation of a `.gaseq.json` project document (supports `1.0` and `2.0`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectDocument {
    pub original_schema_version: String,
    pub schema_version: String,
    pub catalog_hash: String,
    pub catalog_id: Option<String>,
    pub raw_fields: BTreeMap<String, JsonValue>,
    pub provenance: CatalogProvenanceV2,
}

/// Upgrade a `schema 1.0` project JSON object losslessly to the in-memory `schema 2.0` model.
pub fn upgrade_v1_to_v2(
    raw_fields: BTreeMap<String, JsonValue>,
) -> Result<ProjectDocument, ThermoDbError> {
    let catalog_hash = raw_fields
        .get("catalog_hash")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::SchemaError,
                "schema 1.0 missing string field 'catalog_hash'",
            )
        })?
        .to_string();
    let catalog_id = raw_fields
        .get("catalog_id")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let source_id = catalog_id
        .clone()
        .unwrap_or_else(|| "builtin:nasa22".to_string());

    let provenance = CatalogProvenanceV2 {
        catalog_mode: "single".to_string(),
        single_source_id: Some(source_id.clone()),
        priority_order: vec![source_id],
        alias_table: BTreeMap::new(),
        per_species_override: BTreeMap::new(),
        allow_quarantined: false,
        merged_catalog_hash: catalog_hash.clone(),
        species_provenance: Vec::new(),
    };

    Ok(ProjectDocument {
        original_schema_version: SCHEMA_V1.to_string(),
        schema_version: SCHEMA_V2.to_string(),
        catalog_hash,
        catalog_id,
        raw_fields,
        provenance,
    })
}

/// Load a `.gaseq.json` file supporting both `schema 1.0` (losslessly upgraded) and `2.0`.
/// Rejects future/unknown major versions.
pub fn load_project_json(json_str: &str) -> Result<ProjectDocument, ThermoDbError> {
    let root = parse_json(json_str)?;
    let obj = root
        .as_object()
        .cloned()
        .ok_or_else(|| ThermoDbError::new(ThermoDbErrorKind::SchemaError, "root must be JSON object"))?;

    let ver = obj
        .get("schema_version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::SchemaError,
                "missing string field 'schema_version'",
            )
        })?
        .to_string();

    match ver.as_str() {
        SCHEMA_V1 => upgrade_v1_to_v2(obj),
        SCHEMA_V2 => {
            let catalog_hash = obj
                .get("catalog_hash")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    ThermoDbError::new(
                        ThermoDbErrorKind::SchemaError,
                        "schema 2.0 missing 'catalog_hash'",
                    )
                })?
                .to_string();
            let catalog_id = obj
                .get("catalog_id")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let prov_val = obj.get("catalog_provenance").ok_or_else(|| {
                ThermoDbError::new(
                    ThermoDbErrorKind::SchemaError,
                    "schema 2.0 missing 'catalog_provenance'",
                )
            })?;
            let provenance = decode_provenance(prov_val)?;
            Ok(ProjectDocument {
                original_schema_version: SCHEMA_V2.to_string(),
                schema_version: SCHEMA_V2.to_string(),
                catalog_hash,
                catalog_id,
                raw_fields: obj,
                provenance,
            })
        }
        other => Err(ThermoDbError::new(
            ThermoDbErrorKind::UnsupportedVersion,
            format!("unsupported .gaseq.json schema_version '{other}'"),
        )),
    }
}

/// Serialize a `ProjectDocument` as deterministic UTF-8 `.gaseq.json` `schema 2.0`.
pub fn save_project_json_v2(doc: &ProjectDocument) -> Result<String, ThermoDbError> {
    let mut map = doc.raw_fields.clone();
    map.insert(
        "schema_version".to_string(),
        JsonValue::String(SCHEMA_V2.to_string()),
    );
    map.insert(
        "catalog_hash".to_string(),
        JsonValue::String(doc.provenance.merged_catalog_hash.clone()),
    );
    if let Some(ref cid) = doc.catalog_id {
        map.insert("catalog_id".to_string(), JsonValue::String(cid.clone()));
    }
    map.insert(
        "catalog_provenance".to_string(),
        encode_provenance(&doc.provenance),
    );
    JsonValue::Object(map).to_json_string(true)
}

/// Reconstruct all active species entries from a `schema 2.0` project document offline.
/// Non-builtin entries are materialized directly from embedded 14-coefficient snapshots
/// and SHA-256 verified, so local imported files (e.g. Burcat) can be deleted or moved.
pub fn restore_offline_entries(
    doc: &ProjectDocument,
    available_builtins: &[&ParsedCatalog],
) -> Result<BTreeMap<String, ThermoEntry>, ThermoDbError> {
    let mut restored = BTreeMap::new();
    for sp in &doc.provenance.species_provenance {
        if let Some(ref snap) = sp.snapshot {
            let entry = snap.verify_and_materialize(&sp.source_id, &sp.entry_id)?;
            if entry.record_sha256 != sp.record_sha256 {
                return Err(ThermoDbError::new(
                    ThermoDbErrorKind::DataMismatch,
                    format!(
                        "provenance record_sha256 mismatch for '{}' ({})",
                        sp.species_key, sp.entry_id
                    ),
                ));
            }
            restored.insert(sp.species_key.clone(), entry);
        } else {
            let builtin = available_builtins
                .iter()
                .find(|c| c.source.id == sp.source_id)
                .ok_or_else(|| {
                    ThermoDbError::new(
                        ThermoDbErrorKind::DataMismatch,
                        format!(
                            "builtin source '{}' required for '{}' is not available and no snapshot is embedded",
                            sp.source_id, sp.species_key
                        ),
                    )
                })?;
            let entry = builtin
                .find_by_entry_id(&sp.entry_id)
                .ok_or_else(|| {
                    ThermoDbError::new(
                        ThermoDbErrorKind::DataMismatch,
                        format!(
                            "entry '{}' not found in builtin source '{}'",
                            sp.entry_id, sp.source_id
                        ),
                    )
                })?;
            if entry.record_sha256 != sp.record_sha256 {
                return Err(ThermoDbError::new(
                    ThermoDbErrorKind::DataMismatch,
                    format!(
                        "builtin record_sha256 mismatch for '{}' ({})",
                        sp.species_key, sp.entry_id
                    ),
                ));
            }
            restored.insert(sp.species_key.clone(), entry.clone());
        }
    }
    Ok(restored)
}

fn encode_provenance(p: &CatalogProvenanceV2) -> JsonValue {
    let mut obj = BTreeMap::new();
    obj.insert(
        "catalog_mode".to_string(),
        JsonValue::String(p.catalog_mode.clone()),
    );
    if let Some(ref sid) = p.single_source_id {
        obj.insert(
            "single_source_id".to_string(),
            JsonValue::String(sid.clone()),
        );
    }
    obj.insert(
        "priority_order".to_string(),
        JsonValue::Array(
            p.priority_order
                .iter()
                .map(|s| JsonValue::String(s.clone()))
                .collect(),
        ),
    );
    let mut aliases = BTreeMap::new();
    for (k, v) in &p.alias_table {
        aliases.insert(k.clone(), JsonValue::String(v.clone()));
    }
    obj.insert("alias_table".to_string(), JsonValue::Object(aliases));

    let mut overrides = BTreeMap::new();
    for (k, ov) in &p.per_species_override {
        let mut om = BTreeMap::new();
        om.insert(
            "source_id".to_string(),
            JsonValue::String(ov.source_id.clone()),
        );
        om.insert(
            "entry_id".to_string(),
            match &ov.entry_id {
                Some(eid) => JsonValue::String(eid.clone()),
                None => JsonValue::Null,
            },
        );
        om.insert("reason".to_string(), JsonValue::String(ov.reason.clone()));
        overrides.insert(k.clone(), JsonValue::Object(om));
    }
    obj.insert(
        "per_species_override".to_string(),
        JsonValue::Object(overrides),
    );
    obj.insert(
        "allow_quarantined".to_string(),
        JsonValue::Bool(p.allow_quarantined),
    );
    obj.insert(
        "merged_catalog_hash".to_string(),
        JsonValue::String(p.merged_catalog_hash.clone()),
    );

    let sp_arr = p
        .species_provenance
        .iter()
        .map(|sp| {
            let mut sm = BTreeMap::new();
            sm.insert(
                "species_key".to_string(),
                JsonValue::String(sp.species_key.clone()),
            );
            sm.insert(
                "source_id".to_string(),
                JsonValue::String(sp.source_id.clone()),
            );
            sm.insert(
                "entry_id".to_string(),
                JsonValue::String(sp.entry_id.clone()),
            );
            sm.insert("p_ref_pa".to_string(), JsonValue::Number(sp.p_ref_pa));
            sm.insert(
                "record_sha256".to_string(),
                JsonValue::String(sp.record_sha256.clone()),
            );
            sm.insert("is_builtin".to_string(), JsonValue::Bool(sp.is_builtin));
            if let Some(ref snap) = sp.snapshot {
                sm.insert("snapshot".to_string(), encode_snapshot(snap));
            }
            JsonValue::Object(sm)
        })
        .collect();
    obj.insert("species_provenance".to_string(), JsonValue::Array(sp_arr));
    JsonValue::Object(obj)
}

fn encode_snapshot(s: &EmbeddedThermoSnapshot) -> JsonValue {
    let mut obj = BTreeMap::new();
    obj.insert(
        "raw_name".to_string(),
        JsonValue::String(s.raw_name.clone()),
    );
    obj.insert(
        "canonical_key".to_string(),
        JsonValue::String(s.canonical_key.clone()),
    );
    obj.insert("note".to_string(), JsonValue::String(s.note.clone()));
    obj.insert(
        "has_variant_note".to_string(),
        JsonValue::Bool(s.has_variant_note),
    );
    obj.insert(
        "phase".to_string(),
        JsonValue::String(s.phase.code().to_string()),
    );
    let mut elems = BTreeMap::new();
    for (k, v) in &s.elements {
        elems.insert(k.clone(), JsonValue::Number(*v));
    }
    obj.insert("elements".to_string(), JsonValue::Object(elems));
    obj.insert("t_low".to_string(), JsonValue::Number(s.t_low));
    obj.insert("t_mid".to_string(), JsonValue::Number(s.t_mid));
    obj.insert("t_high".to_string(), JsonValue::Number(s.t_high));
    obj.insert(
        "coeffs_low".to_string(),
        JsonValue::Array(s.coeffs_low.iter().map(|&v| JsonValue::Number(v)).collect()),
    );
    obj.insert(
        "coeffs_high".to_string(),
        JsonValue::Array(
            s.coeffs_high
                .iter()
                .map(|&v| JsonValue::Number(v))
                .collect(),
        ),
    );
    obj.insert("p_ref_pa".to_string(), JsonValue::Number(s.p_ref_pa));
    obj.insert(
        "record_sha256".to_string(),
        JsonValue::String(s.record_sha256.clone()),
    );
    JsonValue::Object(obj)
}

fn decode_provenance(v: &JsonValue) -> Result<CatalogProvenanceV2, ThermoDbError> {
    let obj = v.as_object().ok_or_else(|| {
        ThermoDbError::new(
            ThermoDbErrorKind::SchemaError,
            "catalog_provenance must be object",
        )
    })?;
    let catalog_mode = req_str(obj, "catalog_mode")?;
    let single_source_id = obj
        .get("single_source_id")
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let priority_order = obj
        .get("priority_order")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut alias_table = BTreeMap::new();
    if let Some(am) = obj.get("alias_table").and_then(|x| x.as_object()) {
        for (k, val) in am {
            if let Some(s) = val.as_str() {
                alias_table.insert(k.clone(), s.to_string());
            }
        }
    }
    let mut per_species_override = BTreeMap::new();
    if let Some(om) = obj.get("per_species_override").and_then(|x| x.as_object()) {
        for (k, val) in om {
            let sub = val.as_object().ok_or_else(|| {
                ThermoDbError::new(
                    ThermoDbErrorKind::SchemaError,
                    format!("override '{k}' must be object"),
                )
            })?;
            per_species_override.insert(
                k.clone(),
                OverrideSpec {
                    source_id: req_str(sub, "source_id")?,
                    entry_id: sub
                        .get("entry_id")
                        .and_then(|x| x.as_str())
                        .map(str::to_string),
                    reason: sub
                        .get("reason")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                },
            );
        }
    }
    let allow_quarantined = obj
        .get("allow_quarantined")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let merged_catalog_hash = req_str(obj, "merged_catalog_hash")?;

    let mut species_provenance = Vec::new();
    if let Some(arr) = obj.get("species_provenance").and_then(|x| x.as_array()) {
        for item in arr {
            let sm = item.as_object().ok_or_else(|| {
                ThermoDbError::new(
                    ThermoDbErrorKind::SchemaError,
                    "species_provenance item must be object",
                )
            })?;
            let snapshot = if let Some(sv) = sm.get("snapshot") {
                Some(decode_snapshot(sv)?)
            } else {
                None
            };
            species_provenance.push(SpeciesProvenance {
                species_key: req_str(sm, "species_key")?,
                source_id: req_str(sm, "source_id")?,
                entry_id: req_str(sm, "entry_id")?,
                p_ref_pa: req_f64(sm, "p_ref_pa")?,
                record_sha256: req_str(sm, "record_sha256")?,
                is_builtin: sm
                    .get("is_builtin")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                snapshot,
            });
        }
    }

    Ok(CatalogProvenanceV2 {
        catalog_mode,
        single_source_id,
        priority_order,
        alias_table,
        per_species_override,
        allow_quarantined,
        merged_catalog_hash,
        species_provenance,
    })
}

fn decode_snapshot(v: &JsonValue) -> Result<EmbeddedThermoSnapshot, ThermoDbError> {
    let obj = v.as_object().ok_or_else(|| {
        ThermoDbError::new(ThermoDbErrorKind::SchemaError, "snapshot must be object")
    })?;
    let phase_s = req_str(obj, "phase")?;
    let phase_ch = phase_s.chars().next().unwrap_or('G');
    let mut elements = BTreeMap::new();
    if let Some(em) = obj.get("elements").and_then(|x| x.as_object()) {
        for (k, val) in em {
            let n = val.as_f64().ok_or_else(|| {
                ThermoDbError::new(
                    ThermoDbErrorKind::SchemaError,
                    format!("element '{k}' count must be number"),
                )
            })?;
            elements.insert(k.clone(), n);
        }
    }
    Ok(EmbeddedThermoSnapshot {
        raw_name: req_str(obj, "raw_name")?,
        canonical_key: req_str(obj, "canonical_key")?,
        note: obj
            .get("note")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        has_variant_note: obj
            .get("has_variant_note")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        phase: PhaseKind::from_char(phase_ch),
        elements,
        t_low: req_f64(obj, "t_low")?,
        t_mid: req_f64(obj, "t_mid")?,
        t_high: req_f64(obj, "t_high")?,
        coeffs_low: req_coeff7(obj, "coeffs_low")?,
        coeffs_high: req_coeff7(obj, "coeffs_high")?,
        p_ref_pa: req_f64(obj, "p_ref_pa")?,
        record_sha256: req_str(obj, "record_sha256")?,
    })
}

fn req_str(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<String, ThermoDbError> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::SchemaError,
                format!("missing string field '{key}'"),
            )
        })
}

fn req_f64(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<f64, ThermoDbError> {
    obj.get(key).and_then(|v| v.as_f64()).ok_or_else(|| {
        ThermoDbError::new(
            ThermoDbErrorKind::SchemaError,
            format!("missing numeric field '{key}'"),
        )
    })
}

fn req_coeff7(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<[f64; 7], ThermoDbError> {
    let arr = obj
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::SchemaError,
                format!("missing array field '{key}'"),
            )
        })?;
    if arr.len() != 7 {
        return Err(ThermoDbError::new(
            ThermoDbErrorKind::SchemaError,
            format!("field '{key}' must have exactly 7 coefficients, got {}", arr.len()),
        ));
    }
    let mut out = [0.0f64; 7];
    for (i, v) in arr.iter().enumerate() {
        out[i] = v.as_f64().ok_or_else(|| {
            ThermoDbError::new(
                ThermoDbErrorKind::SchemaError,
                format!("{key}[{i}] must be finite number"),
            )
        })?;
    }
    Ok(out)
}
