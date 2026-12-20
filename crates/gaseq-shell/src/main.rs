use gaseq_app::{open_smoke_session, solve_smoke_point};
use gaseq_backend_cantera::{CanteraFactory, SMOKE_PHASE, smoke_catalog};
use gaseq_domain::{
    Amount, BackendFactory, Catalog, Element, Eos, ErrorKind, FeedPhase, FeedState, MixtureState,
    Pressure, ProductSet, Selection, Target, Temperature, TransportPolicy,
};
use serde_json::{Value, json};
use std::io::{self, Write};

fn require(condition: bool, message: &str) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(message))
    }
}

fn max_inventory_residual(before: &MixtureState, after: &MixtureState, catalog: &Catalog) -> f64 {
    [Element::H, Element::O, Element::Ar]
        .into_iter()
        .map(|element| {
            let recompute = |state: &MixtureState| -> f64 {
                catalog
                    .species
                    .iter()
                    .map(|species| {
                        state.phases[0].species_amounts[&species.id].si()
                            * f64::from(species.atoms.get(&element).copied().unwrap_or(0))
                    })
                    .sum()
            };
            let reference = recompute(before);
            let computed = recompute(after);
            let reported = after.element_kmol[&element].si();
            (reference - computed)
                .abs()
                .max((reported - computed).abs())
        })
        .fold(0.0, f64::max)
}

fn state_json(initial: &MixtureState, result: &MixtureState, residual: f64) -> Value {
    json!({
        "temperature_k": result.temperature.si(),
        "initial_temperature_k": initial.temperature.si(),
        "pressure_pa": result.pressure.si(),
        "mass_kg": result.mass.si(),
        "enthalpy_j_per_kg": result.enthalpy.si(),
        "initial_enthalpy_j_per_kg": initial.enthalpy.si(),
        "mole_fractions": result.phases[0].mole_fractions,
        "max_element_residual_kmol": residual,
    })
}

fn run() -> Result<Value, Box<dyn std::error::Error>> {
    let factory = CanteraFactory;
    let identity = factory.identity()?;
    let catalog = smoke_catalog();
    let pressure = Pressure::new(101325.0)?;
    let tp_temperature = Temperature::new(1800.0)?;
    let amounts = [("H2", 2.0), ("O2", 1.0), ("AR", 7.0)]
        .into_iter()
        .map(|(species, amount)| Ok((species.into(), Amount::new(amount)?)))
        .collect::<Result<_, gaseq_domain::Error>>()?;
    let feed = FeedState {
        temperature: Temperature::new(1200.0)?,
        pressure,
        phases: vec![FeedPhase {
            phase_id: SMOKE_PHASE.into(),
            amounts,
        }],
        streams: vec![],
        initial_velocity: None,
    };
    let products = ProductSet {
        gas_phase: SMOKE_PHASE.into(),
        selection: Selection::All,
        condensed_candidates: vec![],
        eos: Eos::IdealGas,
        transport_policy: TransportPolicy::Disabled,
    };
    let mut backend = open_smoke_session(&factory, &catalog)?;
    let (tp_initial, tp) = solve_smoke_point(backend.as_mut(), &feed, &products, |_| {
        Target::Tp(tp_temperature, pressure)
    })?;
    let (hp_initial, hp) = solve_smoke_point(backend.as_mut(), &feed, &products, |initial| {
        Target::Hp(initial.enthalpy, pressure)
    })?;
    let tp_inventory = max_inventory_residual(&tp_initial, &tp, &catalog);
    let hp_inventory = max_inventory_residual(&hp_initial, &hp, &catalog);
    let hp_enthalpy = (hp.enthalpy.si() - hp_initial.enthalpy.si()).abs();
    require(
        tp_inventory <= 1e-8 && hp_inventory <= 1e-8,
        "element inventory residual exceeded 1e-8 kmol",
    )?;
    require(
        (tp.temperature.si() - tp_temperature.si()).abs() <= 1e-7,
        "TP temperature drift",
    )?;
    require(
        (tp.pressure.si() - pressure.si()).abs() <= 1e-6
            && (hp.pressure.si() - pressure.si()).abs() <= 1e-6,
        "equilibrium pressure drift",
    )?;
    require(
        hp_enthalpy <= 1e-3 && hp.temperature.si() > hp_initial.temperature.si(),
        "HP enthalpy or temperature check failed",
    )?;
    require(
        tp.phases[0].mole_fractions["H2O"] > 0.1 && hp.phases[0].mole_fractions["H2O"] > 0.1,
        "fixture must produce H2O in TP and HP",
    )?;

    factory.validate_smoke_phase(SMOKE_PHASE)?;
    let invalid = factory
        .validate_smoke_phase("no-such-phase")
        .err()
        .ok_or_else(|| io::Error::other("invalid phase succeeded"))?;
    require(
        invalid.kind == ErrorKind::InvalidInput,
        "wrong invalid-phase error kind",
    )?;
    let mut invalid_feed = feed.clone();
    invalid_feed.temperature = Temperature::new(-1.0)?;
    let invalid_input = backend
        .evaluate(&invalid_feed)
        .err()
        .ok_or_else(|| io::Error::other("invalid feed succeeded"))?;
    require(
        invalid_input.kind == ErrorKind::InvalidInput,
        "wrong invalid-input error kind",
    )?;
    let invalid_bridge_input = factory
        .validate_smoke_bridge_input(&[1.0])
        .err()
        .ok_or_else(|| io::Error::other("invalid bridge slice succeeded"))?;
    require(
        invalid_bridge_input.kind == ErrorKind::InvalidInput,
        "wrong invalid bridge input error kind",
    )?;
    drop(backend);
    for _ in 0..100 {
        drop(open_smoke_session(&factory, &catalog)?);
    }
    let display = gaseq_view_model::state_display(&tp);
    Ok(json!({
        "status": "pass", "cantera": { "version": identity.version, "git_commit": identity.git_commit },
        "fixture_sha256": catalog.hash,
        "tp": state_json(&tp_initial, &tp, tp_inventory),
        "hp": state_json(&hp_initial, &hp, hp_inventory),
        "hp_enthalpy_residual_j_per_kg": hp_enthalpy,
        "tp_display": { "temperature": display.temperature, "pressure": display.pressure },
        "invalid_phase": { "kind": "InvalidInput", "message": invalid.message },
        "invalid_feed": { "kind": "InvalidInput", "message": invalid_input.message },
        "invalid_bridge_input": { "kind": "InvalidInput", "message": invalid_bridge_input.message },
        "create_destroy_cycles": 100
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let await_audit = match args.next().as_deref() {
        None => false,
        Some("--await-module-audit") if args.next().is_none() => true,
        _ => return Err(io::Error::other("usage: gaseq-smoke [--await-module-audit]").into()),
    };
    let result = run()?;
    println!("{result}");
    if await_audit {
        io::stdout().flush()?;
        let mut line = String::new();
        require(
            io::stdin().read_line(&mut line)? > 0 && line.trim() == "continue",
            "module snapshot acknowledgement missing",
        )?;
    }
    Ok(())
}
