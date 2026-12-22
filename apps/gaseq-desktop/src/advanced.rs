use super::engine::{self, SolveRequest};
use gaseq_backend_cantera::{CanteraFactory, CanteraWaveGas};
use gaseq_domain::catalog::ThermoCatalog;
use gaseq_domain::*;
use serde::Deserialize;
use serde_json::{Value, json};

pub const GRAPHITE: &str = "nasa_gas_graphite_23.yaml";

#[derive(Clone, Deserialize)]
pub struct AdvancedOptions {
    pub graphite: bool,
    pub mach_input: bool,
    pub speed: f64,
    pub reflected: bool,
}

fn wave(state: &ShockState) -> Value {
    json!({
        "t_k": state.gas.t_k, "p_pa": state.gas.p_pa, "rho_kg_m3": state.gas.rho_kg_m3,
        "u_lab_m_s": state.u_lab_m_s, "u_wave_m_s": state.u_wave_frame_m_s,
        "mach": state.mach_wave_frame, "x": state.gas.mole_fractions,
        "mass": state.residuals.mass, "momentum": state.residuals.momentum, "energy": state.residuals.energy,
    })
}

fn wave_export(
    wave: &ShockState,
    initial: &MixtureState,
    catalog: &ThermoCatalog,
) -> Result<(engine::ThermoStateDto, Vec<engine::ProductItemDto>), Error> {
    let weights = engine::product_weights(catalog);
    let mw = wave.gas.mole_fractions.iter().try_fold(0.0, |sum, (species, x)| {
        Ok::<_, Error>(sum + x * engine::product_weight(&weights, species)?)
    })?;
    let mol = Unit::Mole.from_si(initial.mass.si() / mw);
    if !mw.is_finite() || mw <= 0.0 || !mol.is_finite() || mol <= 0.0 {
        return Err(engine::product_error("Invalid wave product molecular weight or amount"));
    }
    let feed: Vec<_> = wave.gas.mole_fractions.iter().filter(|(_, x)| **x > 0.0)
        .map(|(name, x)| engine::FeedItemDto {raw_name:name.clone(), mol:x * mol}).collect();
    let downstream = engine::build_feed_state(catalog, wave.gas.t_k, wave.gas.p_pa, &feed)?;
    let state = CanteraFactory.open(&catalog.catalog, engine::DEFAULT_POLICY)?.evaluate(&downstream)?;
    let mut products = Vec::with_capacity(wave.gas.mole_fractions.len());
    for (name, &x) in &wave.gas.mole_fractions {
        let y = x * engine::product_weight(&weights, name)? / mw;
        if !x.is_finite() || !y.is_finite() || !(x * mol).is_finite() {
            return Err(engine::product_error(format!("Invalid wave product quantities for {name}")));
        }
        products.push(engine::ProductItemDto {raw_name:name.clone(), mole_fraction:x, mass_fraction:y, mol:x * mol});
    }
    products.sort_by(|a, b| b.mole_fraction.total_cmp(&a.mole_fraction));
    Ok((engine::state_to_dto(&state, false), products))
}

fn calculate(req: &SolveRequest, opts: AdvancedOptions) -> Result<Value, Error> {
    let control = SolveControl {
        budget: engine::DEFAULT_BUDGET,
        cancelled: &|| false,
    };
    let (_, bytes, _) =
        engine::load_catalog_raw(GRAPHITE).map_err(|e| Error::new(ErrorKind::DataMismatch, e))?;
    let (gas_catalog, solid) = ThermoCatalog::parse_graphite_catalog(GRAPHITE, &bytes)?;
    if opts.graphite && !matches!(req.mode.as_str(), "SHOCK" | "CJ") {
        if req.frozen || !req.disabled_products.is_empty() {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "Graphite requires equilibrium and an unrestricted gas selection",
            ));
        }
        let (constraint, t, p) = match req.mode.as_str() {
            "TP" => (
                GraphiteConstraint::Tp,
                req.target_t2_k.unwrap_or(req.t1_k),
                req.target_p2_pa.unwrap_or(req.p1_pa),
            ),
            "HP" if req.target_p2_pa.unwrap_or(req.p1_pa) == req.p1_pa => {
                (GraphiteConstraint::Hp, req.t1_k, req.p1_pa)
            }
            _ => {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "Graphite supports TP and HP at unchanged pressure",
                ));
            }
        };
        let feed = engine::build_feed_state(&gas_catalog, t, p, &req.feed)?;
        let original_feed = engine::build_feed_state(&gas_catalog, req.t1_k, req.p1_pa, &req.feed)?;
        let initial = CanteraFactory
            .open(&gas_catalog.catalog, engine::DEFAULT_POLICY)?
            .evaluate(&original_feed)?;
        let result = gaseq_app::solve_graphite(
            &CanteraFactory,
            &gas_catalog,
            &solid,
            &MultiphaseSolveRequest { feed, constraint },
            engine::DEFAULT_POLICY,
            &control,
        )?;
        let checked = &result.state;
        let mut weights = engine::product_weights(&gas_catalog);
        weights.extend(engine::product_weights(&solid));
        let products = engine::mixture_products(&checked.state, &weights, true)?;
        let initial_dto = engine::state_to_dto(&initial, false);
        let final_dto = engine::state_to_dto(&checked.state, false);
        let balances: Vec<_> = checked
            .inventory_residuals
            .iter()
            .map(|(element, residual)| {
                json!({
                    "element": format!("{element:?}"), "residual_kmol": residual,
                    "in_kmol": initial.element_kmol.get(element).map_or(0.0, |v| v.si()),
                    "out_kmol": checked.state.element_kmol.get(element).map_or(0.0, |v| v.si()),
                })
            })
            .collect();
        let residuals: Vec<_> = checked
            .target_residuals
            .iter()
            .map(|(name, value)| json!({"name":name, "value":value}))
            .collect();
        return Ok(json!({
            "advanced": {"kind": "graphite", "soot_formed": result.soot_formed,
                "condensed_moles": result.condensed_moles, "x": result.condensed_mole_fraction,
                "y": result.condensed_mass_fraction},
            "initial": initial_dto, "final_state": final_dto,
            "vp_vr": final_dto.volume_m3 / initial_dto.volume_m3,
            "np_nr": final_dto.total_mol / initial_dto.total_mol,
            "delta_t_k": final_dto.t_k - initial_dto.t_k,
            "products": products, "element_balances": balances, "target_residuals": residuals,
        }));
    }
    let feed = engine::build_feed_state(&gas_catalog, req.t1_k, req.p1_pa, &req.feed)?;
    let initial = CanteraFactory.open(&gas_catalog.catalog, engine::DEFAULT_POLICY)?.evaluate(&feed)?;
    let yaml = std::str::from_utf8(&bytes)
        .map_err(|e| Error::new(ErrorKind::DataMismatch, e.to_string()))?;
    let mut gas = CanteraWaveGas::new(yaml, &gas_catalog.phase_id)?;
    match req.mode.as_str() {
        "SHOCK" => {
            let speed = if opts.mach_input {
                WaveSpeed::Mach(opts.speed)
            } else {
                WaveSpeed::Speed(Velocity::new(opts.speed)?)
            };
            let result = gaseq_app::solve_shock(
                &mut gas,
                &ShockRequest {
                    feed,
                    speed,
                    frozen: req.frozen,
                    compute_reflected: opts.reflected,
                    branch: Branch::Strong,
                },
                &control,
            )?;
            let (incident, products) = wave_export(&result.incident, &initial, &gas_catalog)?;
            let reflected = result.reflected.as_ref().map(|state| wave_export(state, &initial, &gas_catalog)).transpose()?;
            Ok(
                json!({"initial":engine::state_to_dto(&initial, false), "final_state":incident,
                "reflected_export":reflected.map(|(state, products)| json!({"final_state":state,"products":products})),
                "advanced": {"kind": "shock", "incident": wave(&result.incident),
                "reflected": result.reflected.as_ref().map(wave), "mach1": result.mach1,
                "u1_m_s": result.u1_m_s},
                "products": products}),
            )
        }
        "CJ" => {
            let r = gaseq_app::solve_detonation(&mut gas, &DetonationRequest { feed }, &control)?;
            let (state, products) = wave_export(&r.cj_state, &initial, &gas_catalog)?;
            Ok(
                json!({"initial":engine::state_to_dto(&initial, false), "final_state":state,
                "advanced": {"kind": "cj", "d_cj_m_s": r.d_cj_m_s, "m_cj": r.m_cj,
                "p_cj_pa": r.p_cj_pa, "t_cj_k": r.t_cj_k, "rho_cj": r.rho_cj,
                "gamma_s_cj": r.gamma_s_cj, "a_eq_cj_m_s": r.a_eq_cj_m_s,
                "sonic_rel_err": r.sonic_rel_err, "tangency_rel_err": r.tangency_rel_err},
                "products": products}),
            )
        }
        _ => Err(Error::new(ErrorKind::InvalidInput, "Unknown advanced mode")),
    }
}

#[tauri::command]
pub async fn solve_advanced(req: SolveRequest, options: AdvancedOptions) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        let mut response = match calculate(&req, options) {
            Ok(value) => value,
            Err(error) => json!({"ok": false, "message": error.message,
                "error_kind": format!("{:?}", error.kind), "status_label": format!("{:?}", error.kind)}),
        };
        if response["ok"].is_null() {
            response["ok"] = json!(true);
            response["message"] = json!("Cantera 3.2.0");
            response["status_label"] = json!("Solved · Cantera 3.2.0");
            response["source_label"] = json!("Cantera 3.2.0 · NASA-23 + C(gr)");
        }
        response["mode"] = json!(req.mode);
        response["elapsed_ms"] = json!(start.elapsed().as_secs_f64() * 1000.0);
        response["request_id"] = json!(req.request_id);
        response["revision"] = json!(req.revision);
        response
    }).await.map_err(|e| e.to_string())
}
