mod def;
mod defects;
mod w4;
use gaseq_backend_cantera::{CanteraFactory, enable_qualification_warnings};
use gaseq_domain::{
    catalog::ThermoCatalog,
    feasibility::{Feasibility, atom_column, exact_inventory, phase_one_exact},
    *,
};
use serde_json::{Value as J, json};
use std::{collections::BTreeMap, fs, io, path::Path};

const POLICY: SolverPolicy = SolverPolicy {
    relative_tolerance: 1e-9,
    max_steps: 50_000,
    max_iterations: 100,
};
const BUDGET: Budget = Budget {
    max_evaluations: 100_000,
    max_milliseconds: 120_000,
};
const CONTROL: SolveControl<'static> = SolveControl {
    budget: BUDGET,
    cancelled: &|| false,
};
type Failed = Box<dyn std::error::Error>;
type Card = Result<J, Failed>;

fn ensure(ok: bool, message: impl Into<String>) -> Result<(), Failed> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(message.into()).into())
    }
}

fn feed(
    catalog: &ThermoCatalog,
    t: f64,
    p: f64,
    composition: &[(&str, f64)],
) -> Result<FeedState, Error> {
    Ok(FeedState {
        temperature: Temperature::new(t)?,
        pressure: Pressure::new(p)?,
        phases: vec![FeedPhase {
            phase_id: catalog.phase_id.clone(),
            amounts: composition
                .iter()
                .map(|&(id, n)| Ok((id.into(), Amount::new(n)?)))
                .collect::<Result<_, Error>>()?,
        }],
        streams: Vec::new(),
        initial_velocity: None,
    })
}

fn from_state(state: &MixtureState) -> FeedState {
    FeedState {
        temperature: state.temperature,
        pressure: state.pressure,
        phases: state
            .phases
            .iter()
            .map(|phase| FeedPhase {
                phase_id: phase.id.clone(),
                amounts: phase.species_amounts.clone(),
            })
            .collect(),
        streams: Vec::new(),
        initial_velocity: None,
    }
}

fn initial(catalog: &ThermoCatalog, feed: &FeedState) -> Result<MixtureState, Error> {
    CanteraFactory
        .open(&catalog.catalog, POLICY)?
        .evaluate(feed)
}

fn problem(
    catalog: &ThermoCatalog,
    id: &str,
    feed: FeedState,
    target: Target,
    chemistry: Chemistry,
) -> ProblemSpec {
    ProblemSpec {
        schema_version: "1".into(),
        id: id.into(),
        page: id.into(),
        revision: "W3-T2".into(),
        catalog_hash: catalog.catalog.hash.clone(),
        feed,
        products: ProductSet {
            gas_phase: catalog.phase_id.clone(),
            selection: Selection::All,
            condensed_candidates: vec![],
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        },
        chemistry,
        target,
        origin_of_targets: TargetOrigin::Feed,
        solver_policy: POLICY,
        tolerances: Tolerances {
            inventory: 1e-8,
            targets: 1e-7,
        },
        budget: BUDGET,
    }
}

fn solve(
    catalog: &ThermoCatalog,
    spec: &ProblemSpec,
) -> Result<(CheckedState, CheckedState), Error> {
    let mut outcome = gaseq_app::solve(&CanteraFactory, &catalog.catalog, spec, &CONTROL)?;
    outcome.status?;
    let missing = || Error::new(ErrorKind::BackendFailure, "missing checked state");
    Ok((
        outcome.initial.ok_or_else(missing)?,
        outcome.final_or_stations.pop().ok_or_else(missing)?,
    ))
}

fn state(result: &CheckedState) -> J {
    let s = &result.state;
    json!({
        "T_K": s.temperature.si(), "P_Pa": s.pressure.si(), "rho_kg_m3": s.density.si(),
        "v_m3_kg": s.specific_volume.si(), "h_J_kg": s.enthalpy.si(),
        "u_J_kg": s.internal_energy.si(), "s_J_kgK": s.entropy.si(),
        "mass_kg": s.mass.si(), "MW_kg_kmol": s.bulk_molecular_weight.si(),
        "element_kmol": s.element_kmol.iter().map(|(e,n)| (format!("{e:?}"), n.si())).collect::<BTreeMap<_,_>>(),
        "X": s.phases[0].mole_fractions, "Y": s.phases[0].mass_fractions,
        "phases": s.phases.iter().map(|p| json!({
            "id": p.id, "n_kmol": p.amount.si(), "m_kg": p.mass.si(), "V_m3": p.volume.si(),
            "species_kmol": p.species_amounts.iter().map(|(id,n)| (id,n.si())).collect::<BTreeMap<_,_>>()
        })).collect::<Vec<_>>(),
        "audit": {
            "status": "PASS", "stability": format!("{:?}", result.stability),
            "inventory_residual_kmol_per_kg": result.inventory_residuals.iter().map(|(e,v)| (format!("{e:?}"), *v)).collect::<BTreeMap<_,_>>(),
            "target_residuals": result.target_residuals,
            "checks": result.checks, "attempts": result.attempts
        },
        "provenance": s.provenance
    })
}

fn record(cards: &mut Vec<J>, group: &str, id: &str, result: Card) {
    let mut value = result.unwrap_or_else(|e| json!({"status": "FAIL", "error": e.to_string()}));
    value["id"] = json!(id);
    value["group"] = json!(group);
    if value["status"].is_null() {
        value["status"] = json!("PASS");
    }
    if let Some(path) = std::env::args_os().nth(2) {
        use std::io::Write;
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{value}");
        }
    }
    cards.push(value);
}

fn number(value: &J, key: &str) -> Result<f64, Failed> {
    value[key]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| io::Error::other(format!("missing finite {key}")).into())
}

fn reference_cmp(
    result: &CheckedState,
    reference: &J,
    uv: bool,
    species: &[CatalogSpecies],
) -> Card {
    let s = &result.state;
    let t = number(reference, "T_K")?;
    let p = number(reference, "P_Pa")?;
    let rho = number(reference, "rho_kg_m3")?;
    let delta_t = (s.temperature.si() - t).abs();
    let delta_p = (s.pressure.si() / p - 1.0).abs();
    let delta_rho = (s.density.si() / rho - 1.0).abs();
    let mut fail = delta_t > 2_f64.max(0.001 * t) || (uv && delta_p > 0.002) || delta_rho > 0.002;
    let mut hold = false;
    let mut species_deltas = BTreeMap::new();
    let mut max_main_x: f64 = 0.0;
    let mut max_trace_log: f64 = 0.0;
    let mut max_x: f64 = 0.0;
    for record in species {
        let id = &record.id;
        let x = s.phases[0].mole_fractions.get(id).copied().unwrap_or(0.0);
        let observed = reference["X"][id].as_f64();
        let xr = observed.unwrap_or(0.0);
        let max = x.max(xr);
        let difference = (x - xr).abs();
        max_x = max_x.max(difference);
        let mut log = None;
        let mut status = "REPORT";
        if max >= 1e-8 && observed.is_none() {
            hold = true;
            status = "HOLD";
        } else if max >= 1e-3 {
            max_main_x = max_main_x.max(difference);
            status = if difference <= 5e-4 { "PASS" } else { "FAIL" };
        } else if max >= 1e-8 {
            if x > 0.0 && xr > 0.0 {
                let d = (x.log10() - xr.log10()).abs();
                max_trace_log = max_trace_log.max(d);
                log = Some(d);
                status = if d <= 0.1 { "PASS" } else { "FAIL" };
            } else {
                status = "FAIL";
            }
        }
        fail |= status == "FAIL";
        species_deltas.insert(id, json!({"actual": x, "reference": observed, "abs_delta": difference, "log10_delta": log, "status": status}));
    }
    Ok(json!({
        "status": if fail { "FAIL" } else if hold { "HOLD" } else { "PASS" },
        "state": state(result), "reference": reference,
        "delta_T_K": delta_t, "relative_P": delta_p, "relative_rho": delta_rho,
        "P_gate_applicable": uv, "max_X": max_x, "max_main_X": max_main_x,
        "max_trace_log10_X": max_trace_log, "species": species_deltas
    }))
}

fn b_cards(
    cards: &mut Vec<J>,
    nasa: &ThermoCatalog,
    reference: &J,
) -> Result<Option<MixtureState>, Failed> {
    ensure(
        reference["label"] == "NASA_CEA_FCEA2_SAME_DATA_NASA21",
        "wrong CEA reference label",
    )?;
    let cases = reference["cases"]
        .as_array()
        .ok_or_else(|| io::Error::other("missing CEA cases"))?;
    ensure(cases.len() == 16, "CEA reference must contain 16 cases")?;
    let mut b05 = None;
    for (i, case) in cases.iter().enumerate() {
        let id = case["id"]
            .as_str()
            .ok_or_else(|| io::Error::other("missing B case id"))?;
        let short = format!("B{:02}", i + 1);
        ensure(
            id.starts_with(&short)
                && case["exit_code"] == 0
                && case["cea_result"]["fatal_error"] == false,
            "invalid CEA case",
        )?;
        let result = (|| {
            let (p, feed) = if i == 15 {
                (
                    101325.0,
                    feed(
                        nasa,
                        300.0,
                        101325.0,
                        &[("H2", 2.0), ("O2", 1.0), ("Ar", 7.0)],
                    )?,
                )
            } else {
                let phi = if id.contains("phi0p6") {
                    0.6
                } else if id.contains("phi1p0") {
                    1.0
                } else if id.contains("phi1p4") {
                    1.4
                } else {
                    return Err(io::Error::other("unknown B phi").into());
                };
                let p = if id.contains("_10bar_") { 1e6 } else { 1e5 };
                (
                    p,
                    feed(
                        nasa,
                        298.15,
                        p,
                        &[("CH4", 1.0), ("O2", 2.0 / phi), ("N2", 7.52 / phi)],
                    )?,
                )
            };
            let uv = case["problem"] == "UV";
            let first = initial(nasa, &feed)?;
            let target = if uv {
                Target::Uv(first.internal_energy, first.specific_volume)
            } else if case["problem"] == "TP" {
                Target::Tp(Temperature::new(2000.0)?, Pressure::new(p)?)
            } else {
                Target::Hp(first.enthalpy, Pressure::new(p)?)
            };
            let spec = problem(nasa, id, feed, target, Chemistry::Equilibrium);
            let (initial, result) = solve(nasa, &spec)?;
            if i == 4 {
                b05 = Some(result.state.clone());
            }
            let mut receipt =
                reference_cmp(&result, &case["cea_result"], uv, &nasa.catalog.species)?;
            receipt["initial"] = state(&initial);
            receipt["reference_card"] = json!(id);
            Ok(receipt)
        })();
        record(cards, "B", &short, result);
    }
    Ok(b05)
}

fn certificate(catalog: &ThermoCatalog, spec: &ProblemSpec, expect: ErrorKind) -> Card {
    let error = match solve(catalog, spec) {
        Ok(_) => return Err(io::Error::other("expected a rejected solve").into()),
        Err(error) => error,
    };
    ensure(error.kind == expect, error.to_string())?;
    if expect != ErrorKind::Infeasible {
        return Ok(json!({"error_kind": format!("{expect:?}"), "message": error.message}));
    }
    let mut b = [0.0; 7];
    for (id, n) in &spec.feed.phases[0].amounts {
        let record = catalog
            .catalog
            .species
            .iter()
            .find(|r| r.id == *id)
            .ok_or_else(|| io::Error::other("unknown certificate species"))?;
        for (total, atoms) in b.iter_mut().zip(atom_column(record)) {
            *total += n.si() * f64::from(atoms);
        }
    }
    let Selection::Only(ids) = &spec.products.selection else {
        return Err(io::Error::other("certificate requires Only").into());
    };
    let columns: Vec<_> = catalog
        .catalog
        .species
        .iter()
        .filter(|r| ids.contains(&r.id))
        .map(atom_column)
        .collect();
    let exact = exact_inventory(b)?;
    let Feasibility::Infeasible(proof) = phase_one_exact(&columns, &exact)? else {
        return Err(io::Error::other("exact certificate not established").into());
    };
    ensure(
        proof.verify(&columns, &exact) && error.message.contains("b^T y="),
        "certificate verification failed",
    )?;
    Ok(json!({
        "error_kind": "Infeasible", "message": error.message,
        "certificate": {"verified": true, "elements": ["C","H","O","N","S","Ar","He"], "A_columns": columns,
            "b": exact.map(|q| q.to_string()), "y": proof.y.map(|q| q.to_string()),
            "A_transpose_y": proof.column_residuals.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "b_dot_y": proof.inventory_dot.to_string()}
    }))
}

fn roundtrip(
    catalog: &ThermoCatalog,
    id: &str,
    start_feed: FeedState,
    target: Target,
    chemistry: Chemistry,
) -> Card {
    let start = initial(catalog, &start_feed)?;
    let return_target = match target {
        Target::Sp(..) => Target::Sp(start.entropy, start.pressure),
        Target::Sv(..) => Target::Sv(start.entropy, start.specific_volume),
        _ => return Err(io::Error::other("unsupported roundtrip pair").into()),
    };
    let forward = problem(catalog, id, start_feed.clone(), target, chemistry.clone());
    let (start_checked, forward) = solve(catalog, &forward)?;
    let mut reverse = problem(
        catalog,
        id,
        from_state(&forward.state),
        return_target,
        chemistry.clone(),
    );
    reverse.origin_of_targets = TargetOrigin::Explicit;
    let (_, reverse) = solve(catalog, &reverse)?;
    let dt = (reverse.state.temperature.si() / start.temperature.si() - 1.0).abs();
    let dp = (reverse.state.pressure.si() / start.pressure.si() - 1.0).abs();
    let ds = (forward.state.entropy.si() - start.entropy.si()).abs();
    let entropy_limit = 1e-4 + 1e-7 * start.entropy.si().abs();
    let relaxed_baseline = id == "CR10-Equilibrium";
    let dv = (reverse.state.specific_volume.si() / start.specific_volume.si() - 1.0).abs();
    let return_ds = (reverse.state.entropy.si() - start.entropy.si()).abs();
    let mut baseline = None;
    let return_ok = if relaxed_baseline {
        let independent = problem(
            catalog,
            id,
            start_feed,
            Target::Sv(start.entropy, start.specific_volume),
            Chemistry::Equilibrium,
        );
        let (_, equilibrium_at_v1) = solve(catalog, &independent)?;
        let baseline_dt =
            (reverse.state.temperature.si() / equilibrium_at_v1.state.temperature.si() - 1.0).abs();
        let baseline_dp =
            (reverse.state.pressure.si() / equilibrium_at_v1.state.pressure.si() - 1.0).abs();
        baseline = Some(json!({
            "state": state(&equilibrium_at_v1), "relative_T": baseline_dt, "relative_P": baseline_dp
        }));
        dv <= 1e-9 && return_ds <= entropy_limit && baseline_dt <= 1e-5 && baseline_dp <= 1e-5
    } else {
        dt <= 1e-5 && dp <= 1e-5
    };
    let mut result = json!({
        "status": if return_ok && ds <= entropy_limit { "PASS" } else { "FAIL" },
        "initial": state(&start_checked), "state": state(&forward), "reverse": state(&reverse),
        "roundtrip_relative_T": dt, "roundtrip_relative_P": dp, "roundtrip_relative_v": dv,
        "roundtrip_entropy_abs": return_ds, "forward_entropy_abs": ds, "entropy_limit": entropy_limit,
        "equilibrium_return_from_reactive_feed": relaxed_baseline, "equilibrium_at_v1": baseline
    });
    if id.starts_with("CR10") {
        let cr = start.specific_volume.si() / forward.state.specific_volume.si();
        result["compression_ratio"] = json!(cr);
        if (cr / 10.0 - 1.0).abs() > 1e-7 {
            result["status"] = json!("FAIL");
        }
        if matches!(chemistry, Chemistry::Frozen(_)) {
            let Value::Available { number: gamma, .. } = start.responses.frozen.cp_cv else {
                return Err(io::Error::other("missing initial gamma").into());
            };
            let t_gamma = start.temperature.si() * 10_f64.powf(gamma - 1.0);
            let p_gamma = start.pressure.si() * 10_f64.powf(gamma);
            let difference = forward.state.temperature.si() - t_gamma;
            result["constant_gamma"] = json!({"gamma": gamma, "T_K": t_gamma, "P_Pa": p_gamma,
                "variable_cp_minus_constant_gamma_T_K": difference, "variable_cp_minus_constant_gamma_P_Pa": forward.state.pressure.si()-p_gamma});
            if difference.abs() <= 0.01 {
                result["status"] = json!("FAIL");
            }
        }
    }
    Ok(result)
}

fn c_cards(
    cards: &mut Vec<J>,
    nasa: &ThermoCatalog,
    gri_subset: &ThermoCatalog,
    b05: Option<&MixtureState>,
    reference: &J,
) -> Result<(), Failed> {
    for (id, catalog, oxygen, expected) in [
        ("C-positive", nasa, 2.0, None),
        (
            "C-GRI-out-of-range",
            gri_subset,
            2.0,
            Some(ErrorKind::OutOfRange),
        ),
        ("C-infeasible", nasa, 1.0, Some(ErrorKind::Infeasible)),
    ] {
        let result = (|| {
            let first = feed(catalog, 298.15, 101325.0, &[("CH4", 1.0), ("O2", oxygen)])?;
            let mut spec = problem(
                catalog,
                id,
                first,
                Target::Hp(SpecificEnergy::new(0.0)?, Pressure::new(101325.0)?),
                Chemistry::Equilibrium,
            );
            spec.products.selection = Selection::Only(vec!["CO2".into(), "H2O".into()]);
            if let Some(expected) = expected {
                let receipt = certificate(catalog, &spec, expected)?;
                if expected == ErrorKind::OutOfRange {
                    ensure(
                        receipt["message"]
                            .as_str()
                            .is_some_and(|m| m.contains(", 3500]")),
                        "incorrect GRI upper bound",
                    )?;
                }
                return Ok(receipt);
            }
            let (initial, result) = solve(catalog, &spec)?;
            let expected = number(&reference["positive_ch4_2o2_co2_h2o"], "T_root_K")?;
            let d = (result.state.temperature.si() - expected).abs();
            let n = &result.state.phases[0].species_amounts;
            Ok(
                json!({"status": if d <= 0.01 && (n["H2O"].si()/n["CO2"].si()-2.0).abs() <= 1e-10 { "PASS" } else { "FAIL" },
                "initial": state(&initial), "state": state(&result), "reference_T_K": expected, "delta_T_K": d}),
            )
        })();
        record(cards, "C", id, result);
    }
    for (suffix, chemistry) in [
        ("Frozen", Chemistry::Frozen("B05".into())),
        ("Equilibrium", Chemistry::Equilibrium),
    ] {
        for pair in ["SP", "SV"] {
            let id = format!("C-{pair}-{suffix}");
            let result = (|| {
                let start = b05
                    .as_ref()
                    .ok_or_else(|| io::Error::other("B05 initial snapshot unavailable"))?;
                let target = if pair == "SP" {
                    Target::Sp(start.entropy, Pressure::new(start.pressure.si() * 0.5)?)
                } else {
                    Target::Sv(
                        start.entropy,
                        SpecificVolume::new(start.specific_volume.si() * 2.0)?,
                    )
                };
                roundtrip(nasa, &id, from_state(start), target, chemistry.clone())
            })();
            record(cards, "C", &id, result);
        }
    }
    Ok(())
}

fn c_additional(cards: &mut Vec<J>, nasa: &ThermoCatalog, b05: Option<&MixtureState>) {
    for (id, names, expected) in [
        ("C-degenerate", vec!["H2O".into()], None),
        ("C-empty-selection", vec![], Some(ErrorKind::InvalidInput)),
    ] {
        let result = (|| {
            let feed = feed(nasa, 298.15, 101325.0, &[("H2", 2.0), ("O2", 1.0)])?;
            let target = Target::Tp(Temperature::new(1200.0)?, feed.pressure);
            let mut spec = problem(nasa, id, feed, target, Chemistry::Equilibrium);
            spec.products.selection = Selection::Only(names);
            if let Some(expected) = expected {
                return certificate(nasa, &spec, expected);
            }
            let (first, result) = solve(nasa, &spec)?;
            ensure(
                (result.state.phases[0].species_amounts["H2O"].si() - 2.0).abs() <= 1e-12,
                "stoichiometrically dependent inventory did not produce 2 kmol H2O",
            )?;
            Ok(json!({"initial": state(&first), "state": state(&result)}))
        })();
        record(cards, "C", id, result);
    }
    let id = "C-native-vs-bounded-HP";
    let result = (|| {
        use gaseq_domain::{
            audit::{AuditContext, PhaseDensities, audit_state},
            feasibility::inventory_vector,
            solver::{RootOptions, bounded_brent},
        };
        let expected = b05.ok_or_else(|| io::Error::other("B05 native comparison unavailable"))?;
        let feed = feed(
            nasa,
            298.15,
            1e5,
            &[("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)],
        )?;
        let mut backend = CanteraFactory.open(&nasa.catalog, POLICY)?;
        let initial = backend.evaluate(&feed)?;
        let target = Target::Hp(initial.enthalpy, initial.pressure);
        let products = problem(nasa, id, feed, target.clone(), Chemistry::Equilibrium).products;
        let mut evaluate = |t| -> Result<MixtureState, Error> {
            backend.prepare(&products, &initial.element_kmol)?;
            backend.at_tp(
                Temperature::new(t)?,
                initial.pressure,
                &initial,
                &Chemistry::Equilibrium,
                &CONTROL,
            )
        };
        let t = bounded_brent(
            &[(2000.0, 2500.0)],
            RootOptions {
                x_relative: 1e-13,
                residual: 1e-4,
            },
            |t| Ok(evaluate(t)?.enthalpy.si() - initial.enthalpy.si()),
        )?;
        let allowed = nasa
            .catalog
            .species
            .iter()
            .filter(|record| {
                record
                    .atoms
                    .keys()
                    .all(|e| initial.element_kmol.get(e).is_some_and(|n| n.si() > 0.0))
            })
            .collect::<Vec<_>>();
        let result = audit_state(
            evaluate(t)?,
            &AuditContext {
                expected_inventory: inventory_vector(&initial.element_kmol),
                expected_mass_kg: initial.mass.si(),
                allowed: &allowed,
                gas_phase: &nasa.phase_id,
                condensed_densities: &PhaseDensities::new(),
                target: &target,
                frozen: None,
                equilibrium: true,
            },
        )?;
        let relative_t = (result.state.temperature.si() / expected.temperature.si() - 1.0).abs();
        let relative_p = (result.state.pressure.si() / expected.pressure.si() - 1.0).abs();
        let relative_rho = (result.state.density.si() / expected.density.si() - 1.0).abs();
        let dx = result.state.phases[0]
            .mole_fractions
            .iter()
            .filter_map(|(id, x)| {
                let reference = expected.phases[0]
                    .mole_fractions
                    .get(id)
                    .copied()
                    .unwrap_or(0.0);
                (x.max(reference) >= 1e-3).then_some((x - reference).abs())
            })
            .fold(0.0_f64, f64::max);
        let pass = relative_t.max(relative_p).max(relative_rho) <= 1e-6 && dx <= 1e-7;
        Ok(
            json!({"status": if pass {"PASS"} else {"FAIL"}, "state":state(&result), "reference_card":"B05",
            "temperature_bracket_K":[2000.0,2500.0], "relative_T":relative_t,
            "relative_P":relative_p, "relative_rho":relative_rho, "max_main_X":dx}),
        )
    })();
    record(cards, "C", id, result);
}

fn cr_cards(cards: &mut Vec<J>, nasa: &ThermoCatalog) {
    for (id, chemistry) in [
        ("CR10-Frozen", Chemistry::Frozen("unburned".into())),
        ("CR10-Equilibrium", Chemistry::Equilibrium),
    ] {
        let result = (|| {
            let first = feed(
                nasa,
                298.15,
                100000.0,
                &[("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)],
            )?;
            let upstream = initial(nasa, &first)?;
            let target = Target::Sv(
                upstream.entropy,
                SpecificVolume::new(upstream.specific_volume.si() / 10.0)?,
            );
            roundtrip(nasa, id, first, target, chemistry)
        })();
        record(cards, "CR10", id, result);
    }
}

fn he_cards(cards: &mut Vec<J>, extended: &ThermoCatalog, reference: &J) {
    for (fuel, composition) in [
        ("H2", [("H2", 2.0), ("O2", 1.0), ("He", 7.0)]),
        ("CH4", [("CH4", 1.0), ("O2", 2.0), ("He", 7.52)]),
    ] {
        for pair in ["TP", "HP", "UV", "SP", "SV"] {
            let id = format!("He-{fuel}-{pair}");
            let result = (|| {
                let mut first = feed(extended, 300.0, 101325.0, &composition)?;
                first.streams = composition
                    .iter()
                    .enumerate()
                    .map(|(i, &(id, n))| {
                        Ok(FeedStream {
                            stream_id: id.into(),
                            role: [StreamRole::Fuel, StreamRole::Oxidizer, StreamRole::Diluent][i],
                            amounts: BTreeMap::from([(id.into(), Amount::new(n)?)]),
                            source: "locked qualification feed".into(),
                            confirmed: true,
                        })
                    })
                    .collect::<Result<_, Error>>()?;
                let phi = gaseq_domain::phi::assess_phi(&extended.catalog, &first)?.value();
                let start = initial(extended, &first)?;
                let target = match pair {
                    "TP" => Target::Tp(Temperature::new(2000.0)?, start.pressure),
                    "HP" => Target::Hp(start.enthalpy, start.pressure),
                    "UV" => Target::Uv(start.internal_energy, start.specific_volume),
                    "SP" => Target::Sp(start.entropy, Pressure::new(start.pressure.si() * 2.0)?),
                    _ => Target::Sv(
                        start.entropy,
                        SpecificVolume::new(start.specific_volume.si() * 0.5)?,
                    ),
                };
                let spec = problem(extended, &id, first, target, Chemistry::Equilibrium);
                let (first, result) = solve(extended, &spec)?;
                let dy = (result.state.phases[0].mass_fractions["He"]
                    - first.state.phases[0].mass_fractions["He"])
                    .abs();
                let r = &reference[&id];
                let dt = (result.state.temperature.si() / number(r, "T_K")? - 1.0).abs();
                let dp = (result.state.pressure.si() / number(r, "P_Pa")? - 1.0).abs();
                let dr = (result.state.density.si() / number(r, "rho_kg_m3")? - 1.0).abs();
                let dx = r["X"]
                    .as_object()
                    .ok_or_else(|| io::Error::other("missing He reference species"))?
                    .iter()
                    .filter_map(|(k, v)| v.as_f64().map(|x| (k, x)))
                    .filter_map(|(k, xr)| {
                        let x = result.state.phases[0]
                            .mole_fractions
                            .get(k)
                            .copied()
                            .unwrap_or(0.0);
                        (x.max(xr) >= 1e-3).then_some((x - xr).abs())
                    })
                    .fold(0.0_f64, f64::max);
                let pass = dy <= 1e-9
                    && phi.is_some_and(|phi| (phi - 1.0).abs() <= 1e-12)
                    && dt.max(dp).max(dr) <= 1e-6
                    && dx <= 1e-7;
                Ok(
                    json!({"status": if pass {"PASS"} else {"FAIL"}, "phi": phi, "initial": state(&first),
                    "state": state(&result), "delta_Y_He": dy, "reference": r,
                    "relative_T": dt, "relative_P": dp, "relative_rho": dr, "max_main_X": dx}),
                )
            })();
            record(cards, "He", &id, result);
        }
    }
    let exclusion = (|| {
        let first = feed(
            extended,
            300.0,
            101325.0,
            &[("H2", 2.0), ("O2", 1.0), ("He", 7.0)],
        )?;
        let mut spec = problem(
            extended,
            "He-no-carrier",
            first,
            Target::Tp(Temperature::new(2000.0)?, Pressure::new(101325.0)?),
            Chemistry::Equilibrium,
        );
        spec.products.selection = Selection::Only(
            extended
                .catalog
                .species
                .iter()
                .filter(|r| r.id != "He")
                .map(|r| r.id.clone())
                .collect(),
        );
        certificate(extended, &spec, ErrorKind::Infeasible)
    })();
    record(cards, "He", "He-no-carrier", exclusion);
    for id in ["He-Ar-mixed", "He-zero"] {
        let result = (|| {
            let he = if id == "He-zero" { 0.0 } else { 3.0 };
            let first = feed(
                extended,
                300.0,
                101325.0,
                &[("H2", 2.0), ("O2", 1.0), ("Ar", 7.0), ("He", he)],
            )?;
            let spec = problem(
                extended,
                id,
                first,
                Target::Tp(Temperature::new(2000.0)?, Pressure::new(101325.0)?),
                Chemistry::Equilibrium,
            );
            let (first, result) = solve(extended, &spec)?;
            let compare = |id: &str, n: f64| -> bool {
                let before = first.state.phases[0]
                    .mass_fractions
                    .get(id)
                    .copied()
                    .unwrap_or(0.0);
                let after = result.state.phases[0]
                    .mass_fractions
                    .get(id)
                    .copied()
                    .unwrap_or(0.0);
                (before - after).abs() <= 1e-9
                    && (result.state.phases[0]
                        .species_amounts
                        .get(id)
                        .map_or(0.0, |q| q.si())
                        - n)
                        .abs()
                        <= 1e-9
            };
            let pass = compare("Ar", 7.0)
                && compare("He", he)
                && (he != 0.0 || !result.state.phases[0].mole_fractions.contains_key("He"));
            Ok(
                json!({"status": if pass {"PASS"} else {"FAIL"}, "initial": state(&first), "state": state(&result)}),
            )
        })();
        record(cards, "He", id, result);
    }
}

fn read_json(inputs: &Path, file: &str) -> Result<J, Failed> {
    Ok(serde_json::from_slice(&fs::read(inputs.join(file))?)?)
}

fn run(inputs: &Path) -> Card {
    enable_qualification_warnings()?;
    let identity = CanteraFactory.identity()?;
    let nasa = ThermoCatalog::load(inputs.join("nasa21_gas.yaml"))?;
    let gri = ThermoCatalog::load(inputs.join("gri30_ch4_o2_co2_h2o.yaml"))?;
    let he = ThermoCatalog::load(inputs.join("nasa22_gas_he.yaml"))?;
    let locks = [
        (
            "A_core_reference.json",
            "0ae6036700aa80062048789043b9cf68dd7ae29b77043ec484ce9f4177f7f8d2",
        ),
        (
            "nasa21_gas.yaml",
            "38db1502e73452dd74dc0d2d403676623d5c39841113068fb996b0a82fbb98c3",
        ),
        (
            "nasa22_gas_he.yaml",
            "22fc1ce5d86f0563cf14e681fcd96c46da237a1e829909c771d62b1f5d34f214",
        ),
        (
            "graphite_c.yaml",
            "8c094f201b6ca41ce73603492eb79cbc968cc5041756c1a64a6b538cd828b32b",
        ),
        (
            "gri30_ch4_o2_co2_h2o.yaml",
            "5e77c1bd0d986739a884dc94a99fe71c46a9ceabb4f55556f5d8868e3baeb4b2",
        ),
        (
            "B_cea_reference.json",
            "337a6aad5934bc7967965552f200391466ab7876aa9543e9b402c1459cdbfadb",
        ),
        (
            "C_subset_counterexamples.json",
            "3daac1abf9d6e3430477b7d9c339325ff204adc79512c4a286c2bdab10519a70",
        ),
    ];
    let mut input_hashes = BTreeMap::new();
    for (file, expected) in locks {
        let actual = gaseq_domain::sha256::hex_digest(&fs::read(inputs.join(file))?);
        ensure(
            actual == expected,
            format!("locked input hash mismatch: {file}"),
        )?;
        input_hashes.insert(file, actual);
    }
    for file in ["gri30.yaml", "gri30_thermo.yaml", "he_reference.json"] {
        input_hashes.insert(
            file,
            gaseq_domain::sha256::hex_digest(&fs::read(inputs.join(file))?),
        );
    }
    let cea_path = inputs.join("B_cea_reference.json");
    let mut cards = Vec::new();
    w4::cards(&mut cards, inputs, &nasa)?;
    let b05 = b_cards(
        &mut cards,
        &nasa,
        &read_json(inputs, "B_cea_reference.json")?,
    )?;
    c_cards(
        &mut cards,
        &nasa,
        &gri,
        b05.as_ref(),
        &read_json(inputs, "C_subset_counterexamples.json")?,
    )?;
    c_additional(&mut cards, &nasa, b05.as_ref());
    cr_cards(&mut cards, &nasa);
    he_cards(&mut cards, &he, &read_json(inputs, "he_reference.json")?);
    defects::cards(&mut cards, inputs, &nasa)?;
    let status = if cards.iter().any(|c| c["status"] == "FAIL") {
        "FAIL"
    } else if cards.iter().any(|c| c["status"] == "HOLD") {
        "HOLD"
    } else {
        "PASS"
    };
    Ok(
        json!({"schema": "gaseq.w4-t1.qual.v1", "status": status, "version": identity.version, "git_commit": identity.git_commit,
        "platform": std::env::consts::OS, "CEA_sha256": gaseq_domain::sha256::hex_digest(&fs::read(cea_path)?),
        "catalogs": [nasa.catalog.hash, gri.catalog.hash, he.catalog.hash], "input_sha256": input_hashes,
        "numeric_locale_env": std::env::var("LC_NUMERIC").ok(), "lang_env": std::env::var("LANG").ok(),
        "cards": cards}),
    )
}

pub(super) fn main() -> Result<std::process::ExitCode, Failed> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let overdrive = args
        .first()
        .is_some_and(|arg| arg == "--def-qual-overdrive");
    if overdrive || args.first().is_some_and(|arg| arg == "--def-qual") {
        let (references, catalog) = match args.as_slice() {
            [_] if !overdrive => (
                Path::new("cea_ref_def"),
                Path::new("inputs/nasa_gas_graphite_23.yaml"),
            ),
            [_, references, catalog] => (Path::new(references), Path::new(catalog)),
            _ => {
                return Err(io::Error::other(
                    "usage: gaseq-qual --def-qual [REFERENCE_DIRECTORY CATALOG_YAML] or --def-qual-overdrive REFERENCE_DIRECTORY CATALOG_YAML",
                )
                .into());
            }
        };
        let receipt = if overdrive {
            def::run_overdrive(references, catalog)?
        } else {
            def::run(references, catalog)?
        };
        println!("{}", serde_json::to_string_pretty(&receipt)?);
        return Ok(if receipt["status"] == "PASS" {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        });
    }
    if let [action, inputs, key, pair, estimate, solver] = args.as_slice() {
        ensure(action == "--raw-defect", "invalid diagnostic command")?;
        let result = defects::raw(
            Path::new(inputs),
            &key.to_string_lossy(),
            pair == "TV",
            estimate.to_string_lossy().parse()?,
            solver == "gibbs",
        )?;
        println!("{}", serde_json::to_string(&result)?);
        return Ok(std::process::ExitCode::SUCCESS);
    }
    let inputs = match args.as_slice() {
        [] => Path::new("inputs"),
        [inputs] | [inputs, _] => Path::new(inputs),
        _ => {
            return Err(
                io::Error::other("usage: gaseq-qual [INPUT_DIRECTORY [CHECKPOINT]]").into(),
            );
        }
    };
    let receipt = run(inputs)?;
    println!("{}", serde_json::to_string_pretty(&receipt)?);
    Ok(if receipt["status"] == "PASS" {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    })
}
