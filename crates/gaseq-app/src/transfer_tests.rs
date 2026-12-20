use super::*;
use gaseq_domain::*;
use std::collections::BTreeMap;

#[test]
fn transfer_round_trip_preserves_trace_and_rejects_invalid_snapshots() {
    let t = Temperature::new(500.0).unwrap();
    let p = Pressure::new(1e5).unwrap();
    let amounts = BTreeMap::from([
        ("N2".into(), Amount::new(1.0).unwrap()),
        ("Ar".into(), Amount::new(1e-200).unwrap()),
    ]);
    let catalog = Catalog {
        id: "fixture".into(),
        hash: "locked".into(),
        dependencies: vec![],
        species: vec![],
        eos: Eos::IdealGas,
        bounds: (t, t),
    };
    let mut spec = ProblemSpec {
        schema_version: "1.0".into(),
        id: "case".into(),
        page: "equilibrium".into(),
        revision: "42".into(),
        catalog_hash: catalog.hash.clone(),
        feed: FeedState {
            temperature: Temperature::new(300.0).unwrap(),
            pressure: p,
            phases: vec![FeedPhase {
                phase_id: "gas".into(),
                amounts: amounts.clone(),
            }],
            streams: vec![FeedStream {
                stream_id: "feed".into(),
                role: StreamRole::Diluent,
                amounts: amounts.clone(),
                source: "unit test".into(),
                confirmed: true,
            }],
            initial_velocity: None,
        },
        products: ProductSet {
            gas_phase: "gas".into(),
            selection: Selection::All,
            condensed_candidates: vec![],
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        },
        chemistry: Chemistry::Equilibrium,
        target: Target::Tp(t, p),
        origin_of_targets: TargetOrigin::Explicit,
        solver_policy: SolverPolicy {
            relative_tolerance: 1e-9,
            max_steps: 100,
            max_iterations: 100,
        },
        tolerances: Tolerances {
            inventory: 1e-8,
            targets: 1e-7,
        },
        budget: Budget {
            max_evaluations: 100,
            max_milliseconds: 1000,
        },
    };
    let n = Amount::new(1.0).unwrap();
    let m = Mass::new(28.0).unwrap();
    let v = Volume::new(41.0).unwrap();
    let rho = Density::new(m.si() / v.si()).unwrap();
    let mw = MolarMass::new(28.0).unwrap();
    let h = SpecificEnergy::new(100.0).unwrap();
    let u = SpecificEnergy::new(50.0).unwrap();
    let s = SpecificEntropy::new(10.0).unwrap();
    let phase = PhaseState {
        id: "gas".into(),
        species_amounts: amounts,
        amount: n,
        mass: m,
        volume: v,
        density: rho,
        molecular_weight: mw,
        enthalpy: h,
        internal_energy: u,
        entropy: s,
        mole_fractions: BTreeMap::new(),
        mass_fractions: BTreeMap::new(),
        transport: Value::Unavailable(UnavailableReason::Disabled),
        validity: Validity::Checked,
    };
    let state = MixtureState {
        temperature: t,
        pressure: p,
        mass: m,
        amount: n,
        volume: v,
        density: rho,
        specific_volume: SpecificVolume::new(v.si() / m.si()).unwrap(),
        total_enthalpy: Energy::new(h.si() * m.si()).unwrap(),
        total_internal_energy: Energy::new(u.si() * m.si()).unwrap(),
        total_entropy: Entropy::new(s.si() * m.si()).unwrap(),
        enthalpy: h,
        internal_energy: u,
        entropy: s,
        bulk_molecular_weight: mw,
        element_kmol: Inventory::new(),
        phases: vec![phase],
        responses: Responses {
            frozen: ResponseSet::unavailable(),
            equilibrium: ResponseSet::unavailable(),
        },
        provenance: "unit test".into(),
        validity: Validity::Checked,
    };
    let mut outcome = Outcome {
        run_id: spec.id.clone(),
        page: spec.page.clone(),
        revision: spec.revision.clone(),
        input_hash: input_hash(&spec),
        point_index: 0,
        initial: None,
        final_or_stations: vec![CheckedState {
            state,
            inventory_residuals: BTreeMap::new(),
            target_residuals: BTreeMap::new(),
            stability: Stability::Stable,
            checks: vec![],
            attempts: vec![],
        }],
        status: Ok(()),
        diagnostics: vec![],
        elapsed: std::time::Duration::ZERO,
        backend_build: BackendIdentity {
            version: "fixture".into(),
            git_commit: "fixture".into(),
        },
    };
    let snapshot = ProductSnapshot::capture(&spec, outcome.clone()).unwrap();
    outcome.status = Err(Error::new(ErrorKind::NonConverged, "unit test"));
    assert_eq!(
        ProductSnapshot::capture(&spec, outcome).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let mut mismatched = spec.clone();
    mismatched.catalog_hash = "foreign".into();
    assert_eq!(
        products_to_reactants(&mut mismatched, &snapshot)
            .unwrap_err()
            .kind,
        ErrorKind::DataMismatch
    );
    let mut edited = spec.clone();
    reactants_to_products(&mut edited, &catalog, Selection::All).unwrap();
    assert_eq!(
        products_to_reactants(&mut edited, &snapshot)
            .unwrap_err()
            .kind,
        ErrorKind::Stale
    );
    assert!(edited.feed.streams[0].confirmed);
    products_to_reactants(&mut spec, &snapshot).unwrap();
    assert_eq!(
        spec.feed.phases[0].amounts["Ar"].si().to_bits(),
        1e-200_f64.to_bits()
    );
    assert_eq!((spec.feed.temperature, spec.feed.pressure), (t, p));
    assert!(spec.feed.streams.is_empty());
    assert_eq!(spec.revision, "43");
}
