use super::*;
use gaseq_backend_cantera::{FixedDefect, diagnose_raw, protected_diagnostic};
use gaseq_domain::{
    audit::{AuditContext, audit_state},
    feasibility::inventory_vector,
};
use std::process::Command;

const GRI_SHA: &str = "06650b1e0ee0012f6903d5328b1bb218cb6007d07f8ebe375d18f24811039345";

fn fixture(key: &str, tv: bool, estimate: i32, gibbs: bool) -> Result<FixedDefect, Failed> {
    Ok(match key {
        "zero" => FixedDefect::ZeroCarbon { tv, estimate },
        "methane" => FixedDefect::MethaneTv { gibbs },
        "hydrogen" => FixedDefect::HydrogenTv { gibbs },
        _ => return Err(io::Error::other("unknown diagnostic fixture").into()),
    })
}

pub(super) fn raw(inputs: &Path, key: &str, tv: bool, estimate: i32, gibbs: bool) -> Card {
    enable_qualification_warnings()?;
    let gri = fs::read_to_string(inputs.join("gri30.yaml"))?;
    ensure(
        gaseq_domain::sha256::hex_digest(gri.as_bytes()) == GRI_SHA,
        "GRI30 source hash mismatch",
    )?;
    let graphite = fs::read_to_string(inputs.join("graphite_c.yaml"))?;
    let result = match diagnose_raw(&gri, &graphite, fixture(key, tv, estimate, gibbs)?) {
        Ok((v0, v, p, carbon)) => {
            let relative = (v / v0 - 1.0).abs();
            json!({"returned": true, "V_initial_m3": v0, "V_m3": v, "P_Pa": p,
                "solid_kmol": carbon, "relative_volume_drift": relative,
                "kernel_status": if tv && relative > 1e-9 { "FAIL" } else { "PASS" }})
        }
        Err(err) => json!({"returned": false, "error": err.to_string(), "kernel_status": "FAIL"}),
    };
    Ok(result)
}

fn raw_child(inputs: &Path, key: &str, tv: bool, estimate: i32, gibbs: bool) -> Card {
    let output = Command::new(std::env::current_exe()?)
        .args(["--raw-defect"])
        .arg(inputs)
        .args([
            key,
            if tv { "TV" } else { "TP" },
            &estimate.to_string(),
            if gibbs { "gibbs" } else { "vcs" },
        ])
        .output()?;
    ensure(
        output.status.success(),
        format!(
            "diagnostic child failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ),
    )?;
    let mut receipt: J = serde_json::from_slice(&output.stdout)?;
    receipt["stderr"] = json!(String::from_utf8_lossy(&output.stderr));
    Ok(receipt)
}

fn combined(gas: &ThermoCatalog, solid: &ThermoCatalog) -> ThermoCatalog {
    let mut result = gas.clone();
    result
        .catalog
        .species
        .extend(solid.catalog.species.iter().cloned());
    result.catalog.dependencies = vec![gas.catalog.hash.clone(), solid.catalog.hash.clone()];
    result.catalog.hash =
        gaseq_domain::sha256::hex_digest(result.catalog.dependencies.join("").as_bytes());
    result
}

fn checked(
    catalog: &ThermoCatalog,
    initial: &MixtureState,
    result: MixtureState,
) -> Result<CheckedState, Error> {
    let allowed = catalog
        .catalog
        .species
        .iter()
        .filter(|r| {
            r.atoms
                .keys()
                .all(|e| initial.element_kmol.get(e).is_some_and(|n| n.si() > 0.0))
        })
        .collect::<Vec<_>>();
    let target = Target::Tp(initial.temperature, result.pressure);
    audit_state(
        result,
        &AuditContext {
            expected_inventory: inventory_vector(&initial.element_kmol),
            expected_mass_kg: initial.mass.si(),
            allowed: &allowed,
            gas_phase: &catalog.phase_id,
            condensed_densities: &BTreeMap::from([("graphite".to_owned(), 2160.0)]),
            target: &target,
            frozen: None,
            equilibrium: true,
        },
    )
}

pub(super) fn cards(cards: &mut Vec<J>, inputs: &Path, nasa: &ThermoCatalog) -> Result<(), Failed> {
    let gri = ThermoCatalog::load(inputs.join("gri30_thermo.yaml"))?;
    ensure(
        gri.source_hash == GRI_SHA && gri.catalog.species.len() == 53,
        "invalid derived GRI30 thermo catalog",
    )?;
    let solid = ThermoCatalog::load(inputs.join("graphite_c.yaml"))?;
    let diagnostic = combined(&gri, &solid);
    let hydrogen = [("H2", 0.2), ("O2", 0.1), ("AR", 0.7)];
    for tv in [false, true] {
        for estimate in [-1, 0, 1] {
            let id = format!("D1-{}-{estimate}", if tv { "TV" } else { "TP" });
            let result = (|| {
                let raw = raw_child(inputs, "zero", tv, estimate, false)?;
                let first = feed(&diagnostic, 1200.0, 101325.0, &hydrogen)?;
                let mut products = problem(
                    &diagnostic,
                    &id,
                    first.clone(),
                    Target::Tp(first.temperature, first.pressure),
                    Chemistry::Equilibrium,
                )
                .products;
                products.condensed_candidates.push(solid.phase_id.clone());
                let defect = fixture("zero", tv, estimate, false)?;
                let attempt = (|| -> Card {
                    let (initial, result) = protected_diagnostic(&diagnostic.catalog,&first,&products,defect,true,None,&CONTROL)?;
                    products.condensed_candidates.clear();
                    let (_, baseline) = protected_diagnostic(&gri.catalog,&first,&products,defect,true,None,&CONTROL)?;
                    let v_error = (result.specific_volume.si()/initial.specific_volume.si()-1.0).abs();
                    let p_error = (result.pressure.si()/initial.pressure.si()-1.0).abs();
                    let r = checked(&diagnostic,&initial,result)?;
                    let x = r.state.phases[0].mole_fractions.iter().map(|(k,x)| (x-baseline.phases[0].mole_fractions.get(k).copied().unwrap_or(0.0)).abs()).fold(0.0_f64,f64::max);
                    let pass = r.state.phases.len() == 1 && r.state.element_kmol[&Element::C].si() == 0.0
                        && if tv { v_error <= 1e-9 } else { p_error <= 1e-7 };
                    Ok(json!({"status": if pass && x <= 1e-12 {"PASS"} else {"FAIL"},
                        "state": state(&r),"solid_kmol": 0.0,"relative_v": v_error,"relative_p": p_error,"gas_only_max_abs_X": x}))
                })().unwrap_or_else(|err| json!({"status": "FAIL", "error": err.to_string()}));
                Ok(
                    json!({"raw": raw, "protected": attempt, "status": attempt["status"],
                    "state": attempt["state"]}),
                )
            })();
            record(cards, "D1", &id, result);
        }
    }
    for key in ["methane", "hydrogen"] {
        let id = format!("D2-{key}");
        let result = (|| {
            let gibbs = raw_child(inputs, key, true, 0, true)?;
            let vcs = raw_child(inputs, key, true, 0, false)?;
            let propane_free = [
                ("CH4", 1.0 / 10.52),
                ("O2", 2.0 / 10.52),
                ("N2", 7.52 / 10.52),
            ];
            let first = if key == "methane" {
                feed(&gri, 2200.0, 101325.0, &propane_free)?
            } else {
                feed(&gri, 3000.0, 101325.0, &hydrogen)?
            };
            let products = problem(
                &gri,
                &id,
                first.clone(),
                Target::Tp(first.temperature, first.pressure),
                Chemistry::Equilibrium,
            )
            .products;
            let defect = fixture(key, true, 0, false)?;
            let protected = |normal: bool, replay: Option<f64>| -> Card {
                let (initial, result) = protected_diagnostic(
                    &gri.catalog,
                    &first,
                    &products,
                    defect,
                    normal,
                    replay,
                    &CONTROL,
                )?;
                let relative_v =
                    (result.specific_volume.si() / initial.specific_volume.si() - 1.0).abs();
                let fallback = result.provenance.contains("bounded ln P fallback");
                let checked = checked(&gri, &initial, result)?;
                Ok(
                    json!({"status": if relative_v <= 1e-9 {"PASS"} else {"FAIL"},
                    "relative_v": relative_v, "fallback": fallback, "state": state(&checked)}),
                )
            };
            let capture = |result: Card| {
                result.unwrap_or_else(|err| json!({"status":"FAIL","error":err.to_string()}))
            };
            let ratio = number(&gibbs, "V_m3")? / number(&gibbs, "V_initial_m3")?;
            let limited = capture(protected(false, None));
            let recovery = capture(protected(false, Some(ratio)));
            let normal = capture(protected(true, None));
            let rejected = gibbs["returned"] == true && gibbs["kernel_status"] == "FAIL";
            let pass = rejected
                && limited["status"] == "PASS"
                && recovery["status"] == "PASS"
                && recovery["fallback"] == true
                && normal["status"] == "PASS";
            Ok(
                json!({"status": if pass {"PASS"} else {"FAIL"}, "raw_gibbs": gibbs, "raw_vcs": vcs,
                "gibbs_drift_rejected": rejected, "protected_limited_budget": limited,
                "protected_replay_of_rejected_Gibbs_volume": recovery,
                "protected_new_session_normal_budget": normal, "state": recovery["state"]}),
            )
        })();
        record(cards, "D2", &id, result);
    }
    let carbon = (|| {
        let catalog = combined(nasa, &solid);
        let first = feed(
            &catalog,
            298.15,
            101325.0,
            &[("C2H2,acetylene", 1.0), ("O2", 0.625)],
        )?;
        let mut spec = problem(
            &catalog,
            "D2-graphite-rich",
            first,
            Target::Tp(Temperature::new(1200.0)?, Pressure::new(101325.0)?),
            Chemistry::Equilibrium,
        );
        spec.products.condensed_candidates.push(solid.phase_id);
        let mut backend = CanteraFactory.open(&catalog.catalog, POLICY)?;
        let solved = gaseq_domain::solver::solve_problem_with_densities(
            &catalog.catalog,
            &spec,
            &BTreeMap::from([("graphite".to_owned(), 2160.0)]),
            backend.as_mut(),
            &CONTROL,
        )?;
        let observed = solved
            .final_state
            .state
            .phases
            .iter()
            .find(|p| p.id == "graphite")
            .map_or(0.0, |p| p.amount.si());
        Ok(
            json!({"status": if observed > 0.0 {"PASS"} else {"FAIL"}, "state": state(&solved.final_state), "solid_kmol": observed}),
        )
    })();
    record(cards, "D2", "D2-graphite-rich", carbon);
    Ok(())
}
