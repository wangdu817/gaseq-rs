pub mod advanced;
pub use advanced::*;
pub mod audit;
pub mod catalog;
pub mod feasibility;
pub mod phi;
pub mod rational;
pub mod sha256;
pub mod solver;
pub mod thermo;
pub mod units;
pub use units::{GAS_CONSTANT_SI, Unit, ideal_gas_reference_entropy};

use std::collections::BTreeMap;

macro_rules! quantity {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name(f64);

        impl $name {
            pub fn new(si: f64) -> Result<Self, Error> {
                if si.is_finite() {
                    Ok(Self(si))
                } else {
                    Err(Error::new(ErrorKind::InvalidInput, "non-finite SI quantity"))
                }
            }

            pub fn si(self) -> f64 { self.0 }
        }
    )+};
}

quantity!(
    Temperature,
    Pressure,
    Amount,
    Mass,
    Volume,
    Density,
    SpecificVolume,
    SpecificEnergy,
    SpecificEntropy,
    Energy,
    Entropy,
    MolarMass,
    Velocity
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Element {
    C,
    H,
    O,
    N,
    S,
    Ar,
    He,
}

impl TryFrom<&str> for Element {
    type Error = Error;
    fn try_from(name: &str) -> Result<Self, Error> {
        match name {
            "C" => Ok(Self::C),
            "H" => Ok(Self::H),
            "O" => Ok(Self::O),
            "N" => Ok(Self::N),
            "S" => Ok(Self::S),
            "Ar" => Ok(Self::Ar),
            "He" => Ok(Self::He),
            _ => Err(Error::new(
                ErrorKind::InvalidInput,
                format!("unsupported element {name}"),
            )),
        }
    }
}

pub type SpeciesAmounts = BTreeMap<String, Amount>;
pub type Inventory = BTreeMap<Element, Amount>;

#[derive(Clone, Debug)]
pub struct FeedPhase {
    pub phase_id: String,
    pub amounts: SpeciesAmounts,
}

#[derive(Clone, Copy, Debug)]
pub enum StreamRole {
    Fuel,
    Oxidizer,
    Diluent,
    Other,
}

#[derive(Clone, Debug)]
pub struct FeedStream {
    pub stream_id: String,
    pub role: StreamRole,
    pub amounts: SpeciesAmounts,
    pub source: String,
    pub confirmed: bool,
}

#[derive(Clone, Debug)]
pub struct FeedState {
    pub temperature: Temperature,
    pub pressure: Pressure,
    pub phases: Vec<FeedPhase>,
    pub streams: Vec<FeedStream>,
    pub initial_velocity: Option<Velocity>,
}

#[derive(Clone, Debug)]
pub enum Selection {
    All,
    Only(Vec<String>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eos {
    IdealGas,
    Catalog,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportPolicy {
    Disabled,
    Explicit,
}

#[derive(Clone, Debug)]
pub struct ProductSet {
    pub gas_phase: String,
    pub selection: Selection,
    pub condensed_candidates: Vec<String>,
    pub eos: Eos,
    pub transport_policy: TransportPolicy,
}

#[derive(Clone, Debug)]
pub enum Chemistry {
    Equilibrium,
    Frozen(String),
}
#[derive(Clone, Copy, Debug)]
pub enum Branch {
    Weak,
    Strong,
}
#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Forward,
    Backward,
}
#[derive(Clone, Copy, Debug)]
pub enum WaveSpeed {
    Speed(Velocity),
    Mach(f64),
}

#[derive(Clone, Debug)]
pub enum Target {
    Tp(Temperature, Pressure),
    Hp(SpecificEnergy, Pressure),
    Uv(SpecificEnergy, SpecificVolume),
    Sp(SpecificEntropy, Pressure),
    Sv(SpecificEntropy, SpecificVolume),
    Incident {
        speed: WaveSpeed,
        direction: Direction,
        u1_lab: Velocity,
        branch: Branch,
    },
    Reflected {
        state2: Box<MixtureState>,
        u2_lab: Velocity,
        u_wall: Velocity,
        branch: Branch,
    },
    Cj {
        upstream: Box<MixtureState>,
        branch: Branch,
    },
}

#[derive(Clone, Debug)]
pub enum TargetOrigin {
    Explicit,
    Feed,
    Reference(String),
}

#[derive(Clone, Copy, Debug)]
pub struct SolverPolicy {
    pub relative_tolerance: f64,
    pub max_steps: u32,
    pub max_iterations: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Tolerances {
    pub inventory: f64,
    pub targets: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub max_evaluations: u32,
    pub max_milliseconds: u64,
}

#[derive(Clone, Debug)]
pub struct ProblemSpec {
    pub schema_version: String,
    pub id: String,
    pub page: String,
    pub revision: String,
    pub catalog_hash: String,
    pub feed: FeedState,
    pub products: ProductSet,
    pub chemistry: Chemistry,
    pub target: Target,
    pub origin_of_targets: TargetOrigin,
    pub solver_policy: SolverPolicy,
    pub tolerances: Tolerances,
    pub budget: Budget,
}

#[derive(Clone, Debug)]
pub enum UnavailableReason {
    NotEvaluated,
    Disabled,
    Unsupported,
    MissingParameters,
    Derivative(Error),
}

#[derive(Clone, Debug)]
pub enum Value {
    Available {
        number: f64,
        unit: String,
        method: String,
        error_estimate: Option<f64>,
    },
    Unavailable(UnavailableReason),
}

#[derive(Clone, Debug)]
pub struct ResponseSet {
    pub cp: Value,
    pub cv: Value,
    pub cp_cv: Value,
    pub gamma_s: Value,
    pub a: Value,
}

impl ResponseSet {
    pub fn unavailable() -> Self {
        let value = Value::Unavailable(UnavailableReason::NotEvaluated);
        Self {
            cp: value.clone(),
            cv: value.clone(),
            cp_cv: value.clone(),
            gamma_s: value.clone(),
            a: value,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Responses {
    pub frozen: ResponseSet,
    pub equilibrium: ResponseSet,
}

#[derive(Clone, Copy, Debug)]
pub enum Validity {
    Candidate,
    Checked,
}

#[derive(Clone, Debug)]
pub struct PhaseState {
    pub id: String,
    pub species_amounts: SpeciesAmounts,
    pub amount: Amount,
    pub mass: Mass,
    pub volume: Volume,
    pub mole_fractions: BTreeMap<String, f64>,
    pub mass_fractions: BTreeMap<String, f64>,
    pub density: Density,
    pub molecular_weight: MolarMass,
    pub enthalpy: SpecificEnergy,
    pub internal_energy: SpecificEnergy,
    pub entropy: SpecificEntropy,
    pub transport: Value,
    pub validity: Validity,
}

#[derive(Clone, Debug)]
pub struct MixtureState {
    pub temperature: Temperature,
    pub pressure: Pressure,
    pub mass: Mass,
    pub amount: Amount,
    pub volume: Volume,
    pub density: Density,
    pub specific_volume: SpecificVolume,
    pub total_enthalpy: Energy,
    pub total_internal_energy: Energy,
    pub total_entropy: Entropy,
    pub enthalpy: SpecificEnergy,
    pub internal_energy: SpecificEnergy,
    pub entropy: SpecificEntropy,
    pub bulk_molecular_weight: MolarMass,
    pub element_kmol: Inventory,
    pub phases: Vec<PhaseState>,
    pub responses: Responses,
    pub provenance: String,
    pub validity: Validity,
}

#[derive(Clone, Copy, Debug)]
pub enum Stability {
    Unassessed,
    Stable,
    Unstable,
}

#[derive(Clone, Debug)]
pub struct CheckedState {
    pub state: MixtureState,
    pub inventory_residuals: BTreeMap<Element, f64>,
    pub target_residuals: BTreeMap<String, f64>,
    pub stability: Stability,
    pub checks: Vec<String>,
    pub attempts: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub run_id: String,
    pub page: String,
    pub revision: String,
    pub point_index: usize,
    pub input_hash: String,
    pub initial: Option<CheckedState>,
    pub final_or_stations: Vec<CheckedState>,
    pub status: Result<(), Error>,
    pub diagnostics: Vec<String>,
    pub elapsed: std::time::Duration,
    pub backend_build: BackendIdentity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidInput,
    Infeasible,
    FeasibilityUncertain,
    Unsupported,
    OutOfRange,
    NonConverged,
    UnstablePhase,
    PhaseBoundary,
    NonUnique,
    DerivativeUndefined,
    NoPhysicalBranch,
    BackendFailure,
    ResourceLimit,
    Cancelled,
    Stale,
    DataMismatch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}: {}", self.kind, self.message)
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Debug)]
pub struct CatalogSpecies {
    pub phase: String,
    pub id: String,
    pub raw_name: String,
    pub label: String,
    pub atoms: BTreeMap<Element, u32>,
    pub molecular_weight: MolarMass,
    pub thermo_model: String,
    pub ranges: Vec<Temperature>,
    pub reference_pressure: Pressure,
    pub coefficients: Vec<f64>,
    pub source: String,
    pub license: String,
}

#[derive(Clone, Debug)]
pub struct Catalog {
    pub id: String,
    pub hash: String,
    pub dependencies: Vec<String>,
    pub species: Vec<CatalogSpecies>,
    pub eos: Eos,
    pub bounds: (Temperature, Temperature),
}

#[derive(Clone, Debug)]
pub struct BackendIdentity {
    pub version: String,
    pub git_commit: String,
}
#[derive(Clone, Copy, Debug)]
pub enum StatePair {
    Tp,
    Tv,
    Hp,
}
#[derive(Clone, Debug)]
pub struct Capabilities {
    pub schema_version: u32,
    pub equations_of_state: Vec<Eos>,
    pub state_pairs: Vec<StatePair>,
}

pub trait BackendFactory {
    fn identity(&self) -> Result<BackendIdentity, Error>;
    fn capabilities(&self) -> Capabilities;
    fn open(
        &self,
        catalog: &Catalog,
        policy: SolverPolicy,
    ) -> Result<Box<dyn ThermoBackend>, Error>;
}

pub struct SolveControl<'a> {
    pub budget: Budget,
    pub cancelled: &'a dyn Fn() -> bool,
}

pub trait ThermoBackend {
    fn evaluate(&mut self, feed: &FeedState) -> Result<MixtureState, Error>;
    /// Opt in only for independently qualified target pairs and exact fixed-composition presets.
    fn verified_native_pair(&self, _target: &Target) -> bool {
        false
    }

    /// Opt in to independently audited native HP with a pure graphite candidate.
    fn native_graphite_hp(&self) -> bool {
        false
    }

    /// Opt in only after qualifying the backend's multiphase TV path.
    fn verified_multiphase_tv(&self) -> bool {
        false
    }

    /// Reset the product session to the supplied immutable inventory before each trial.
    fn prepare(&mut self, products: &ProductSet, inventory: &Inventory) -> Result<(), Error>;

    /// Rebuild a failed product session and request an independently generated equilibrium estimate.
    fn prepare_reestimated(
        &mut self,
        _products: &ProductSet,
        _inventory: &Inventory,
    ) -> Result<(), Error> {
        Err(Error::new(
            ErrorKind::Unsupported,
            "backend does not expose re-estimation",
        ))
    }
    fn solve_pair(
        &mut self,
        target: &Target,
        seed: &MixtureState,
        chemistry: &Chemistry,
        control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error>;

    fn at_tp(
        &mut self,
        temperature: Temperature,
        pressure: Pressure,
        seed: &MixtureState,
        chemistry: &Chemistry,
        control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        self.solve_pair(&Target::Tp(temperature, pressure), seed, chemistry, control)
    }

    fn at_tv(
        &mut self,
        _temperature: Temperature,
        _volume: SpecificVolume,
        _seed: &MixtureState,
        _chemistry: &Chemistry,
        _control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        Err(Error::new(ErrorKind::Unsupported, "TV is unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn si_conversion_rejects_overflow_and_non_finite_inputs() {
        assert_eq!(Unit::Celsius.to_si(0.0).unwrap(), 273.15);
        assert_eq!(Unit::Bar.to_si(1.01325).unwrap(), 101_325.0);
        assert_eq!(Unit::KilojoulePerKg.to_si(-5.0).unwrap(), -5000.0);
        assert!(Unit::Bar.to_si(f64::MAX).is_err());
        assert!(Amount::new(f64::NAN).is_err());
    }

    #[test]
    fn element_whitelist_is_case_sensitive() {
        for name in ["C", "H", "O", "N", "S", "Ar", "He"] {
            assert!(Element::try_from(name).is_ok());
        }
        for name in ["AR", "Cl", "e", "he", " H"] {
            assert_eq!(
                Element::try_from(name).unwrap_err().kind,
                ErrorKind::InvalidInput
            );
        }
    }
}
