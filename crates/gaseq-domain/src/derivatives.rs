use super::*;
use crate::feasibility::inventory_vector;
use crate::{
    ResponseSet, UnavailableReason, Validity, Value,
    thermo::{evaluate_nasa7, species_range},
};

const STEPS: [f64; 3] = [1e-3, 5e-4, 2.5e-4];

fn undefined(message: impl Into<String>) -> Error {
    failure(ErrorKind::DerivativeUndefined, message)
}

fn relative(a: f64, b: f64) -> f64 {
    (a - b).abs() / a.abs().max(b.abs())
}

fn slope(
    left: (f64, f64),
    center: (f64, f64),
    right: (f64, f64),
    uncertainty: f64,
) -> Result<f64, Error> {
    let (dx_l, dx_r) = (center.0 - left.0, right.0 - center.0);
    if dx_l.min(dx_r) <= 100.0 * uncertainty {
        return Err(undefined("denominator below uncertainty gate"));
    }
    let (dl, dr) = ((center.1 - left.1) / dx_l, (right.1 - center.1) / dx_r);
    let spread = relative(dl, dr);
    let central = (right.1 - left.1) / (dx_l + dx_r);
    if dl <= 0.0 || dr <= 0.0 || !spread.is_finite() || spread > 0.005 || !central.is_finite() {
        return Err(undefined(format!(
            "nonpositive derivative or one-sided disagreement {spread:e}"
        )));
    }
    Ok(central)
}

pub fn unavailable(error: Error) -> ResponseSet {
    let value = Value::Unavailable(UnavailableReason::Derivative(error));
    ResponseSet {
        cp: value.clone(),
        cv: value.clone(),
        cp_cv: value.clone(),
        gamma_s: value.clone(),
        a: value,
    }
}

/// Compute the response at an audited single-gas center with smooth, audited stencils.
pub fn check(
    catalog: &Catalog,
    spec: &ProblemSpec,
    center: &CheckedState,
    chemistry: &Chemistry,
    backend: &mut dyn ThermoBackend,
    control: &SolveControl<'_>,
) -> Result<ResponseSet, Error> {
    if catalog.hash != spec.catalog_hash {
        return Err(failure(
            ErrorKind::DataMismatch,
            "derivative catalog differs",
        ));
    }
    let state = &center.state;
    let [gas] = state.phases.as_slice() else {
        return Err(undefined("bulk multiphase response unavailable"));
    };
    if !matches!(state.validity, Validity::Checked)
        || gas.id != spec.products.gas_phase
        || spec.products.eos != crate::Eos::IdealGas
        || !spec.products.condensed_candidates.is_empty()
    {
        return Err(undefined("derivative requires a checked single ideal gas"));
    }
    let equilibrium = matches!(chemistry, Chemistry::Equilibrium);
    if equilibrium && !matches!(center.stability, crate::Stability::Stable) {
        return Err(undefined("equilibrium derivative requires a stable center"));
    }
    let candidates = if equilibrium {
        select_products(catalog, &spec.products)?
    } else {
        catalog
            .species
            .iter()
            .filter(|r| {
                r.phase == gas.id && gas.species_amounts.get(&r.id).is_some_and(|n| n.si() > 0.0)
            })
            .collect()
    };
    let stock = inventory_vector(&state.element_kmol);
    let allowed = candidates
        .into_iter()
        .filter(|r| {
            atom_column(r)
                .iter()
                .zip(stock)
                .all(|(&atoms, amount)| atoms == 0 || amount > 0.0)
        })
        .collect::<Vec<_>>();
    let products = ProductSet {
        selection: Selection::Only(allowed.iter().map(|r| r.id.clone()).collect()),
        ..spec.products.clone()
    };
    let (t0, p0, rho0) = (
        state.temperature.si(),
        state.pressure.si(),
        state.density.si(),
    );
    let (mut low, mut high) = (0.0_f64, f64::INFINITY);
    for record in &allowed {
        let [min, mid, max] = species_range(record)?;
        if t0 <= min || t0 >= max || (mid < max && t0 == mid) {
            return Err(undefined(format!(
                "{} has a temperature boundary at the center",
                record.id
            )));
        }
        low = low.max(if t0 > mid { mid } else { min });
        high = high.min(if t0 < mid { mid } else { max });
    }
    if allowed.is_empty()
        || t0 * (-STEPS[0]).exp() - t0 * 1e-7 <= low
        || t0 * STEPS[0].exp() + t0 * 1e-7 >= high
    {
        return Err(undefined(
            "largest stencil intersects a temperature boundary",
        ));
    }
    let mut guard = BudgetGuard {
        start: Instant::now(),
        used: 0,
        limit: control.budget,
        control,
        diagnostics: Vec::new(),
    };
    let center_tp = Target::Tp(state.temperature, state.pressure);
    let context = AuditContext {
        expected_inventory: stock,
        expected_mass_kg: state.mass.si(),
        allowed: &allowed,
        gas_phase: &gas.id,
        condensed_densities: &PhaseDensities::new(),
        target: &center_tp,
        frozen: (!equilibrium).then_some(state),
        equilibrium,
    };
    let same_phase = |sample: MixtureState| {
        if sample.phases.len() == 1 && sample.phases[0].id == gas.id {
            Ok(sample)
        } else {
            Err(undefined("derivative sample phase set changed"))
        }
    };
    let mut estimates = [[0.0; 5]; 3];
    for (estimate, delta) in estimates.iter_mut().zip(STEPS) {
        let temperatures = [t0 * (-delta).exp(), t0 * delta.exp()];
        let mut endpoints = [(0.0, 0.0, 0.0, 0.0, 0.0, 0.0); 2];
        for ((sample, temperature), sign) in endpoints.iter_mut().zip(temperatures).zip([-1.0, 1.0])
        {
            let t = Temperature::new(temperature)?;
            let p = Pressure::new(p0 * (sign * delta).exp())?;
            let checked_tp = |trial,
                              pressure,
                              guard: &mut BudgetGuard<'_, '_>,
                              backend: &mut dyn ThermoBackend| {
                let tp = Target::Tp(trial, pressure);
                same_phase(
                    audit_state(
                        sample_tp(
                            backend,
                            &products,
                            &state.element_kmol,
                            state,
                            chemistry,
                            guard,
                            trial,
                            pressure,
                        )?,
                        &AuditContext {
                            target: &tp,
                            ..context
                        },
                    )?
                    .state,
                )
            };
            let at_p = checked_tp(t, state.pressure, &mut guard, backend)?;
            let at_v = same_phase(sample_tv(
                backend,
                &products,
                &state.element_kmol,
                state,
                chemistry,
                &mut guard,
                t,
                state.specific_volume,
                &context,
            )?)?;
            // The SP root stays inside the same smooth interval as the heat-capacity stencil.
            let mut at_temperature =
                |trial| checked_tp(Temperature::new(trial)?, p, &mut guard, backend);
            let s0 = state.entropy.si();
            let residual = |sample: &MixtureState| (sample.entropy.si() - s0) / s0.abs().max(1.0);
            let [lo, hi] = temperatures;
            let fl = residual(&at_temperature(lo)?);
            let fh = residual(&at_temperature(hi)?);
            if fl > 0.0 || fh < 0.0 {
                return Err(undefined("SP lacks a bracket inside the smooth stencil"));
            }
            let root = brent(
                lo,
                hi,
                fl,
                fh,
                RootOptions {
                    x_relative: 1e-13,
                    residual: 1e-13,
                },
                &mut |trial| Ok(residual(&at_temperature(trial)?)),
            )?;
            let at_s = at_temperature(root)?;
            audit_target(&at_s, &Target::Sp(state.entropy, p))?;
            *sample = (
                at_p.temperature.si(),
                at_p.enthalpy.si(),
                at_v.temperature.si(),
                at_v.internal_energy.si(),
                at_s.pressure.si(),
                at_s.density.si(),
            );
        }
        let [l, r] = endpoints;
        let cp = slope((l.0, l.1), (t0, state.enthalpy.si()), (r.0, r.1), t0 * 1e-7)?;
        let cv = slope(
            (l.2, l.3),
            (t0, state.internal_energy.si()),
            (r.2, r.3),
            t0 * 1e-7,
        )?;
        let a2 = slope((l.5, l.4), (rho0, p0), (r.5, r.4), rho0 * (2e-7 + 1e-8))?;
        *estimate = [cp, cv, cp / cv, rho0 * a2 / p0, a2.sqrt()];
    }
    let last = estimates[2];
    let mut errors = std::array::from_fn::<_, 5, _>(|i| relative(estimates[1][i], last[i]));
    if errors.iter().any(|&d| !d.is_finite() || d > 1e-4) {
        return Err(undefined(format!("step-halving disagreement: {errors:?}")));
    }
    let numbers = if equilibrium {
        last
    } else {
        let cp = allowed.iter().try_fold(0.0, |sum, r| {
            let n = gas.species_amounts[&r.id].si();
            Ok::<_, Error>(sum + n * evaluate_nasa7(r, t0, None)?.cp_molar / state.mass.si())
        })?;
        let r = crate::GAS_CONSTANT_SI / state.bulk_molecular_weight.si();
        let cv = cp - r;
        let gamma = cp / cv;
        let exact = [cp, cv, gamma, gamma, (gamma * r * t0).sqrt()];
        for i in 0..5 {
            let difference = relative(exact[i], last[i]);
            if exact[i] <= 0.0 || !difference.is_finite() || difference > 1e-4 {
                return Err(undefined(format!(
                    "frozen analytic check field {i}: {difference:e}"
                )));
            }
            errors[i] = errors[i].max(difference);
        }
        exact
    };
    let [cp, cv, cp_cv, gamma_s, a] = std::array::from_fn(|i| Value::Available {
        number: numbers[i],
        unit: ["J/(kg K)", "J/(kg K)", "1", "1", "m/s"][i].into(),
        method: if equilibrium {
            "Audited equilibrium step halving"
        } else {
            "Frozen analytic, checked by step halving"
        }
        .into(),
        error_estimate: Some(errors[i]),
    });
    Ok(ResponseSet {
        cp,
        cv,
        cp_cv,
        gamma_s,
        a,
    })
}
