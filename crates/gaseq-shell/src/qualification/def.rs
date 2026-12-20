use super::*;
use gaseq_backend_cantera::CanteraWaveGas;
use gaseq_domain::sha256::hex_digest;

const CEA: &str = "e6c230ed1834a1ff6ca7d617022201ebc5d80ecf253a7e257c50c05e663179fd";
const THERMO: &str = "bd29483abff95844872c16c656334a9767ca871726577614135b3f183cf61111";
const CATALOG: &str = "nasa_gas_graphite_23.yaml";

fn string<'a>(value: &'a J, key: &str) -> Result<&'a str, Failed> {
    value[key]
        .as_str()
        .ok_or_else(|| io::Error::other(format!("missing string: {key}")).into())
}

fn reference(directory: &Path, row: &J) -> Result<(String, Vec<String>), Failed> {
    let out = string(row, "out_file")?;
    ensure(
        Path::new(out).file_name().is_some_and(|name| name == out),
        "invalid CEA output path",
    )?;
    let bytes = fs::read(directory.join(out))?;
    let hash = hex_digest(&bytes);
    ensure(
        hash == string(row, "out_sha256")?,
        format!("CEA output hash mismatch: {out}"),
    )?;
    let warnings = String::from_utf8_lossy(&bytes)
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("NO CONVERGENCE") || line.contains("ANSWERS NOT RELIABLE"))
        .map(str::to_owned)
        .collect();
    Ok((hash, warnings))
}

fn feed_from_initial(catalog: &ThermoCatalog, init: &J) -> Result<FeedState, Failed> {
    let map = init["reactants"]
        .as_object()
        .ok_or_else(|| io::Error::other("missing reactants"))?;
    let composition = map
        .keys()
        .map(|id| Ok((id.as_str(), number(&init["reactants"], id)?)))
        .collect::<Result<Vec<_>, Failed>>()?;
    Ok(feed(
        catalog,
        number(init, "T1_K")?,
        1e5 * number(init, "P1_bar")?,
        &composition,
    )?)
}

#[derive(Default)]
struct Comparison {
    fields: BTreeMap<String, J>,
    failed: Vec<String>,
}

impl Comparison {
    fn compare(&mut self, key: &str, actual: f64, reference: f64, limit: f64, absolute: bool) {
        let abs = (actual - reference).abs();
        let rel = if reference != 0.0 {
            Some(abs / reference.abs())
        } else {
            None
        };
        let error = if absolute {
            abs
        } else {
            rel.unwrap_or(f64::INFINITY)
        };
        if !error.is_finite() || error > limit {
            self.failed.push(key.into());
        }
        self.fields.insert(
            key.into(),
            json!({
                "actual": actual, "reference": reference, "abs_error": abs, "rel_error": rel,
                "limit": limit, "limit_basis": if absolute { "absolute" } else { "relative" }
            }),
        );
    }

    fn composition(
        &mut self,
        actual: &BTreeMap<String, f64>,
        expected: &J,
        multiplier: f64,
    ) -> Result<(), Failed> {
        let fields = expected
            .as_object()
            .ok_or_else(|| io::Error::other("missing reference composition"))?;
        for id in fields.keys() {
            let name = id.trim_start_matches('*');
            let x = multiplier * actual.get(name).copied().unwrap_or(0.0);
            self.compare(&format!("X:{name}"), x, number(expected, id)?, 1.0e-3, true);
        }
        Ok(())
    }

    fn receipt(self, results: J) -> J {
        json!({
            "status": if self.failed.is_empty() { "PASS" } else { "FAIL" },
            "comparison": self.fields,
            "failed_fields": self.failed,
            "results": results,
        })
    }
}

fn graphite(catalog: &ThermoCatalog, solid: &ThermoCatalog, card: &J) -> Card {
    let (constraint, initial_t) = match string(card, "problem")? {
        "tp" => (GraphiteConstraint::Tp, number(card, "T_K")?),
        "hp" => (GraphiteConstraint::Hp, 298.15),
        _ => return Err(io::Error::other("unknown graphite constraint").into()),
    };
    // Manifest reactant amounts are mol. Preserve their physical extensive basis in the API.
    let feed = feed(
        catalog,
        initial_t,
        1e5 * number(card, "P_bar")?,
        &[
            (
                string(card, "fuel")?,
                1e-3 * number(&card["moles"], "fuel")?,
            ),
            ("O2", 1e-3 * number(&card["moles"], "O2")?),
            ("N2", 1e-3 * number(&card["moles"], "N2")?),
        ],
    )?;
    let result = gaseq_app::solve_graphite(
        &CanteraFactory,
        catalog,
        solid,
        &MultiphaseSolveRequest { feed, constraint },
        POLICY,
        &CONTROL,
    )?;
    let observed = &result.state.state;
    let expected_x = number(card, "C_gr_mole_fraction")?;
    let expected_t = number(card, "T_K")?;
    let mut cmp = Comparison::default();
    cmp.compare(
        "T_K",
        observed.temperature.si(),
        expected_t,
        5.0_f64.max(0.003 * expected_t),
        true,
    );
    cmp.compare(
        "P_bar",
        observed.pressure.si() / 1e5,
        number(card, "P_bar")?,
        1e-7,
        false,
    );
    cmp.compare(
        "rho_kg_m3",
        observed.density.si(),
        number(card, "rho_kg_m3")?,
        0.005,
        false,
    );
    cmp.compare(
        "X_C(gr)",
        result.condensed_mole_fraction,
        expected_x,
        0.005,
        true,
    );
    cmp.compare(
        "Y_C(gr)",
        result.condensed_mass_fraction,
        12.011 * expected_x / ((1.0 - expected_x) * number(card, "M_g_mol")?),
        0.005,
        true,
    );
    cmp.composition(
        &observed.phases[0].mole_fractions,
        &card["top_gas_mole_fractions"],
        1.0 - result.condensed_mole_fraction,
    )?;
    if result.soot_formed != (expected_x > 0.0)
        || (expected_x == 0.0 && result.condensed_mole_fraction != 0.0)
    {
        cmp.failed.push("graphite presence".into());
    }
    Ok(cmp.receipt(json!({
        "state": state(&result.state), "soot_formed": result.soot_formed,
        "condensed_moles": result.condensed_moles, "condensed_mole_fraction": result.condensed_mole_fraction,
        "condensed_mass_fraction": result.condensed_mass_fraction,
        "manifest_mass_fraction_approx_raw": number(card, "C_gr_mass_fraction_approx")?,
    })))
}

fn gas_state(gas: &GasWaveState) -> J {
    json!({"T_K": gas.t_k, "P_Pa": gas.p_pa, "rho_kg_m3": gas.rho_kg_m3, "h_J_kg": gas.h_j_kg,
        "s_J_kgK": gas.s_j_kg_k, "a_frozen_m_s": gas.a_frozen_m_s, "X": gas.mole_fractions})
}

fn wave_state(result: &ShockState) -> J {
    json!({"gas": gas_state(&result.gas), "D_lab_m_s": result.wave_speed_lab_m_s,
        "u_lab_m_s": result.u_lab_m_s, "w_m_s": result.u_wave_frame_m_s, "a_m_s": result.a_m_s,
        "M_wave": result.mach_wave_frame, "RH": {"mass": result.residuals.mass,
            "momentum": result.residuals.momentum, "energy": result.residuals.energy}})
}

fn cea_incident_conservation(
    catalog: &ThermoCatalog,
    gas: &mut CanteraWaveGas,
    card: &J,
    reference: &J,
) -> Card {
    let fresh = feed_from_initial(catalog, &card["initial"])?;
    let seed = fresh.phases[0]
        .amounts
        .iter()
        .map(|(id, n)| (id.clone(), n.si()))
        .collect();
    let upstream = gas.evaluate_wave_gas(
        &seed,
        WaveThermoPoint::Tp(fresh.temperature.si(), fresh.pressure.si()),
        true,
    )?;
    let p1 = upstream.p_pa;
    let p2 = 1e5 * number(reference, "P2_bar")?;
    let w1 = number(reference, "u1_m_s")?;
    let w2 = number(reference, "u2_m_s")?;
    let rho2 = number(reference, "rho2_kg_m3")?;
    let j1 = upstream.rho_kg_m3 * w1;
    let j2 = rho2 * w2;
    let q1 = p1 + j1 * w1;
    let q2 = p2 + j2 * w2;
    Ok(json!({"mass_rel": (j1-j2).abs() / j1.abs().max(j2.abs()),
        "momentum_rel": (q1-q2).abs() / q1.abs().max(q2.abs())}))
}

fn shocks(
    catalog: &ThermoCatalog,
    gas: &mut CanteraWaveGas,
    card: &J,
    reference_card: &J,
    frozen: bool,
    warnings: &[String],
) -> Card {
    let init = &card["initial"];
    let (mode, number_text) = string(init, "spec")?
        .split_once('=')
        .ok_or_else(|| io::Error::other("missing shock speed mode"))?;
    let speed = match mode {
        "mach1" => WaveSpeed::Mach(number_text.parse()?),
        "u1" => WaveSpeed::Speed(Velocity::new(number_text.parse()?)?),
        _ => return Err(io::Error::other("unknown shock speed mode").into()),
    };
    let request = ShockRequest {
        feed: feed_from_initial(catalog, init)?,
        speed,
        frozen,
        compute_reflected: true,
        branch: Branch::Strong,
    };
    let calculated = gaseq_app::solve_shock(gas, &request, &CONTROL);
    let ir = &reference_card["incident"];
    let rr = &reference_card["reflected"];
    if !warnings.is_empty() {
        let diagnostic = cea_incident_conservation(catalog, gas, card, ir)?;
        return Ok(
            json!({"status": "HOLD", "reason": "CEA SHCK marked reference unreliable",
                "reference_warnings": warnings, "cea_incident_rh_diagnostic": diagnostic,
                "reference": {"incident": ir, "reflected": rr},
                "solver_error": calculated.as_ref().err().map(ToString::to_string),
                "results": calculated.ok().map(|r| json!({"incident":wave_state(&r.incident),
                    "reflected":r.reflected.as_ref().map(wave_state)})),
            }),
        );
    }
    let result = calculated?;
    let mut cmp = Comparison::default();
    let i = &result.incident;
    let r = result
        .reflected
        .as_ref()
        .ok_or_else(|| io::Error::other("missing reflected state"))?;
    let rel = 0.002;
    for (key, value) in [
        ("u1_m_s", result.u1_m_s),
        ("mach1", result.mach1),
        ("T2_K", i.gas.t_k),
        ("P2_bar", i.gas.p_pa / 1e5),
        ("rho2_kg_m3", i.gas.rho_kg_m3),
        ("u2_m_s", i.u_wave_frame_m_s),
        ("v2_m_s", i.u_lab_m_s),
        ("M2_shock_frame", i.mach_wave_frame),
        ("a2_m_s", i.a_m_s),
        ("gamma_s2", i.a_m_s.powi(2) * i.gas.rho_kg_m3 / i.gas.p_pa),
    ] {
        cmp.compare(key, value, number(ir, key)?, rel, false);
    }
    for (key, value) in [
        ("T5_K", r.gas.t_k),
        ("P5_bar", r.gas.p_pa / 1e5),
        ("rho5_kg_m3", r.gas.rho_kg_m3),
        ("a5_m_s", r.a_m_s),
        ("gamma_s5", r.a_m_s.powi(2) * r.gas.rho_kg_m3 / r.gas.p_pa),
    ] {
        cmp.compare(key, value, number(rr, key)?, rel, false);
    }
    if i.residuals.max() >= 1e-6 || r.residuals.max() >= 1e-6 || r.u_lab_m_s.abs() > 1e-3 {
        cmp.failed.push("RH or stationary wall".into());
    }
    Ok(cmp.receipt(json!({"incident": wave_state(i), "reflected": wave_state(r)})))
}

fn detonation(catalog: &ThermoCatalog, gas: &mut CanteraWaveGas, card: &J) -> Card {
    let result = gaseq_app::solve_detonation(
        gas,
        &DetonationRequest {
            feed: feed_from_initial(catalog, &card["initial"])?,
        },
        &CONTROL,
    )?;
    let mut cmp = Comparison::default();
    for (key, value) in [
        ("D_CJ_m_s", result.d_cj_m_s),
        ("M_CJ", result.m_cj),
        ("T_CJ_K", result.t_cj_k),
        ("P_CJ_bar", result.p_cj_pa / 1e5),
        ("rho_CJ_kg_m3", result.rho_cj),
        ("gamma_s_CJ", result.gamma_s_cj),
        ("a_eq_CJ_m_s", result.a_eq_cj_m_s),
    ] {
        cmp.compare(key, value, number(card, key)?, 0.005, false);
    }
    let mut composition = Comparison::default();
    composition.composition(
        &result.cj_state.gas.mole_fractions,
        &card["top_product_mole_fractions"],
        1.0,
    )?;
    // The native CEA library differs from this catalog. Spec §8 treats that
    // cross-library composition difference as a separate reference comparison.
    let composition = json!({
        "fields": composition.fields,
        "exceeds_abs_0p001_reporting_level": composition.failed,
        "external_library_comparison": true
    });
    Ok(cmp.receipt(json!({"state": wave_state(&result.cj_state), "sonic_rel_err": result.sonic_rel_err,
        "tangency_rel_err": result.tangency_rel_err, "grid_speed_rel_err": result.grid_speed_rel_err,
        "native_cea_composition": composition})))
}

fn boundary(catalog: &ThermoCatalog, solid: &ThermoCatalog) -> Card {
    let mut rows = Vec::new();
    let mut chain = Vec::new();
    for ratio in [1.06, 1.04, 1.02, 1.0, 0.98, 0.96, 0.94, 0.92, 0.90] {
        let initial = feed(
            catalog,
            1200.0,
            1e5,
            &[("CH4", 0.001), ("O2", 5e-4 * ratio)],
        )?;
        let result = gaseq_app::solve_graphite(
            &CanteraFactory,
            catalog,
            solid,
            &MultiphaseSolveRequest {
                feed: initial,
                constraint: GraphiteConstraint::Tp,
            },
            POLICY,
            &CONTROL,
        )?;
        chain.push(result.condensed_mole_fraction);
        rows.push(json!({"O_C_atomic":ratio, "X_C(gr)":result.condensed_mole_fraction}));
    }
    let hydrogen = feed(
        catalog,
        1200.0,
        1e5,
        &[("H2", 0.002), ("O2", 0.001), ("Ar", 0.007)],
    )?;
    let zero = gaseq_app::solve_graphite(
        &CanteraFactory,
        catalog,
        solid,
        &MultiphaseSolveRequest {
            feed: hydrogen,
            constraint: GraphiteConstraint::Tp,
        },
        POLICY,
        &CONTROL,
    )?;
    Ok(
        json!({"status": if chain[0] == 0.0 && chain[chain.len()-1] > 0.0
        && chain.windows(2).all(|p| p[1] >= p[0] - 1e-11) && zero.condensed_moles == 0.0 { "PASS" } else { "FAIL" },
        "CH4_TP_1200K_1bar": rows, "zero_carbon_condensed_moles": zero.condensed_moles}),
    )
}

pub(super) fn run(directory: &Path, catalog_path: &Path) -> Card {
    enable_qualification_warnings()?;
    gaseq_backend_cantera::route_qualification_logs_to_stderr()?;
    let identity = CanteraFactory.identity()?;
    let yaml = fs::read_to_string(catalog_path)?;
    let (catalog, solid) = ThermoCatalog::parse_graphite_catalog(CATALOG, yaml.as_bytes())?;
    let mut gas = CanteraWaveGas::new(&yaml, &catalog.phase_id)?;
    let mut cards = Vec::new();
    let mut manifest_hashes = BTreeMap::new();
    for (group, filename) in [
        ("D", "D_graphite_manifest.json"),
        ("E", "E_shock_manifest.json"),
        ("F", "F_detonation_manifest.json"),
    ] {
        let bytes = fs::read(directory.join(filename))?;
        let manifest: J = serde_json::from_slice(&bytes)?;
        ensure(
            manifest["cea_exe_sha256"] == CEA && manifest["thermo_lib_sha256"] == THERMO,
            "unexpected CEA provenance",
        )?;
        manifest_hashes.insert(filename, hex_digest(&bytes));
        let rows = manifest["cases"]
            .as_array()
            .ok_or_else(|| io::Error::other("missing cases"))?;
        ensure(
            rows.len() == 6,
            format!("{group} requires six reference cases"),
        )?;
        let mut ids = std::collections::BTreeSet::new();
        for card in rows {
            let id = string(card, "case_id")?;
            ensure(
                id.starts_with(group) && ids.insert(id),
                "unexpected or duplicate case id",
            )?;
            let modes: &[&str] = if group == "E" {
                &["frozen", "equilibrium"]
            } else {
                &[""]
            };
            for mode in modes {
                let row = if group == "E" {
                    &card["results"][mode]
                } else {
                    card
                };
                let mut capture = || -> Card {
                    let (hash, warnings) = reference(directory, row)?;
                    let result = match group {
                        "D" => graphite(&catalog, &solid, card),
                        "E" => shocks(&catalog, &mut gas, card, row, *mode == "frozen", &warnings),
                        _ => detonation(&catalog, &mut gas, card),
                    };
                    let mut result =
                        result.unwrap_or_else(|e| json!({"status":"FAIL","error":e.to_string()}));
                    result["reference_sha256"] = json!(hash);
                    result["reference_file"] = row["out_file"].clone();
                    if !warnings.is_empty() && group != "E" {
                        result["status"] = json!("HOLD");
                        result["reference_warnings"] = json!(warnings);
                    }
                    Ok(result)
                };
                let mut value = capture()
                    .unwrap_or_else(|error| json!({"status":"FAIL","error":error.to_string()}));
                value["group"] = json!(group);
                value["id"] = json!(if mode.is_empty() {
                    id.to_string()
                } else {
                    format!("{id}/{mode}")
                });
                cards.push(value);
            }
        }
    }
    let boundary = boundary(&catalog, &solid)
        .unwrap_or_else(|error| json!({"status":"FAIL","error":error.to_string()}));
    let failed = cards.iter().filter(|row| row["status"] == "FAIL").count();
    let held = cards.iter().filter(|row| row["status"] == "HOLD").count();
    let status = if failed > 0 || boundary["status"] != "PASS" {
        "FAIL"
    } else if held > 0 {
        "HOLD"
    } else {
        "PASS"
    };
    Ok(
        json!({"schema":"gaseq.w9-t2.def-qual.v1","status":status,"platform":std::env::consts::OS,
        "version":identity.version,"git_commit":identity.git_commit,"manifest_sha256":manifest_hashes,
        "cea_exe_sha256":CEA,"thermo_lib_sha256":THERMO,"catalog_sha256":catalog.catalog.hash,
        "lang":std::env::var("LANG").ok(), "count":{"pass":cards.len()-held-failed,"hold":held,"fail":failed},
        "graphite_boundary":boundary,"cards":cards}),
    )
}

pub(super) fn run_overdrive(directory: &Path, catalog_path: &Path) -> Card {
    const SAME_DATA_THERMO: &str =
        "461026d5a3ab7ee5dbc3c885a7062a7aa655b76e147de1cb444d72c62e7badde";
    enable_qualification_warnings()?;
    gaseq_backend_cantera::route_qualification_logs_to_stderr()?;
    let identity = CanteraFactory.identity()?;
    let bytes = fs::read(directory.join("E_overdrive_manifest.json"))?;
    let manifest: J = serde_json::from_slice(&bytes)?;
    ensure(
        manifest["cea_exe_sha256"] == CEA && manifest["thermo_lib_sha256"] == SAME_DATA_THERMO,
        "unexpected same-data CEA provenance",
    )?;
    let yaml = fs::read_to_string(catalog_path)?;
    let (catalog, _) = ThermoCatalog::parse_graphite_catalog(CATALOG, yaml.as_bytes())?;
    let mut gas = CanteraWaveGas::new(&yaml, &catalog.phase_id)?;
    let rows = manifest["cases"]
        .as_array()
        .ok_or_else(|| io::Error::other("missing overdrive cases"))?;
    ensure(
        rows.len() == 2,
        "overdrive qualification requires two cases",
    )?;
    let mut cards = Vec::new();
    for (card, id) in rows.iter().zip(["E05b_H2_O2_Ar_M5p5", "E06b_CH4_air_M6p0"]) {
        ensure(string(card, "case_id")? == id, "unexpected overdrive card")?;
        let shock = &card["reference"];
        let cj = &card["cj"];
        let checked = |row: &J| -> Result<String, Failed> {
            let (hash, warnings) = reference(directory, row)?;
            ensure(
                warnings.is_empty(),
                format!("CEA warning in {id}: {warnings:?}"),
            )?;
            let input = Path::new(string(row, "out_file")?).with_extension("inp");
            ensure(
                hex_digest(&fs::read(directory.join(input))?) == string(row, "in_sha256")?,
                format!("CEA input hash mismatch: {id}"),
            )?;
            Ok(hash)
        };
        let mut attempt = || -> Card {
            let shock_hash = checked(shock)?;
            let cj_hash = checked(cj)?;
            ensure(
                number(&shock["incident"], "mach1")? > number(cj, "mach")?
                    && number(&shock["incident"], "u1_m_s")? > number(cj, "velocity_m_s")?,
                "CEA incident speed must exceed both CJ references",
            )?;
            let mut result = shocks(&catalog, &mut gas, card, shock, false, &[])?;
            result["reference_file"] = shock["out_file"].clone();
            result["reference_sha256"] = json!(shock_hash);
            result["cea_cj_reference"] = json!({
                "mach": cj["mach"], "velocity_m_s": cj["velocity_m_s"], "out_sha256": cj_hash
            });
            Ok(result)
        };
        let mut result =
            attempt().unwrap_or_else(|error| json!({"status": "FAIL", "error": error.to_string()}));
        result["id"] = json!(format!("{id}/equilibrium"));
        result["group"] = json!("E");
        cards.push(result);
    }
    let passed = cards.iter().filter(|card| card["status"] == "PASS").count();
    Ok(json!({
        "schema": "gaseq.w9-t2.def-overdrive.v1",
        "status": if passed == cards.len() { "PASS" } else { "FAIL" },
        "platform": std::env::consts::OS,
        "lang": std::env::var("LANG").ok(),
        "version": identity.version,
        "catalog_sha256": catalog.catalog.hash,
        "manifest_sha256": hex_digest(&bytes),
        "cea_exe_sha256": CEA,
        "thermo_lib_sha256": SAME_DATA_THERMO,
        "count": {"pass": passed, "fail": cards.len() - passed},
        "cards": cards
    }))
}
