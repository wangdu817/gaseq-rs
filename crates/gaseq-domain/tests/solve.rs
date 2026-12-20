use gaseq_domain::{
    audit::{AuditContext, PhaseDensities, audit_state},
    catalog::ThermoCatalog,
    feasibility::inventory_vector,
    solver::{RootOptions, bounded_brent, solve_problem},
    thermo::evaluate_nasa7,
    *,
};
use std::collections::BTreeMap;

#[derive(Clone)]
struct IdealGas {
    catalog: Catalog,
    native: bool,
    bad_native: bool,
    bad_tv: bool,
}

impl IdealGas {
    fn state(
        &self,
        t: Temperature,
        p: Pressure,
        amounts: &SpeciesAmounts,
    ) -> Result<MixtureState, Error> {
        let mut mass = 0.0;
        let mut n = 0.0;
        let mut h = 0.0;
        let mut s = 0.0;
        let mut cp = 0.0;
        let mut stock = BTreeMap::<Element, f64>::new();
        let mut masses = BTreeMap::new();
        let mut cache = Vec::new();
        for (id, amount) in amounts {
            let amount = amount.si();
            let species = self
                .catalog
                .species
                .iter()
                .find(|species| species.id == *id)
                .unwrap();
            let m = amount * species.molecular_weight.si();
            masses.insert(id.clone(), m);
            if amount == 0.0 {
                continue;
            }
            let thermo = evaluate_nasa7(species, t.si(), None)?;
            cache.push((species, amount, thermo));
            mass += m;
            n += amount;
            h += amount * thermo.h_molar;
            cp += amount * thermo.cp_molar;
            for (&element, &count) in &species.atoms {
                *stock.entry(element).or_default() += amount * f64::from(count);
            }
        }
        for (species, amount, thermo) in cache {
            s += amount
                * (thermo.s_molar_std
                    - GAS_CONSTANT_SI
                        * (p.si() * amount / n / species.reference_pressure.si()).ln());
        }
        let v = n * GAS_CONSTANT_SI * t.si() / p.si();
        let u = h - p.si() * v;
        let x = amounts
            .iter()
            .map(|(id, amount)| (id.clone(), amount.si() / n))
            .collect();
        let y = masses.into_iter().map(|(id, m)| (id, m / mass)).collect();
        let mut responses = ResponseSet::unavailable();
        let value = |number| Value::Available {
            number,
            unit: "J/(kg K)".into(),
            method: "analytic".into(),
            error_estimate: None,
        };
        responses.cp = value(cp / mass);
        responses.cv = value((cp - n * GAS_CONSTANT_SI) / mass);
        let phase = PhaseState {
            id: "gas".into(),
            species_amounts: amounts.clone(),
            amount: Amount::new(n)?,
            mass: Mass::new(mass)?,
            volume: Volume::new(v)?,
            mole_fractions: x,
            mass_fractions: y,
            density: Density::new(mass / v)?,
            molecular_weight: MolarMass::new(mass / n)?,
            enthalpy: SpecificEnergy::new(h / mass)?,
            internal_energy: SpecificEnergy::new(u / mass)?,
            entropy: SpecificEntropy::new(s / mass)?,
            transport: Value::Unavailable(UnavailableReason::Disabled),
            validity: Validity::Candidate,
        };
        Ok(MixtureState {
            temperature: t,
            pressure: p,
            mass: phase.mass,
            amount: phase.amount,
            volume: phase.volume,
            density: phase.density,
            specific_volume: SpecificVolume::new(v / mass)?,
            total_enthalpy: Energy::new(h)?,
            total_internal_energy: Energy::new(u)?,
            total_entropy: Entropy::new(s)?,
            enthalpy: phase.enthalpy,
            internal_energy: phase.internal_energy,
            entropy: phase.entropy,
            bulk_molecular_weight: phase.molecular_weight,
            element_kmol: stock
                .into_iter()
                .map(|(element, n)| Ok((element, Amount::new(n)?)))
                .collect::<Result<_, Error>>()?,
            phases: vec![phase],
            responses: Responses {
                frozen: responses.clone(),
                equilibrium: responses,
            },
            provenance: "analytic test backend".into(),
            validity: Validity::Candidate,
        })
    }
}

impl ThermoBackend for IdealGas {
    fn evaluate(&mut self, feed: &FeedState) -> Result<MixtureState, Error> {
        self.state(feed.temperature, feed.pressure, &feed.phases[0].amounts)
    }
    fn prepare(&mut self, _: &ProductSet, _: &Inventory) -> Result<(), Error> {
        Ok(())
    }
    fn verified_native_pair(&self, _: &Target) -> bool {
        self.native
    }
    fn solve_pair(
        &mut self,
        target: &Target,
        seed: &MixtureState,
        chemistry: &Chemistry,
        _: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        let Target::Tp(t, p) = *target else {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "fixture only evaluates TP/TV",
            ));
        };
        let mut state = self.state(t, p, &seed.phases[0].species_amounts)?;
        if self.bad_native && matches!(chemistry, Chemistry::Equilibrium) {
            self.bad_native = false;
            state.total_internal_energy = Energy::new(0.0)?;
        }
        Ok(state)
    }
    fn at_tv(
        &mut self,
        t: Temperature,
        v: SpecificVolume,
        seed: &MixtureState,
        _: &Chemistry,
        _: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        let p = seed.amount.si() * GAS_CONSTANT_SI * t.si() / (v.si() * seed.mass.si());
        self.state(
            t,
            Pressure::new(if self.bad_tv { p * 2.0 } else { p })?,
            &seed.phases[0].species_amounts,
        )
    }
}

fn fixture_catalog(name: &str) -> Catalog {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/catalogs")
        .join(name);
    ThermoCatalog::load(path).unwrap().catalog
}
fn spec(
    catalog: &Catalog,
    components: &[(&str, f64)],
    t: f64,
    pressure: f64,
    selection: Selection,
    frozen: bool,
) -> ProblemSpec {
    let p = Pressure::new(pressure).unwrap();
    let t = Temperature::new(t).unwrap();
    ProblemSpec {
        schema_version: "1.0".into(),
        id: "fixture".into(),
        page: "test".into(),
        revision: "1".into(),
        catalog_hash: catalog.hash.clone(),
        feed: FeedState {
            temperature: t,
            pressure: p,
            phases: vec![FeedPhase {
                phase_id: "gas".into(),
                amounts: components
                    .iter()
                    .map(|&(name, n)| (name.into(), Amount::new(n).unwrap()))
                    .collect(),
            }],
            streams: Vec::new(),
            initial_velocity: None,
        },
        products: ProductSet {
            gas_phase: "gas".into(),
            selection,
            condensed_candidates: vec![],
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        },
        chemistry: if frozen {
            Chemistry::Frozen("fixture".into())
        } else {
            Chemistry::Equilibrium
        },
        target: Target::Tp(t, p),
        origin_of_targets: TargetOrigin::Feed,
        solver_policy: SolverPolicy {
            relative_tolerance: 1e-9,
            max_steps: 50000,
            max_iterations: 100,
        },
        tolerances: Tolerances {
            inventory: 1e-8,
            targets: 1e-7,
        },
        budget: Budget {
            max_evaluations: 3000,
            max_milliseconds: 0,
        },
    }
}
fn backend(catalog: &Catalog) -> IdealGas {
    IdealGas {
        catalog: catalog.clone(),
        native: false,
        bad_native: false,
        bad_tv: false,
    }
}
fn control() -> SolveControl<'static> {
    SolveControl {
        budget: Budget {
            max_evaluations: 3000,
            max_milliseconds: 0,
        },
        cancelled: &|| false,
    }
}

#[test]
fn nasa21_fixed_product_hp_matches_c_card() {
    let catalog = fixture_catalog("nasa21_gas.yaml");
    let mut spec = spec(
        &catalog,
        &[("CH4", 1.0), ("O2", 2.0)],
        298.15,
        101325.0,
        Selection::Only(vec!["CO2".into(), "H2O".into()]),
        false,
    );
    spec.target = Target::Hp(SpecificEnergy::new(0.0).unwrap(), spec.feed.pressure);
    let solved = solve_problem(&catalog, &spec, &mut backend(&catalog), &control()).unwrap();
    let actual = solved.final_state.state.temperature.si();
    let card = include_str!("../../../evidence/w1/ref_cards/C_subset_counterexamples.json");
    let expected: f64 = card
        .split_once("\"T_root_K\": ")
        .unwrap()
        .1
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    println!(
        "C-nasa21: actual={actual:.10} K reference={expected:.10} K delta={:.3e} K",
        actual - expected
    );
    assert!((actual - expected).abs() <= 0.01);
    assert!(matches!(solved.final_state.stability, Stability::Stable));
}

#[test]
fn gri_limit_and_oxygen_deficit_report_expected_errors() {
    let catalog = fixture_catalog("gri30_ch4_o2_co2_h2o.yaml");
    let select = || Selection::Only(vec!["CO2".into(), "H2O".into()]);
    for (o2, expected) in [(2.0, ErrorKind::OutOfRange), (1.0, ErrorKind::Infeasible)] {
        let mut spec = spec(
            &catalog,
            &[("CH4", 1.0), ("O2", o2)],
            298.15,
            101325.0,
            select(),
            false,
        );
        spec.target = Target::Hp(SpecificEnergy::new(0.0).unwrap(), spec.feed.pressure);
        let error = solve_problem(&catalog, &spec, &mut backend(&catalog), &control()).unwrap_err();
        println!("C-gri CH4/O2=1/{o2}: {error}");
        assert_eq!(error.kind, expected);
        assert!(
            error
                .message
                .contains(if o2 == 2.0 { "3500" } else { "b^T y=-" })
        );
    }
}

fn calorically_perfect() -> Catalog {
    let mut catalog = fixture_catalog("nasa21_gas.yaml");
    catalog.species.retain(|species| species.id == "Ar");
    let species = &mut catalog.species[0];
    species.molecular_weight = MolarMass::new(GAS_CONSTANT_SI / 287.0).unwrap();
    species.coefficients = [3.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0].repeat(2);
    species.ranges = [100.0, 1000.0, 6000.0]
        .into_iter()
        .map(|x| Temperature::new(x).unwrap())
        .collect();
    catalog
}

#[test]
fn a_core_sp_and_sv_and_tv_fallback() {
    let catalog = calorically_perfect();
    let mut spec = spec(
        &catalog,
        &[("Ar", 1.0)],
        300.0,
        101325.0,
        Selection::All,
        true,
    );
    let mut ideal = backend(&catalog);
    let v1 = 287.0 * 300.0 / 101325.0;
    let entropy = SpecificEntropy::new(0.0).unwrap();
    for (target, expected, label) in [
        (
            Target::Sp(entropy, Pressure::new(101325.0 * 0.2).unwrap()),
            189.415511,
            "SP",
        ),
        (
            Target::Sv(entropy, SpecificVolume::new(2.0 * v1).unwrap()),
            227.357485,
            "SV",
        ),
    ] {
        spec.target = target;
        let solved = solve_problem(&catalog, &spec, &mut ideal, &control()).unwrap();
        let actual = solved.final_state.state.temperature.si();
        println!(
            "A-core {label}: actual={actual:.10} K reference={expected:.6} K relative={:.3e}",
            (actual - expected).abs() / expected
        );
        assert!((actual - expected).abs() / expected <= 1e-6);
    }
    ideal.bad_tv = true;
    let recovered = solve_problem(&catalog, &spec, &mut ideal, &control()).unwrap();
    assert!((recovered.final_state.state.temperature.si() / 227.357485 - 1.0).abs() < 1e-6);
}

#[test]
fn cancellation_budget_invalid_products_and_audited_native_fallback() {
    let catalog = calorically_perfect();
    let mut spec = spec(
        &catalog,
        &[("Ar", 1.0)],
        300.0,
        101325.0,
        Selection::All,
        false,
    );
    let mut backend = backend(&catalog);
    assert_eq!(
        solve_problem(
            &catalog,
            &spec,
            &mut backend,
            &SolveControl {
                cancelled: &|| true,
                ..control()
            }
        )
        .unwrap_err()
        .kind,
        ErrorKind::Cancelled
    );
    let limited = SolveControl {
        budget: Budget {
            max_evaluations: 1,
            max_milliseconds: 0,
        },
        ..control()
    };
    assert_eq!(
        solve_problem(&catalog, &spec, &mut backend, &limited)
            .unwrap_err()
            .kind,
        ErrorKind::ResourceLimit
    );
    backend.native = true;
    let good = solve_problem(&catalog, &spec, &mut backend, &control()).unwrap();
    assert!(
        good.final_state
            .attempts
            .iter()
            .any(|line| line.contains("native pair independently audited"))
    );
    backend.bad_native = true;
    let fallback = solve_problem(&catalog, &spec, &mut backend, &control()).unwrap();
    assert!(
        fallback
            .final_state
            .attempts
            .iter()
            .any(|line| line.contains("native pair discarded"))
    );
    spec.products.selection = Selection::Only(vec![]);
    assert_eq!(
        solve_problem(&catalog, &spec, &mut backend, &control())
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn bounded_brent_distinguishes_range_multiple_branches_and_failed_inner_state() {
    let options = RootOptions {
        x_relative: 1e-13,
        residual: 1e-10,
    };
    let solve = |interval: &[(f64, f64)], fun: fn(f64) -> Result<f64, Error>| {
        bounded_brent(interval, options, fun)
    };
    let root = solve(&[(0.0, 3.0)], |x| Ok(x * x - 2.0)).unwrap();
    assert!((root - 2.0_f64.sqrt()).abs() < 1e-9);
    assert_eq!(
        solve(&[(0.0, 1.0)], |x| Ok(x + 1.0)).unwrap_err().kind,
        ErrorKind::OutOfRange
    );
    assert_eq!(
        solve(&[(0.0, 3.0)], |x| Ok((x - 0.7) * (x - 1.4)))
            .unwrap_err()
            .kind,
        ErrorKind::NonUnique
    );
    assert_eq!(
        solve(&[(0.0, 1.0), (1.00001, 2.0)], |x| Ok(if x <= 1.0 {
            -1.0
        } else {
            1.0
        }))
        .unwrap_err()
        .kind,
        ErrorKind::NonConverged
    );
    assert_eq!(
        solve(&[(0.0, 1.0)], |x| if x > 0.2 && x < 0.8 {
            Err(Error::new(ErrorKind::NonConverged, "inner"))
        } else {
            Ok(x - 0.5)
        })
        .unwrap_err()
        .kind,
        ErrorKind::NonConverged
    );
}

#[test]
fn audit_rejects_independent_inventory_mass_fractions_energy_target_and_domain() {
    let catalog = calorically_perfect();
    let spec = spec(
        &catalog,
        &[("Ar", 1.0)],
        300.0,
        101325.0,
        Selection::All,
        true,
    );
    let state = backend(&catalog).evaluate(&spec.feed).unwrap();
    let allowed = catalog.species.iter().collect::<Vec<_>>();
    let densities = PhaseDensities::new();
    let context = AuditContext {
        expected_inventory: inventory_vector(&state.element_kmol),
        expected_mass_kg: state.mass.si(),
        allowed: &allowed,
        gas_phase: "gas",
        condensed_densities: &densities,
        target: &spec.target,
        frozen: Some(&state),
        equilibrium: false,
    };
    assert!(audit_state(state.clone(), &context).is_ok());
    let mut bad = state.clone();
    bad.element_kmol
        .insert(Element::Ar, Amount::new(0.99).unwrap());
    assert!(audit_state(bad, &context).is_err());
    let mut bad = state.clone();
    bad.mass = Mass::new(state.mass.si() * 1.000001).unwrap();
    assert!(audit_state(bad, &context).is_err());
    let mut bad = state.clone();
    bad.phases[0]
        .mass_fractions
        .insert("Ar".into(), 1.0 - 2e-10);
    assert!(audit_state(bad, &context).is_err());
    let mut bad = state.clone();
    bad.phases[0]
        .species_amounts
        .insert("negative".into(), Amount::new(-1e-10).unwrap());
    assert!(audit_state(bad, &context).is_err());
    let mut bad = state.clone();
    bad.total_enthalpy = Energy::new(state.total_enthalpy.si() + 1e4).unwrap();
    assert!(audit_state(bad, &context).is_err());
    let mut bad = state.clone();
    bad.temperature = Temperature::new(6001.0).unwrap();
    assert_eq!(
        audit_state(bad, &context).unwrap_err().kind,
        ErrorKind::OutOfRange
    );
    let target = Target::Tp(
        state.temperature,
        Pressure::new(state.pressure.si() * 1.000001).unwrap(),
    );
    assert!(
        audit_state(
            state.clone(),
            &AuditContext {
                target: &target,
                ..context
            }
        )
        .is_err()
    );
    let mut bad = state.clone();
    bad.bulk_molecular_weight = MolarMass::new(0.0).unwrap();
    assert!(audit_state(bad, &context).is_err());
}

#[test]
fn audit_rejects_nonstationary_gas_and_missing_reachable_species() {
    let catalog = fixture_catalog("nasa21_gas.yaml");
    let record = |id: &str| {
        catalog
            .species
            .iter()
            .find(|species| species.id == id)
            .unwrap()
    };
    let allowed = [record("H"), record("H2")];
    let densities = PhaseDensities::new();
    for parts in [&[("H2", 1.0), ("H", 1.0)][..], &[("H2", 1.0)]] {
        let spec = spec(&catalog, parts, 5000.0, 101325.0, Selection::All, false);
        let state = backend(&catalog).evaluate(&spec.feed).unwrap();
        let context = AuditContext {
            expected_inventory: inventory_vector(&state.element_kmol),
            expected_mass_kg: state.mass.si(),
            allowed: &allowed,
            gas_phase: "gas",
            condensed_densities: &densities,
            target: &spec.target,
            frozen: None,
            equilibrium: true,
        };
        assert_eq!(
            audit_state(state, &context).unwrap_err().kind,
            ErrorKind::UnstablePhase
        );
    }
}
