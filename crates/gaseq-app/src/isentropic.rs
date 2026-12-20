//! Certified single-gas isentropes with a rank-deficient ideal-gas dual check.
use gaseq_domain::{
    audit::{AuditContext, PhaseDensities, audit_state, audit_target},
    feasibility::{Feasibility, atom_column, inventory_vector, phase_one_exact, reachable_columns},
    rational::BigRational as Q,
    solver::{RootOptions, SolvedProblem, bounded_brent, solve_problem},
    thermo::evaluate_nasa7,
    *,
};
use std::{collections::BTreeMap, time::Instant};

const ACTIVE: f64 = 1e-10;
const MU_LIMIT: f64 = 1e-6;

fn unstable(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::UnstablePhase, message)
}

pub(super) fn remaining_time<'a>(
    spec: &ProblemSpec,
    control: &'a SolveControl<'a>,
    start: Instant,
) -> Result<SolveControl<'a>, Error> {
    reduced_control(spec, control, start, 4)
}

fn reduced_control<'a>(
    spec: &ProblemSpec,
    control: &'a SolveControl<'a>,
    start: Instant,
    cost: u32,
) -> Result<SolveControl<'a>, Error> {
    if (control.cancelled)() {
        return Err(Error::new(ErrorKind::Cancelled, "cancelled isentrope"));
    }
    let budget = spec
        .budget
        .max_evaluations
        .min(control.budget.max_evaluations);
    let milliseconds = [
        spec.budget.max_milliseconds,
        control.budget.max_milliseconds,
    ]
    .into_iter()
    .filter(|&t| t > 0)
    .min()
    .unwrap_or(0);
    if budget <= cost
        || (milliseconds != 0 && start.elapsed().as_millis() >= u128::from(milliseconds))
    {
        return Err(Error::new(
            ErrorKind::ResourceLimit,
            "isentropic audit budget exhausted",
        ));
    }
    Ok(SolveControl {
        budget: Budget {
            max_evaluations: budget - cost,
            max_milliseconds: if milliseconds == 0 {
                0
            } else {
                milliseconds.saturating_sub(start.elapsed().as_millis() as u64)
            },
        },
        cancelled: control.cancelled,
    })
}

pub(super) fn eligible(spec: &ProblemSpec, backend: &dyn ThermoBackend) -> bool {
    matches!(spec.chemistry, Chemistry::Equilibrium)
        && matches!(&spec.target, Target::Sp(..) | Target::Sv(..))
        && matches!(spec.products.selection, Selection::All)
        && spec.products.eos == Eos::IdealGas
        && spec.products.transport_policy == TransportPolicy::Disabled
        && spec.products.condensed_candidates.is_empty()
        && backend.verified_native_pair(&spec.target)
        && spec.feed.phases.len() == 1
}

pub(super) fn solve(
    catalog: &Catalog,
    spec: &ProblemSpec,
    backend: &mut dyn ThermoBackend,
    control: &SolveControl<'_>,
) -> Result<SolvedProblem, Error> {
    let start = Instant::now();
    let mut feed_check = spec.clone();
    feed_check.chemistry = Chemistry::Frozen("isentropic feed audit".into());
    feed_check.target = Target::Tp(spec.feed.temperature, spec.feed.pressure);
    let first = solve_problem(catalog, &feed_check, backend, control)?;
    let initial = &first.initial.state;
    let unit_amount = |n: f64| Q::from_f64(n).map_err(|_| unstable("invalid original mole amount"));
    let selected = catalog
        .species
        .iter()
        .filter(|r| r.phase == spec.products.gas_phase)
        .collect::<Vec<_>>();
    let columns = selected.iter().map(|r| atom_column(r)).collect::<Vec<_>>();
    let mut exact: [Q; 7] = std::array::from_fn(|_| Q::from(0));
    let feed = &spec.feed.phases[0].amounts;
    for (r, a) in selected.iter().zip(&columns) {
        if let Some(n) = feed.get(&r.id) {
            let n = unit_amount(n.si())?;
            for (sum, &k) in exact.iter_mut().zip(a) {
                *sum = &*sum + &(&n * &Q::from(i64::from(k)));
            }
        }
    }
    let Feasibility::Feasible(witness) = phase_one_exact(&columns, &exact)? else {
        return Err(Error::new(
            ErrorKind::Infeasible,
            "all-species isentrope has no feasible gas witness",
        ));
    };
    let allowed = reachable_columns(&columns, &exact, &witness)?
        .into_iter()
        .map(|i| selected[i])
        .collect::<Vec<_>>();
    let products = ProductSet {
        selection: Selection::Only(allowed.iter().map(|r| r.id.clone()).collect()),
        ..spec.products.clone()
    };
    let target = match (&spec.target, &spec.origin_of_targets) {
        (Target::Sp(_, p), TargetOrigin::Feed) => Target::Sp(initial.entropy, *p),
        (Target::Sv(_, v), TargetOrigin::Feed) => Target::Sv(initial.entropy, *v),
        _ => spec.target.clone(),
    };
    backend.prepare(&products, &initial.element_kmol)?;
    let preset = backend.solve_pair(
        &target,
        initial,
        &Chemistry::Frozen("isentropic native preset".into()),
        &reduced_control(spec, control, start, 2)?,
    )?;
    let densities = PhaseDensities::new();
    let context = AuditContext {
        expected_inventory: inventory_vector(&initial.element_kmol),
        expected_mass_kg: initial.mass.si(),
        allowed: &allowed,
        gas_phase: &spec.products.gas_phase,
        condensed_densities: &densities,
        target: &target,
        frozen: None,
        equilibrium: true,
    };
    let preset = audit_state(
        preset,
        &AuditContext {
            frozen: Some(initial),
            equilibrium: false,
            ..context
        },
    )?
    .state;
    backend.prepare(&products, &initial.element_kmol)?;
    let candidate = backend.solve_pair(
        &target,
        &preset,
        &spec.chemistry,
        &reduced_control(spec, control, start, 3)?,
    )?;
    audit_target(&candidate, &target)?;
    let mut result = match audit_state(candidate.clone(), &context) {
        Ok(checked) => checked,
        Err(error)
            if matches!(
                error.kind,
                ErrorKind::NonConverged | ErrorKind::UnstablePhase
            ) =>
        {
            let candidate = audit_state(
                candidate,
                &AuditContext {
                    equilibrium: false,
                    ..context
                },
            )?
            .state;
            complete_dual(backend, candidate, &context, &exact)?
        }
        Err(error) => return Err(error),
    };
    reduced_control(spec, control, start, 4)?;
    result
        .attempts
        .push("exact reachability, independently audited frozen preset and VCS isentrope".into());
    Ok(SolvedProblem {
        initial: first.initial,
        final_state: result,
        normalization: first.normalization,
    })
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

struct Species {
    id: String,
    a: Vec<f64>,
    mu_std: f64,
    x: f64,
}

fn complete_dual(
    backend: &mut dyn ThermoBackend,
    candidate: MixtureState,
    context: &AuditContext<'_>,
    exact: &[Q; 7],
) -> Result<CheckedState, Error> {
    let [gas] = candidate.phases.as_slice() else {
        return Err(unstable("degenerate gas dual requires one phase"));
    };
    let t = candidate.temperature.si();
    let p = candidate.pressure.si();
    let rows = exact
        .iter()
        .enumerate()
        .filter(|(_, q)| !q.is_zero())
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let species = context
        .allowed
        .iter()
        .map(|r| {
            let column = atom_column(r);
            let a = rows.iter().map(|&i| f64::from(column[i])).collect();
            let mu_std = evaluate_nasa7(r, t, None)?.g_molar_std / (GAS_CONSTANT_SI * t)
                + (p / r.reference_pressure.si()).ln();
            Ok(Species {
                id: r.id.clone(),
                a,
                mu_std,
                x: gas.mole_fractions.get(&r.id).copied().unwrap_or(0.0),
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let dim = rows.len();
    let mut matrix = species
        .iter()
        .filter(|s| s.x >= ACTIVE)
        .map(|s| {
            let mut row = s.a.clone();
            row.push(s.mu_std + s.x.ln());
            row
        })
        .collect::<Vec<_>>();
    let mut pivots = Vec::new();
    for col in 0..dim {
        let rank = pivots.len();
        let Some(best) = (rank..matrix.len())
            .max_by(|&i, &j| matrix[i][col].abs().total_cmp(&matrix[j][col].abs()))
        else {
            break;
        };
        let divisor = matrix[best][col];
        if divisor.abs() <= 1e-12 {
            continue;
        }
        matrix.swap(rank, best);
        for v in &mut matrix[rank] {
            *v /= divisor;
        }
        let pivot = matrix[rank].clone();
        for (i, row) in matrix.iter_mut().enumerate() {
            if i != rank {
                let scale = row[col];
                for (x, b) in row.iter_mut().zip(&pivot) {
                    *x -= scale * b;
                }
            }
        }
        pivots.push(col);
    }
    if pivots.len() + 1 != dim
        || matrix
            .iter()
            .skip(pivots.len())
            .any(|r| r[dim].abs() > MU_LIMIT)
    {
        return Err(unstable(
            "cannot certify a one-dimensional inactive gas direction",
        ));
    }
    let free = (0..dim)
        .find(|i| !pivots.contains(i))
        .ok_or_else(|| unstable("no free element potential"))?;
    let mut lambda = vec![0.0; dim];
    let mut direction = vec![0.0; dim];
    direction[free] = 1.0;
    for (i, col) in pivots.into_iter().enumerate() {
        lambda[col] = matrix[i][dim];
        direction[col] = -matrix[i][free];
    }
    let coefficients = species
        .iter()
        .map(|s| (dot(&s.a, &direction), dot(&s.a, &lambda) - s.mu_std))
        .collect::<Vec<_>>();
    let projected = rows
        .iter()
        .zip(&direction)
        .try_fold(Q::from(0), |total, (&i, &d)| {
            // Recheck the null direction against the exact original feed inventory.
            let coefficient =
                Q::from_f64(d).map_err(|_| unstable("non-finite inactive direction"))?;
            Ok::<_, Error>(&total + &(&exact[i] * &coefficient))
        })?
        .to_f64()
        / gas.amount.si();
    let positive_and_negative = |z| {
        let mut terms = Vec::new();
        for &(charge, base) in &coefficients {
            if charge.abs() > 1e-12 {
                terms.push((
                    charge.is_sign_positive(),
                    charge.abs().ln() + base + charge * z,
                ));
            }
        }
        if projected != 0.0 {
            terms.push((projected < 0.0, projected.abs().ln()));
        }
        let scale = terms
            .iter()
            .map(|(_, v)| *v)
            .fold(f64::NEG_INFINITY, f64::max);
        terms
            .into_iter()
            .map(|(positive, v)| {
                if positive {
                    (v - scale).exp()
                } else {
                    -(v - scale).exp()
                }
            })
            .sum::<f64>()
    };
    let z = bounded_brent(
        &[(-1024.0, 1024.0)],
        RootOptions {
            x_relative: 1e-14,
            residual: 1e-12,
        },
        |z| Ok(positive_and_negative(z)),
    )?;
    let mut amounts = BTreeMap::new();
    for (s, (charge, base)) in species.iter().zip(coefficients) {
        let lx = base + charge * z;
        let predicted = lx.exp();
        if s.x >= ACTIVE {
            if (s.x.ln() - lx).abs() > MU_LIMIT {
                return Err(unstable(format!(
                    "{} violates active chemical potential gate",
                    s.id
                )));
            }
        } else if predicted >= ACTIVE {
            return Err(unstable(format!(
                "{} is active on the completed gas dual",
                s.id
            )));
        }
        amounts.insert(s.id.clone(), Amount::new(predicted * gas.amount.si())?);
    }
    let mut corrected = backend.evaluate(&FeedState {
        temperature: candidate.temperature,
        pressure: candidate.pressure,
        phases: vec![FeedPhase {
            phase_id: gas.id.clone(),
            amounts,
        }],
        streams: vec![],
        initial_velocity: None,
    })?;
    let mut max_mu_residual: f64 = 0.0;
    for s in &species {
        let x = corrected.phases[0]
            .mole_fractions
            .get(&s.id)
            .copied()
            .unwrap_or(0.0);
        let predicted_log_x = dot(&s.a, &lambda) + dot(&s.a, &direction) * z - s.mu_std;
        if x > 0.0 {
            max_mu_residual = max_mu_residual.max((x.ln() - predicted_log_x).abs());
        } else if predicted_log_x.exp() >= ACTIVE {
            return Err(unstable(format!(
                "{} missing from completed gas dual",
                s.id
            )));
        }
    }
    if max_mu_residual > MU_LIMIT {
        return Err(unstable("completed gas dual residual exceeds tolerance"));
    }
    if let Target::Sv(_, v) = context.target {
        if (corrected.specific_volume.si() / v.si() - 1.0).abs() > 1e-9 {
            return Err(unstable("completed gas dual changes volume"));
        }
    }
    corrected.provenance = candidate.provenance;
    let mut checked = audit_state(
        corrected,
        &AuditContext {
            equilibrium: false,
            ..*context
        },
    )?;
    checked.stability = Stability::Stable;
    checked.checks.push(format!(
        "one-dimensional gas element-potential completion using projected inventory and trace balance; max |delta mu/RT|={max_mu_residual:e}"
    ));
    Ok(checked)
}
