use std::collections::BTreeMap;
use std::fmt;

/// Source metadata for a thermodynamic catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogSource {
    pub id: String,
    pub label: String,
    pub license: String,
    pub redistributable: bool,
    pub sha256: String,
    pub is_builtin: bool,
    pub citation: String,
    pub usage_terms: String,
}

impl CatalogSource {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        license: impl Into<String>,
        redistributable: bool,
        sha256: impl Into<String>,
        is_builtin: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            license: license.into(),
            redistributable,
            sha256: sha256.into(),
            is_builtin,
            citation: String::new(),
            usage_terms: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PhaseKind {
    Gas,
    Solid,
    Liquid,
    Condensed,
    Unknown(char),
}

impl PhaseKind {
    pub fn from_char(c: char) -> Self {
        match c.to_ascii_uppercase() {
            'G' => Self::Gas,
            'S' => Self::Solid,
            'L' => Self::Liquid,
            'C' => Self::Condensed,
            other => Self::Unknown(other),
        }
    }

    pub fn is_gas(self) -> bool {
        self == Self::Gas
    }

    pub fn is_condensed(self) -> bool {
        matches!(self, Self::Solid | Self::Liquid | Self::Condensed)
    }

    pub fn code(self) -> char {
        match self {
            Self::Gas => 'G',
            Self::Solid => 'S',
            Self::Liquid => 'L',
            Self::Condensed => 'C',
            Self::Unknown(c) => c,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gas => "gas",
            Self::Solid => "solid",
            Self::Liquid => "liquid",
            Self::Condensed => "condensed",
            Self::Unknown(_) => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryStatus {
    Clean,
    Warning,
    Quarantined,
    ParseError,
}

impl EntryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Warning => "warning",
            Self::Quarantined => "quarantined",
            Self::ParseError => "parse_error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContinuityJump {
    pub dcp_r: f64,
    pub dh_rt: f64,
    pub ds_r: f64,
    pub exceeds_limit: bool,
}

impl ContinuityJump {
    pub fn max_metric(self) -> f64 {
        self.dcp_r.max(self.dh_rt).max(self.ds_r)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Warning,
    Quarantine,
    Error,
}

impl DiagnosticSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Quarantine => "quarantine",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub line: usize,
    pub col_range: String,
    pub kind: String,
    pub severity: DiagnosticSeverity,
    pub name: String,
    pub field: String,
    pub raw_value: String,
    pub message: String,
}

/// Complete, provenance-tagged NASA-7 thermodynamic entry.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermoEntry {
    pub entry_id: String,
    pub source_id: String,
    pub canonical_key: String,
    pub name_key: String,
    pub raw_name: String,
    pub note: String,
    pub has_variant_note: bool,
    pub phase: PhaseKind,
    pub raw_phase: char,
    pub elements: BTreeMap<String, f64>,
    pub is_ion: bool,
    pub t_low: f64,
    pub t_mid: f64,
    pub t_high: f64,
    pub coeffs_low: [f64; 7],
    pub coeffs_high: [f64; 7],
    pub p_ref_pa: f64,
    pub source_line: Option<usize>,
    pub record_sha256: String,
    pub status: EntryStatus,
    pub continuity: ContinuityJump,
    pub warnings: Vec<String>,
    pub header_meta: String,
}

impl ThermoEntry {
    pub fn is_graphite(&self) -> bool {
        let up = self.canonical_key.to_ascii_uppercase();
        self.phase.is_condensed() && (up == "C(GR)" || up == "C(S)" || up == "C GRAPHITE")
    }
}

/// Input draft used for single-species CRUD (`add_species`, `update_species`).
#[derive(Clone, Debug, PartialEq)]
pub struct SpeciesDraft {
    pub canonical_key: String,
    pub raw_name: Option<String>,
    pub note: String,
    pub phase: PhaseKind,
    pub elements: BTreeMap<String, f64>,
    pub t_low: f64,
    pub t_mid: f64,
    pub t_high: f64,
    pub coeffs_low: [f64; 7],
    pub coeffs_high: [f64; 7],
    pub p_ref_pa: f64,
    pub allow_quarantined: bool,
}

/// Parsed catalog container with full diagnostics and audit counters.
#[derive(Clone, Debug)]
pub struct ParsedCatalog {
    pub source: CatalogSource,
    pub global_temps: Option<[f64; 3]>,
    pub header_lines: Vec<String>,
    pub entries: Vec<ThermoEntry>,
    pub diagnostics: Vec<ParseDiagnostic>,
    pub anomaly_counts: BTreeMap<String, usize>,
    pub duplicate_exact_names: BTreeMap<String, usize>,
    pub skipped_records: usize,
    pub quarantined_count: usize,
    pub parse_error_count: usize,
}

impl ParsedCatalog {
    pub fn gas_count(&self) -> usize {
        self.entries.iter().filter(|e| e.phase.is_gas()).count()
    }

    pub fn condensed_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.phase.is_condensed())
            .count()
    }

    pub fn ion_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_ion).count()
    }

    pub fn unique_exact_name_count(&self) -> usize {
        let mut set = std::collections::BTreeSet::new();
        for e in &self.entries {
            set.insert(e.raw_name.as_str());
        }
        set.len()
    }

    pub fn find_by_entry_id(&self, entry_id: &str) -> Option<&ThermoEntry> {
        self.entries.iter().find(|e| e.entry_id == entry_id)
    }

    pub fn find_by_canonical_key(&self, key: &str) -> Vec<&ThermoEntry> {
        let key_up = key.to_ascii_uppercase();
        self.entries
            .iter()
            .filter(|e| e.canonical_key.to_ascii_uppercase() == key_up)
            .collect()
    }

    pub fn recompute_counters(&mut self) {
        let mut name_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut quarantined = 0usize;
        let mut parse_errors = 0usize;
        for e in &self.entries {
            *name_counts.entry(e.raw_name.clone()).or_insert(0) += 1;
            match e.status {
                EntryStatus::Quarantined => quarantined += 1,
                EntryStatus::ParseError => parse_errors += 1,
                _ => {}
            }
        }
        self.duplicate_exact_names = name_counts.into_iter().filter(|(_, c)| *c > 1).collect();
        self.quarantined_count = quarantined;
        self.parse_error_count = parse_errors;
    }
}

/// User override locking a specific species to a chosen source/entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverrideSpec {
    pub source_id: String,
    pub entry_id: Option<String>,
    pub reason: String,
}

/// Catalog selection mode (single baseline vs multi-library merged).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogMode {
    Single {
        source_id: String,
    },
    Merged {
        priority_order: Vec<String>,
        alias_table: BTreeMap<String, String>,
        per_species_override: BTreeMap<String, OverrideSpec>,
        allow_quarantined: bool,
    },
}

/// Phase / charge filter policy applied during merge and YAML export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterMode {
    IdealNeutralGas,
    IncludeCondensed { allow_species: Vec<String> },
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermoDbErrorKind {
    InvalidInput,
    ValidationFailed,
    ContinuityQuarantined,
    NotFound,
    DuplicateEntry,
    ParseError,
    SchemaError,
    DataMismatch,
    UnsupportedVersion,
    MergeError,
    IoError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThermoDbError {
    pub kind: ThermoDbErrorKind,
    pub message: String,
    pub details: Vec<String>,
}

impl ThermoDbError {
    pub fn new(kind: ThermoDbErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            details: Vec::new(),
        }
    }

    pub fn with_details(
        kind: ThermoDbErrorKind,
        message: impl Into<String>,
        details: Vec<String>,
    ) -> Self {
        Self {
            kind,
            message: message.into(),
            details,
        }
    }
}

impl fmt::Display for ThermoDbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.details.is_empty() {
            write!(f, "{:?}: {}", self.kind, self.message)
        } else {
            write!(
                f,
                "{:?}: {} [{}]",
                self.kind,
                self.message,
                self.details.join("; ")
            )
        }
    }
}

impl std::error::Error for ThermoDbError {}
