pub mod json;
pub mod merge;
pub mod nasa7;
pub mod parser;
pub mod schema;
pub mod types;

pub use merge::{
    ConflictCandidate, ConflictReport, CurvePoint, MergedCatalog, SpeciesConflict, ThermoDelta,
    ThermoSample, default_alias_table, emit_cantera_yaml, merge_catalogs,
};
pub use nasa7::{
    CP_JUMP_LIMIT, H_JUMP_LIMIT, S_JUMP_LIMIT, check_continuity, compute_record_sha256,
    evaluate_entry, evaluate_nasa7_dimless, make_entry_id, parse_fortran_float, validate_draft,
    validate_entry,
};
pub use parser::{
    add_species, delete_species, parse_cantera_yaml_catalog, parse_nasa7_chemkin,
    split_burcat_name_and_note, update_species,
};
pub use schema::{
    CatalogProvenanceV2, EmbeddedThermoSnapshot, ProjectDocument, SpeciesProvenance,
    load_project_json, restore_offline_entries, save_project_json_v2, upgrade_v1_to_v2,
};
pub use types::{
    CatalogMode, CatalogSource, ContinuityJump, DiagnosticSeverity, EntryStatus, FilterMode,
    OverrideSpec, ParseDiagnostic, ParsedCatalog, PhaseKind, SpeciesDraft, ThermoDbError,
    ThermoDbErrorKind, ThermoEntry,
};
