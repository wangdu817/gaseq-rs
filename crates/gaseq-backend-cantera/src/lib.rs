#[cfg(not(feature = "ct40-probe"))]
mod multispecies;
#[cfg(not(feature = "ct40-probe"))]
pub use multispecies::{
    CanteraWaveGas, FixedDefect, diagnose_raw, enable_qualification_warnings, protected_diagnostic,
    route_qualification_logs_to_stderr,
};

use gaseq_domain::{
    Amount, BackendFactory, BackendIdentity, Capabilities, Catalog, Chemistry, Density, Element,
    Energy, Entropy, Eos, Error, ErrorKind, FeedState, Inventory, Mass, MixtureState, MolarMass,
    PhaseState, Pressure, ProductSet, ResponseSet, Responses, Selection, SolveControl,
    SolverPolicy, SpecificEnergy, SpecificEntropy, SpecificVolume, StatePair, Target, Temperature,
    ThermoBackend, TransportPolicy, UnavailableReason, Validity, Value, Volume,
};
use std::{marker::PhantomData, rc::Rc};

#[cfg(not(any(feature = "ct32-prod", feature = "ct32-cxx20", feature = "ct40-probe")))]
compile_error!("select a Cantera build profile");
#[cfg(any(
    all(feature = "ct32-prod", feature = "ct32-cxx20"),
    all(feature = "ct32-prod", feature = "ct40-probe"),
    all(feature = "ct32-cxx20", feature = "ct40-probe")
))]
compile_error!("Cantera build profiles are mutually exclusive");

#[cxx::bridge(namespace = "gaseq")]
mod ffi {
    struct NativeState {
        temperature: f64,
        pressure: f64,
        kmol: f64,
        volume: f64,
        density: f64,
        molecular_weight: f64,
        enthalpy: f64,
        internal_energy: f64,
        entropy: f64,
        mole_fractions: Vec<f64>,
        mass_fractions: Vec<f64>,
        element_kmol: Vec<f64>,
    }

    unsafe extern "C++" {
        include!("gaseq-backend-cantera/cpp/smoke.hpp");

        type Session;
        fn version() -> Result<String>;
        fn git_commit() -> Result<String>;
        fn new_session() -> Result<UniquePtr<Session>>;
        fn evaluate(
            self: Pin<&mut Session>,
            amounts: &[f64],
            temperature: f64,
            pressure: f64,
        ) -> Result<NativeState>;
        fn solve(
            self: Pin<&mut Session>,
            amounts: &[f64],
            seed_temp: f64,
            pressure: f64,
            target: f64,
            pair: u8,
            rtol: f64,
            steps: i32,
            iterations: i32,
        ) -> Result<NativeState>;
        fn check_phase(self: &Session, name: &str) -> Result<()>;
    }
}

pub const SMOKE_PHASE: &str = "smoke-gas";
const SPECIES: [&str; 4] = ["H2", "O2", "H2O", "AR"];
const ELEMENTS: [Element; 3] = [Element::H, Element::O, Element::Ar];
const CATALOG_ID: &str = "w1-inline-constant-cp";
const CATALOG_HASH: &str = env!("GASEQ_SMOKE_INPUT_SHA256");

pub fn smoke_catalog() -> Catalog {
    use Element::{Ar, H, O};
    // The compiled fixture also checks order and exact names against the native phase.
    let data = [
        ("H2", 2.016, vec![(H, 2)], [0.0, 130.68, 29.0]),
        ("O2", 31.998, vec![(O, 2)], [0.0, 205.15, 30.0]),
        (
            "H2O",
            18.015,
            vec![(H, 2), (O, 1)],
            [-241826.0, 188.83, 38.0],
        ),
        ("AR", 39.95, vec![(Ar, 1)], [0.0, 154.85, 20.786]),
    ];
    let bounds = (
        Temperature::new(200.0).unwrap(),
        Temperature::new(6000.0).unwrap(),
    );
    Catalog {
        id: CATALOG_ID.into(),
        hash: CATALOG_HASH.into(),
        dependencies: vec![],
        species: data
            .into_iter()
            .map(
                |(name, molecular_weight, atoms, coeffs)| gaseq_domain::CatalogSpecies {
                    phase: SMOKE_PHASE.into(),
                    id: name.into(),
                    raw_name: name.into(),
                    label: name.into(),
                    atoms: atoms.into_iter().collect(),
                    molecular_weight: MolarMass::new(molecular_weight).unwrap(),
                    thermo_model: "constant-cp".into(),
                    ranges: vec![bounds.0, bounds.1],
                    reference_pressure: Pressure::new(101325.0).unwrap(),
                    coefficients: coeffs.into_iter().map(|value| value * 1000.0).collect(),
                    source: "W1 embedded synthetic smoke fixture".into(),
                    license: "BSD-3-Clause".into(),
                },
            )
            .collect(),
        eos: Eos::IdealGas,
        bounds,
    }
}

fn failure(error: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::BackendFailure, error.to_string())
}

pub struct CanteraFactory;

impl CanteraFactory {
    pub fn validate_smoke_bridge_input(&self, amounts: &[f64]) -> Result<(), Error> {
        let mut session = ffi::new_session().map_err(failure)?;
        if session.is_null() {
            return Err(failure("null native session"));
        }
        session
            .pin_mut()
            .evaluate(amounts, 1200.0, 101325.0)
            .map(|_| ())
            .map_err(|error| Error::new(ErrorKind::InvalidInput, error.what()))
    }
    pub fn validate_smoke_phase(&self, name: &str) -> Result<(), Error> {
        let session = ffi::new_session().map_err(failure)?;
        let session = session
            .as_ref()
            .ok_or_else(|| failure("null native session"))?;
        session
            .check_phase(name)
            .map_err(|error| Error::new(ErrorKind::InvalidInput, error.what()))
    }
}

impl BackendFactory for CanteraFactory {
    fn identity(&self) -> Result<BackendIdentity, Error> {
        let version = ffi::version().map_err(failure)?;
        if version != env!("GASEQ_CAN_COMPILED_VERSION") {
            return Err(Error::new(
                ErrorKind::DataMismatch,
                format!("Cantera runtime version {version} differs from the SDK"),
            ));
        }
        Ok(BackendIdentity {
            version,
            git_commit: ffi::git_commit().map_err(failure)?,
        })
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            schema_version: 1,
            equations_of_state: vec![Eos::IdealGas],
            state_pairs: {
                #[cfg(feature = "ct40-probe")]
                {
                    vec![StatePair::Tp, StatePair::Hp]
                }
                #[cfg(not(feature = "ct40-probe"))]
                {
                    vec![StatePair::Tp, StatePair::Tv, StatePair::Hp]
                }
            },
        }
    }

    fn open(
        &self,
        catalog: &Catalog,
        policy: SolverPolicy,
    ) -> Result<Box<dyn ThermoBackend>, Error> {
        if !(policy.relative_tolerance > 0.0 && policy.relative_tolerance < 1.0)
            || policy.max_steps == 0
            || policy.max_iterations == 0
            || i32::try_from(policy.max_steps).is_err()
            || i32::try_from(policy.max_iterations).is_err()
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid equilibrium solver policy",
            ));
        }
        if catalog.id != CATALOG_ID || catalog.hash != CATALOG_HASH {
            #[cfg(not(feature = "ct40-probe"))]
            return multispecies::open(catalog, policy);
            #[cfg(feature = "ct40-probe")]
            return Err(Error::new(
                ErrorKind::Unsupported,
                "probe supports the W1 smoke catalog",
            ));
        }
        let native = ffi::new_session().map_err(failure)?;
        if native.is_null() {
            return Err(failure("null native session"));
        }
        Ok(Box::new(CanteraSession {
            native,
            policy,
            prepared: None,
            local: PhantomData,
        }))
    }
}

struct CanteraSession {
    native: cxx::UniquePtr<ffi::Session>,
    policy: SolverPolicy,
    prepared: Option<Inventory>,
    local: PhantomData<Rc<()>>,
}

fn validate_amounts(values: &[f64; 4]) -> Result<(), Error> {
    let total: f64 = values.iter().sum();
    if values.iter().any(|amount| *amount < 0.0) || !total.is_finite() || total <= 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "expected positive total and nonnegative species amounts",
        ));
    }
    Ok(())
}

impl CanteraSession {
    fn check_live(&self) -> Result<(), Error> {
        if self.native.is_null() {
            Err(failure("native session discarded following failure"))
        } else {
            Ok(())
        }
    }

    fn finish(
        &mut self,
        result: Result<ffi::NativeState, cxx::Exception>,
    ) -> Result<MixtureState, Error> {
        let state = result.map_err(failure).and_then(native_state);
        if state.is_err() {
            self.native = cxx::UniquePtr::null();
            self.prepared = None;
        }
        state
    }
}

impl ThermoBackend for CanteraSession {
    fn evaluate(&mut self, feed: &FeedState) -> Result<MixtureState, Error> {
        self.check_live()?;
        self.prepared = None;
        let [phase] = feed.phases.as_slice() else {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "expected one smoke feed phase",
            ));
        };
        if phase.phase_id != SMOKE_PHASE
            || !feed.streams.is_empty()
            || !(200.0..=6000.0).contains(&feed.temperature.si())
            || feed.pressure.si() <= 0.0
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid smoke feed phase, streams or TP",
            ));
        }
        let mut amounts = [0.0; 4];
        for (name, amount) in &phase.amounts {
            let i = SPECIES
                .iter()
                .position(|species| *species == name)
                .ok_or_else(|| {
                    Error::new(ErrorKind::InvalidInput, format!("unknown species {name}"))
                })?;
            amounts[i] = amount.si();
        }
        validate_amounts(&amounts)?;
        let result =
            self.native
                .pin_mut()
                .evaluate(&amounts, feed.temperature.si(), feed.pressure.si());
        self.finish(result)
    }

    fn prepare(&mut self, products: &ProductSet, inventory: &Inventory) -> Result<(), Error> {
        self.check_live()?;
        self.prepared = None;
        if products.gas_phase != SMOKE_PHASE
            || !matches!(products.selection, Selection::All)
            || !products.condensed_candidates.is_empty()
            || products.eos != Eos::IdealGas
            || products.transport_policy != TransportPolicy::Disabled
        {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "smoke backend supports the single complete ideal gas phase",
            ));
        }
        if inventory.len() != ELEMENTS.len()
            || ELEMENTS.iter().any(|element| {
                inventory
                    .get(element)
                    .is_none_or(|amount| amount.si() < 0.0)
            })
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid product element inventory",
            ));
        }
        self.prepared = Some(inventory.clone());
        Ok(())
    }

    fn solve_pair(
        &mut self,
        target: &Target,
        seed: &MixtureState,
        chemistry: &Chemistry,
        control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        self.check_live()?;
        if (control.cancelled)() {
            return Err(Error::new(ErrorKind::Cancelled, "cancelled before solve"));
        }
        if control.budget.max_evaluations == 0 {
            return Err(Error::new(ErrorKind::ResourceLimit, "no evaluation budget"));
        }
        if !matches!(chemistry, Chemistry::Equilibrium) {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "only equilibrium is implemented",
            ));
        }
        let [phase] = seed.phases.as_slice() else {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "expected one seed phase",
            ));
        };
        if self.prepared.as_ref() != Some(&seed.element_kmol)
            || phase.id != SMOKE_PHASE
            || phase.species_amounts.len() != SPECIES.len()
        {
            return Err(Error::new(
                ErrorKind::DataMismatch,
                "seed differs from prepared inventory",
            ));
        }
        let mut amounts = [0.0; 4];
        for (i, name) in SPECIES.iter().enumerate() {
            amounts[i] = phase
                .species_amounts
                .get(*name)
                .ok_or_else(|| Error::new(ErrorKind::DataMismatch, "seed species missing"))?
                .si();
        }
        validate_amounts(&amounts)?;
        let (pair, value, pressure) = match target {
            Target::Tp(t, p) if (200.0..=6000.0).contains(&t.si()) => (0, t.si(), p.si()),
            Target::Tp(..) => {
                return Err(Error::new(
                    ErrorKind::OutOfRange,
                    "TP temperature outside fixture bounds",
                ));
            }
            Target::Hp(h, p) => (1, h.si(), p.si()),
            _ => {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "only TP and HP are implemented",
                ));
            }
        };
        if pressure <= 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "pressure must be positive",
            ));
        }
        let result = self.native.pin_mut().solve(
            &amounts,
            seed.temperature.si(),
            pressure,
            value,
            pair,
            self.policy.relative_tolerance,
            self.policy.max_steps as i32,
            self.policy.max_iterations as i32,
        );
        self.finish(result)
    }
}

fn native_state(state: ffi::NativeState) -> Result<MixtureState, Error> {
    let valid_fractions = |values: &[f64]| {
        values.len() == SPECIES.len()
            && values.iter().all(|value| (0.0..=1.0).contains(value))
            && (values.iter().sum::<f64>() - 1.0).abs() <= 1e-10
    };
    if !valid_fractions(&state.mole_fractions)
        || !valid_fractions(&state.mass_fractions)
        || state.element_kmol.len() != ELEMENTS.len()
        || state
            .element_kmol
            .iter()
            .any(|value| !value.is_finite() || *value < 0.0)
        || [
            state.temperature,
            state.pressure,
            state.kmol,
            state.volume,
            state.density,
            state.molecular_weight,
        ]
        .iter()
        .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Err(failure(
            "invalid native state dimensions, values or normalization",
        ));
    }
    let mass = state.kmol * state.molecular_weight;
    let phase = PhaseState {
        id: SMOKE_PHASE.into(),
        species_amounts: SPECIES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                Ok((
                    (*name).into(),
                    Amount::new(state.kmol * state.mole_fractions[i])?,
                ))
            })
            .collect::<Result<_, Error>>()?,
        amount: Amount::new(state.kmol)?,
        mass: Mass::new(mass)?,
        volume: Volume::new(state.volume)?,
        mole_fractions: SPECIES
            .iter()
            .enumerate()
            .map(|(i, name)| ((*name).into(), state.mole_fractions[i]))
            .collect(),
        mass_fractions: SPECIES
            .iter()
            .enumerate()
            .map(|(i, name)| ((*name).into(), state.mass_fractions[i]))
            .collect(),
        density: Density::new(state.density)?,
        molecular_weight: MolarMass::new(state.molecular_weight)?,
        enthalpy: SpecificEnergy::new(state.enthalpy)?,
        internal_energy: SpecificEnergy::new(state.internal_energy)?,
        entropy: SpecificEntropy::new(state.entropy)?,
        transport: Value::Unavailable(UnavailableReason::Disabled),
        validity: Validity::Candidate,
    };
    Ok(MixtureState {
        temperature: Temperature::new(state.temperature)?,
        pressure: Pressure::new(state.pressure)?,
        mass: phase.mass,
        amount: phase.amount,
        volume: phase.volume,
        density: phase.density,
        specific_volume: SpecificVolume::new(state.volume / mass)?,
        total_enthalpy: Energy::new(state.enthalpy * mass)?,
        total_internal_energy: Energy::new(state.internal_energy * mass)?,
        total_entropy: Entropy::new(state.entropy * mass)?,
        enthalpy: phase.enthalpy,
        internal_energy: phase.internal_energy,
        entropy: phase.entropy,
        bulk_molecular_weight: phase.molecular_weight,
        element_kmol: ELEMENTS
            .iter()
            .enumerate()
            .map(|(i, element)| Ok((*element, Amount::new(state.element_kmol[i])?)))
            .collect::<Result<_, Error>>()?,
        phases: vec![phase],
        responses: Responses {
            frozen: ResponseSet::unavailable(),
            equilibrium: ResponseSet::unavailable(),
        },
        provenance: CATALOG_HASH.into(),
        validity: Validity::Candidate,
    })
}
