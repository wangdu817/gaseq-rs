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

fn wave_products(state: &ShockState) -> Vec<Value> {
    let mut fractions: Vec<_> = state.gas.mole_fractions.iter().collect();
    fractions.sort_by(|a, b| b.1.total_cmp(a.1));
    fractions
        .into_iter()
        .map(|(name, x)| json!({"raw_name": name, "mole_fraction": x}))
        .collect()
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
        let mut products = Vec::new();
        if let Some(gas) = checked
            .state
            .phases
            .iter()
            .find(|phase| phase.id == gas_catalog.phase_id)
        {
            let mut fractions: Vec<_> = gas.mole_fractions.iter().collect();
            fractions.sort_by(|a, b| b.1.total_cmp(a.1));
            products.extend(fractions.into_iter().map(|(name, x)| {
                json!({
                    "raw_name": name, "mole_fraction": x,
                    "mol": gas.species_amounts.get(name).map(|n| Unit::Mole.from_si(n.si())),
                })
            }));
        }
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
            "initial": engine::state_to_dto(&initial, false),
            "final_state": engine::state_to_dto(&checked.state, false),
            "products": products, "element_balances": balances, "target_residuals": residuals,
        }));
    }
    let feed = engine::build_feed_state(&gas_catalog, req.t1_k, req.p1_pa, &req.feed)?;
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
            Ok(
                json!({"advanced": {"kind": "shock", "incident": wave(&result.incident),
                "reflected": result.reflected.as_ref().map(wave), "mach1": result.mach1,
                "u1_m_s": result.u1_m_s},
                "products": wave_products(&result.incident)}),
            )
        }
        "CJ" => {
            let r = gaseq_app::solve_detonation(&mut gas, &DetonationRequest { feed }, &control)?;
            Ok(
                json!({"advanced": {"kind": "cj", "d_cj_m_s": r.d_cj_m_s, "m_cj": r.m_cj,
                "p_cj_pa": r.p_cj_pa, "t_cj_k": r.t_cj_k, "rho_cj": r.rho_cj,
                "gamma_s_cj": r.gamma_s_cj, "a_eq_cj_m_s": r.a_eq_cj_m_s,
                "sonic_rel_err": r.sonic_rel_err, "tangency_rel_err": r.tangency_rel_err},
                "products": wave_products(&r.cj_state)}),
            )
        }
        _ => Err(Error::new(ErrorKind::InvalidInput, "Unknown advanced mode")),
    }
}

#[tauri::command]
pub async fn solve_advanced(req: SolveRequest, options: AdvancedOptions) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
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
        response["request_id"] = json!(req.request_id);
        response["revision"] = json!(req.revision);
        response
    }).await.map_err(|e| e.to_string())
}
