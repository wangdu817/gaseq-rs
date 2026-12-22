//! Bounded temperature roots and audited orchestration for TP, HP, UV, SP and SV.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use crate::audit::{AuditContext, PhaseDensities, audit_state, audit_target};
use crate::feasibility::{
    Feasibility, atom_column, normalize_inventory, phase_one_controlled, reachable_support,
};
use crate::phi::validated_feed_amounts;
use crate::rational::BigRational as Q;
use crate::thermo::{species_range, temperature_domain};
use crate::*;

const ROOT_ITERATIONS: usize = 100;

fn failure(kind: ErrorKind, message: impl Into<String>) -> Error {
    Error::new(kind, message)
}

#[derive(Clone, Copy, Debug)]
pub struct RootOptions {
    pub x_relative: f64,
    pub residual: f64,
}

fn opposite(a: f64, b: f64) -> bool {
    a != 0.0 && b != 0.0 && a.is_sign_positive() != b.is_sign_positive()
}

/// Safeguarded Brent鈥揇ekker interpolation. The residual gate also applies at the bracket limit.
fn brent(
    mut a: f64,
    mut b: f64,
    mut fa: f64,
    mut fb: f64,
    options: RootOptions,
    evaluate: &mut impl FnMut(f64) -> Result<f64, Error>,
) -> Result<f64, Error> {
    if fa.abs() < fb.abs() {
        (a, b, fa, fb) = (b, a, fb, fa);
    }
    let (mut c, mut fc) = (a, fa);
    let mut d = c;
    let mut bisected = true;
    for _ in 0..ROOT_ITERATIONS {
        if fb.abs() <= options.residual {
            return Ok(b);
        }
        let tolerance = options.x_relative * b.abs().max(1.0);
        if (b - a).abs() <= tolerance {
            break;
        }
        let mut trial = if fa != fc && fb != fc {
            a * fb * fc / ((fa - fb) * (fa - fc))
                + b * fa * fc / ((fb - fa) * (fb - fc))
                + c * fa * fb / ((fc - fa) * (fc - fb))
        } else {
            b - fb * (b - a) / (fb - fa)
        };
        let bound = (3.0 * a + b) / 4.0;
        let previous = if bisected {
            (b - c).abs()
        } else {
            (c - d).abs()
        };
        bisected = !trial.is_finite()
            || trial <= bound.min(b)
            || trial >= bound.max(b)
            || (trial - b).abs() >= previous / 2.0
            || previous < tolerance;
        if bisected {
            trial = a + (b - a) / 2.0;
        }
        let value = evaluate(trial)?;
        if !value.is_finite() {
            return Err(failure(ErrorKind::NonConverged, "non-finite root residual"));
        }
        if value.abs() <= options.residual {
            return Ok(trial);
        }
        (d, c, fc) = (c, b, fb);
        if opposite(fa, value) {
            (b, fb) = (trial, value);
        } else {
            (a, fa) = (trial, value);
        }
        if fa.abs() < fb.abs() {
            (a, b, fa, fb) = (b, a, fb, fa);
        }
    }
    Err(failure(
        ErrorKind::NonConverged,
        format!("Brent residual {fb:e} exceeds tolerance"),
    ))
}

#[derive(Clone)]
struct Signal {
    residual: f64,
    phases: Vec<String>,
}

impl Signal {
    fn state(residual: f64, state: &MixtureState) -> Self {
        let mut phases = state
            .phases
            .iter()
            .filter(|phase| phase.amount.si() / state.amount.si() > 1e-12)
            .map(|phase| phase.id.clone())
            .collect::<Vec<_>>();
        phases.sort();
        Self { residual, phases }
    }
}

type Samples = Vec<Vec<(f64, Option<Signal>)>>;

/// Scan continuous intervals independently and refine a bracket only within one interval.
pub fn bounded_brent(
    segments: &[(f64, f64)],
    options: RootOptions,
    mut evaluate: impl FnMut(f64) -> Result<f64, Error>,
) -> Result<f64, Error> {
    scan_roots(segments, options, false, &mut |x| {
        Ok(Signal {
            residual: evaluate(x)?,
            phases: Vec::new(),
        })
    })
}

fn scan_roots(
    segments: &[(f64, f64)],
    options: RootOptions,
    require_increasing: bool,
    evaluate: &mut impl FnMut(f64) -> Result<Signal, Error>,
) -> Result<f64, Error> {
    if segments.is_empty()
        || !options.x_relative.is_finite()
        || options.x_relative <= 0.0
        || !options.residual.is_finite()
        || options.residual < 0.0
        || segments
            .iter()
            .any(|&(lo, hi)| !lo.is_finite() || !hi.is_finite() || lo > hi)
        || segments.windows(2).any(|pair| pair[0].1 > pair[1].0)
    {
        return Err(failure(
            ErrorKind::InvalidInput,
            "invalid Brent interval or tolerance",
        ));
    }
    let mut samples: Samples = segments
        .iter()
        .map(|&(lower, upper)| {
            (0..=32)
                .map(|i| {
                    (
                        if i == 32 {
                            upper
                        } else {
                            lower + (upper - lower) * (f64::from(i) / 32.0)
                        },
                        None,
                    )
                })
                .collect()
        })
        .collect();
    for pass in 0..=1 {
        if pass == 1 {
            for series in &mut samples {
                let mut refined = Vec::with_capacity(257);
                for pair in series.windows(2) {
                    refined.push(pair[0].clone());
                    for index in 1..8 {
                        refined.push((
                            pair[0].0 + (pair[1].0 - pair[0].0) * f64::from(index) / 8.0,
                            None,
                        ));
                    }
                }
                refined.push(series.last().unwrap().clone());
                *series = refined;
            }
        }
        let mut gaps = false;
        for series in &mut samples {
            let mut prior: Option<(f64, Option<Signal>)> = None;
            for (x, value) in series {
                if let Some((_, cached)) = prior.as_ref().filter(|pair| pair.0 == *x) {
                    *value = cached.clone();
                } else if value.is_none() {
                    match evaluate(*x) {
                        Ok(signal) if signal.residual.is_finite() => *value = Some(signal),
                        Ok(_) => {}
                        Err(error)
                            if matches!(
                                error.kind,
                                ErrorKind::OutOfRange
                                    | ErrorKind::NonConverged
                                    | ErrorKind::UnstablePhase
                                    | ErrorKind::PhaseBoundary
                            ) => {}
                        Err(error) => return Err(error),
                    }
                }
                prior = Some((*x, value.clone()));
                gaps |= value.is_none();
            }
        }
        let mut candidates = Vec::new();
        let mut increases = false;
        let mut decreases = false;
        let mut previous_endpoint = None;
        let mut discontinuity_crosses = false;
        let mut phase_crosses = false;
        let mut phase_changes = false;
        let mut unstable_slope = false;
        for series in &samples {
            let mut latest: Option<(f64, &Signal)> = None;
            let mut near_root: Option<(f64, &Signal)> = None;
            if let (Some(left), Some(right)) = (previous_endpoint, series[0].1.as_ref()) {
                discontinuity_crosses |= opposite(left, right.residual);
            }
            previous_endpoint = series
                .last()
                .unwrap()
                .1
                .as_ref()
                .map(|signal| signal.residual);
            for (x, signal) in series {
                let x = *x;
                let Some(signal) = signal.as_ref() else {
                    if let Some((root, at)) = near_root.take() {
                        candidates.push((root, root, at, at));
                    }
                    latest = None;
                    continue;
                };
                let residual = signal.residual;
                if let Some((previous_x, previous)) = latest {
                    let (previous_y, same_phase) =
                        (previous.residual, previous.phases == signal.phases);
                    phase_changes |= !same_phase;
                    increases |= residual > previous_y;
                    decreases |= residual < previous_y;
                    let rounding =
                        16.0 * f64::EPSILON * previous_y.abs().max(residual.abs()).max(1.0);
                    unstable_slope |=
                        require_increasing && same_phase && previous_y - residual > rounding;
                    if opposite(previous_y, residual)
                        && previous_y.abs() > options.residual
                        && residual.abs() > options.residual
                    {
                        if same_phase {
                            candidates.push((previous_x, x, previous, signal));
                        } else {
                            phase_crosses = true;
                        }
                    }
                }
                latest = Some((x, signal));
                if residual.abs() <= options.residual {
                    if near_root
                        .is_none_or(|(_, previous)| residual.abs() < previous.residual.abs())
                    {
                        near_root = Some((x, signal));
                    }
                } else if let Some((root, at)) = near_root.take() {
                    candidates.push((root, root, at, at));
                }
            }
            if let Some((root, at)) = near_root {
                candidates.push((root, root, at, at));
            }
        }
        let potentially_multiple =
            (increases && decreases) || discontinuity_crosses || gaps || phase_changes;
        if pass == 0 && (potentially_multiple || candidates.is_empty()) {
            continue;
        }
        if unstable_slope {
            return Err(failure(
                ErrorKind::NonConverged,
                "temperature samples do not establish positive heat capacity on one branch",
            ));
        }
        let mut roots = Vec::<f64>::new();
        let mut failed_bracket = false;
        for (a, b, left, right) in candidates {
            let result = if a == b {
                Ok(a)
            } else {
                brent(a, b, left.residual, right.residual, options, &mut |x| {
                    let signal = evaluate(x)?;
                    if signal.phases != left.phases {
                        return Err(failure(
                            ErrorKind::PhaseBoundary,
                            "phase set changed inside Brent bracket",
                        ));
                    }
                    Ok(signal.residual)
                })
            };
            match result {
                Ok(root) => {
                    if roots.iter().all(|&existing| {
                        (existing - root).abs() > options.x_relative * root.abs().max(1.0)
                    }) {
                        roots.push(root);
                    }
                }
                Err(error)
                    if matches!(
                        error.kind,
                        ErrorKind::NonConverged
                            | ErrorKind::OutOfRange
                            | ErrorKind::UnstablePhase
                            | ErrorKind::PhaseBoundary
                    ) =>
                {
                    failed_bracket = true
                }
                Err(error) => return Err(error),
            }
        }
        if roots.len() > 1 {
            return Err(failure(
                ErrorKind::NonUnique,
                "multiple scalar roots in valid intervals",
            ));
        }
        if phase_crosses {
            return Err(failure(
                ErrorKind::PhaseBoundary,
                "unresolved root across active phase sets",
            ));
        }
        if gaps || failed_bracket || discontinuity_crosses {
            return Err(failure(
                ErrorKind::NonConverged,
                "unresolved inner evaluations or a discontinuous bracket",
            ));
        }
        if let Some(root) = roots.pop() {
            return Ok(root);
        }
        if !(increases && decreases) && !phase_changes {
            return Err(failure(
                ErrorKind::OutOfRange,
                "target is outside the continuous monotone sampled range",
            ));
        }
        return Err(failure(
            ErrorKind::NonConverged,
            "no scalar root or resolvable branch",
        ));
    }
    unreachable!()
}

struct BudgetGuard<'a, 'b> {
    start: Instant,
    used: u32,
    diagnostics: Vec<String>,
    limit: Budget,
    control: &'a SolveControl<'b>,
}

impl BudgetGuard<'_, '_> {
    fn check(&self) -> Result<(), Error> {
        if (self.control.cancelled)() {
            return Err(failure(ErrorKind::Cancelled, "solve cancelled"));
        }
        if self.limit.max_milliseconds > 0
            && self.start.elapsed().as_millis() >= u128::from(self.limit.max_milliseconds)
        {
            return Err(failure(
                ErrorKind::ResourceLimit,
                "solve time budget exhausted",
            ));
        }
        Ok(())
    }

    fn next(&mut self) -> Result<SolveControl<'_>, Error> {
        self.check()?;
        if self.used >= self.limit.max_evaluations {
            return Err(failure(
                ErrorKind::ResourceLimit,
                "evaluation budget exhausted",
            ));
        }
        self.used += 1;
        let milliseconds = if self.limit.max_milliseconds == 0 {
            0
        } else {
            self.limit
                .max_milliseconds
                .saturating_sub(self.start.elapsed().as_millis() as u64)
                .max(1)
        };
        Ok(SolveControl {
            budget: Budget {
                max_evaluations: self.limit.max_evaluations - self.used + 1,
                max_milliseconds: milliseconds,
            },
            cancelled: self.control.cancelled,
        })
    }
}

#[derive(Clone, Debug)]
pub struct SolvedProblem {
    pub initial: CheckedState,
    pub final_state: CheckedState,
    pub normalization: crate::feasibility::NormalizedInventory,
}

fn resolve_target(spec: &ProblemSpec, initial: &MixtureState) -> Target {
    if !matches!(spec.origin_of_targets, TargetOrigin::Feed) {
        return spec.target.clone();
    }
    match spec.target {
        Target::Hp(_, p) => Target::Hp(initial.enthalpy, p),
        Target::Uv(_, v) => Target::Uv(initial.internal_energy, v),
        Target::Sp(_, p) => Target::Sp(initial.entropy, p),
        Target::Sv(_, v) => Target::Sv(initial.entropy, v),
        _ => spec.target.clone(),
    }
}

pub fn solve_problem(
    catalog: &Catalog,
    spec: &ProblemSpec,
    backend: &mut dyn ThermoBackend,
    control: &SolveControl<'_>,
) -> Result<SolvedProblem, Error> {
    solve_problem_with_densities(catalog, spec, &PhaseDensities::new(), backend, control)
}

pub fn solve_problem_with_densities(
    catalog: &Catalog,
    spec: &ProblemSpec,
    densities: &PhaseDensities,
    backend: &mut dyn ThermoBackend,
    control: &SolveControl<'_>,
) -> Result<SolvedProblem, Error> {
    let mut guard = BudgetGuard {
        start: Instant::now(),
        used: 0,
        diagnostics: Vec::new(),
        limit: Budget {
            max_evaluations: spec
                .budget
                .max_evaluations
                .min(control.budget.max_evaluations),
            max_milliseconds: [
                spec.budget.max_milliseconds,
                control.budget.max_milliseconds,
            ]
            .into_iter()
            .filter(|&x| x > 0)
            .min()
            .unwrap_or(0),
        },
        control,
    };
    guard.check()?;
    if catalog.hash != spec.catalog_hash {
        return Err(failure(
            ErrorKind::DataMismatch,
            "problem/catalog hash differs",
        ));
    }
    if spec.feed.temperature.si() <= 0.0 || spec.feed.pressure.si() <= 0.0 {
        return Err(failure(ErrorKind::InvalidInput, "invalid feed T/P"));
    }
    if spec.products.eos != Eos::IdealGas || catalog.eos != Eos::IdealGas {
        return Err(failure(
            ErrorKind::Unsupported,
            "domain orchestration requires an ideal gas phase",
        ));
    }
    validate_target(&spec.target)?;
    let feed = validated_feed_amounts(catalog, &spec.feed)?;
    let feed_species = feed
        .values()
        .filter(|(_, n)| !n.is_zero())
        .map(|(species, _)| *species)
        .collect::<Vec<_>>();
    temperature_domain(feed_species.iter().copied())?.check(spec.feed.temperature.si())?;
    let mut exact_stock: [Q; 7] = std::array::from_fn(|_| Q::from(0));
    let mut mass = 0.0;
    for (species, n) in feed.values() {
        for (total, atoms) in exact_stock.iter_mut().zip(atom_column(species)) {
            *total = &*total + &(n * &Q::from(i64::from(atoms)));
        }
        mass += n.to_f64() * species.molecular_weight.si();
    }
    let normalization = normalize_inventory(exact_stock.clone().map(|q| q.to_f64()), mass)?;
    let mass_exact =
        Q::from_f64(mass).map_err(|_| failure(ErrorKind::InvalidInput, "invalid feed mass"))?;
    let exact_per_kg = exact_stock.map(|q| &q / &mass_exact);
    guard.next()?;
    let candidate = backend.evaluate(&spec.feed)?;
    guard.check()?;
    for ((phase, id), amount) in candidate.phases.iter().flat_map(|phase| {
        phase
            .species_amounts
            .iter()
            .map(|(id, n)| ((&phase.id, id), n))
    }) {
        if amount.si() > 0.0 {
            let entry = feed
                .get(id.as_str())
                .filter(|(record, _)| &record.phase == phase);
            if entry.is_none_or(|(_, n)| (amount.si() - n.to_f64()).abs() > 1e-12 * n.to_f64()) {
                return Err(failure(
                    ErrorKind::DataMismatch,
                    format!("initial composition differs for {id}"),
                ));
            }
        }
    }
    for (record, n) in feed.values().filter(|(_, n)| !n.is_zero()) {
        let observed = candidate
            .phases
            .iter()
            .find(|phase| phase.id == record.phase)
            .and_then(|phase| phase.species_amounts.get(&record.id))
            .map_or(0.0, |n| n.si());
        if (observed - n.to_f64()).abs() > 1e-12 * n.to_f64() {
            return Err(failure(
                ErrorKind::DataMismatch,
                format!("initial state loses {}", record.id),
            ));
        }
    }
    let initial = audit_state(
        candidate,
        &AuditContext {
            expected_inventory: normalization.original,
            expected_mass_kg: mass,
            allowed: &feed_species,
            gas_phase: &spec.products.gas_phase,
            condensed_densities: densities,
            target: &Target::Tp(spec.feed.temperature, spec.feed.pressure),
            frozen: None,
            equilibrium: false,
        },
    )?;
    let target = resolve_target(spec, &initial.state);
    let selected = select_products(catalog, &spec.products)?;
    let frozen = match &spec.chemistry {
        Chemistry::Frozen(snapshot) => {
            if snapshot.is_empty()
                || feed_species
                    .iter()
                    .any(|species| !selected.contains_by_identity(species))
            {
                return Err(failure(
                    ErrorKind::InvalidInput,
                    "frozen snapshot or selected species mismatch",
                ));
            }
            Some(&initial.state)
        }
        Chemistry::Equilibrium => None,
    };
    let mut attempts = Vec::new();
    let mut seed = initial.state.clone();
    let reachable = if frozen.is_some() {
        feed_species
    } else {
        let columns = selected
            .iter()
            .map(|species| atom_column(species))
            .collect::<Vec<_>>();
        let check = || guard.check();
        let witness = match phase_one_controlled(&columns, &exact_per_kg, &check)? {
            Feasibility::Feasible(witness) => witness,
            Feasibility::Infeasible(proof) => {
                return Err(failure(
                    ErrorKind::Infeasible,
                    format!(
                        "{}: y={:?}; A^T y={:?}; b^T y={}",
                        proof.provenance,
                        proof.y.iter().map(ToString::to_string).collect::<Vec<_>>(),
                        proof
                            .column_residuals
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>(),
                        proof.inventory_dot
                    ),
                ));
            }
        };
        guard.check()?;
        let gas_columns = selected
            .iter()
            .enumerate()
            .filter_map(|(index, record)| {
                (record.phase == spec.products.gas_phase).then_some(index)
            })
            .collect::<Vec<_>>();
        let support = reachable_support(&columns, &exact_per_kg, &witness, &gas_columns, &check)?;
        let indices = support.columns;
        let start_amounts = if gas_columns
            .iter()
            .any(|&j| !witness.exact_amounts[j].is_zero())
        {
            &witness.exact_amounts
        } else {
            attempts.push(
                "recovered positive gas support by combining exact feasible witnesses".into(),
            );
            &support.enriched
        };
        let reachable: Vec<_> = indices.iter().map(|&index| selected[index]).collect();
        let domain = temperature_domain(reachable.iter().copied())?;
        if !reachable
            .iter()
            .any(|species| species.phase == spec.products.gas_phase)
        {
            return Err(failure(
                ErrorKind::Unsupported,
                "inventory supports no gas phase",
            ));
        }
        if feed_species
            .iter()
            .any(|species| !reachable.contains_by_identity(species))
            || domain.check(seed.temperature.si()).is_err()
        {
            let mut phases = BTreeMap::<String, SpeciesAmounts>::new();
            for &index in &indices {
                let record = selected[index];
                let amount = &start_amounts[index] * &mass_exact;
                phases
                    .entry(record.phase.clone())
                    .or_default()
                    .insert(record.id.clone(), Amount::new(amount.to_f64())?);
            }
            let seed_feed = FeedState {
                temperature: Temperature::new(
                    seed.temperature.si().clamp(domain.lower, domain.upper),
                )?,
                pressure: seed.pressure,
                phases: phases
                    .into_iter()
                    .filter(|(_, amounts)| amounts.values().any(|n| n.si() > 0.0))
                    .map(|(phase_id, amounts)| FeedPhase { phase_id, amounts })
                    .collect(),
                streams: Vec::new(),
                initial_velocity: None,
            };
            guard.next()?;
            seed = backend.evaluate(&seed_feed)?;
            guard.check()?;
            seed = audit_state(
                seed,
                &AuditContext {
                    expected_inventory: normalization.original,
                    expected_mass_kg: mass,
                    allowed: &reachable,
                    gas_phase: &spec.products.gas_phase,
                    condensed_densities: densities,
                    target: &Target::Tp(seed_feed.temperature, seed_feed.pressure),
                    frozen: None,
                    equilibrium: false,
                },
            )?
            .state;
        }
        attempts.push(format!("Phase I: {}", witness.provenance));
        reachable
    };
    let domain = temperature_domain(reachable.iter().copied())?;
    let selected_gas = reachable
        .iter()
        .filter(|record| record.phase == spec.products.gas_phase)
        .map(|record| record.id.clone())
        .collect::<Vec<_>>();
    let restricted = ProductSet {
        selection: Selection::Only(selected_gas),
        condensed_candidates: reachable
            .iter()
            .filter(|species| species.phase != spec.products.gas_phase)
            .map(|species| species.phase.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        ..spec.products.clone()
    };
    let inventory = seed.element_kmol.clone();
    let context = AuditContext {
        expected_inventory: normalization.original,
        expected_mass_kg: mass,
        allowed: &reachable,
        gas_phase: &spec.products.gas_phase,
        condensed_densities: densities,
        target: &target,
        frozen,
        equilibrium: frozen.is_none(),
    };
    if frozen.is_none()
        && matches!(target, Target::Hp(..))
        && backend.native_graphite_hp()
        && matches!(restricted.condensed_candidates.as_slice(), [phase] if matches!(
            reachable.iter().filter(|species| species.phase == *phase).collect::<Vec<_>>().as_slice(),
            [species] if species.id == "C(gr)" && species.atoms.len() == 1
                && species.atoms.get(&crate::Element::C) == Some(&1)
        ))
        && native_target_eligible(&target, &initial.state)
    {
        let result = (|| {
            backend.prepare(&restricted, &inventory)?;
            let state = backend.solve_pair(&target, &seed, &spec.chemistry, &guard.next()?)?;
            guard.check()?;
            audit_state(state, &context)
        })();
        match result {
            Ok(mut state) => {
                state
                    .attempts
                    .push("native graphite HP independently audited".into());
                return Ok(SolvedProblem {
                    initial,
                    final_state: state,
                    normalization,
                });
            }
            Err(error) if fallback_error(&error) => {
                attempts.push(format!("native graphite HP discarded: {error}"));
            }
            Err(error) => return Err(error),
        }
    }
    // Opt-in is required because legacy state-pair capability lists do not attest native qualification.
    if frozen.is_none()
        && restricted.condensed_candidates.is_empty()
        && initial.state.phases.len() == 1
        && feed
            .values()
            .filter(|(_, n)| !n.is_zero())
            .all(|(species, _)| reachable.contains_by_identity(species))
        && backend.verified_native_pair(&target)
        && native_target_eligible(&target, &initial.state)
    {
        let native = (|| {
            guard.check()?;
            backend.prepare(&restricted, &inventory)?;
            // For unchanged HP the initial feed is already a checked frozen
            // preset. At a lower feed temperature, absent product species must
            // not impose their temperature limits on that preset. The native
            // equilibrium state still passes the full product-set audit below.
            let preset = if matches!(target, Target::Hp(..))
                && initial.state.temperature.si() < domain.lower
            {
                initial.state.clone()
            } else {
                let preset = backend.solve_pair(
                    &target,
                    &initial.state,
                    &Chemistry::Frozen("native-preset".into()),
                    &guard.next()?,
                )?;
                audit_state(
                    preset,
                    &AuditContext {
                        frozen: Some(&initial.state),
                        equilibrium: false,
                        ..context
                    },
                )?
                .state
            };
            guard.check()?;
            backend.prepare(&restricted, &inventory)?;
            let state = backend.solve_pair(&target, &preset, &spec.chemistry, &guard.next()?)?;
            guard.check()?;
            audit_state(state, &context)
        })();
        match native {
            Ok(mut result) => {
                attempts.push("native pair independently audited".into());
                result.attempts = attempts;
                return Ok(SolvedProblem {
                    initial,
                    final_state: result,
                    normalization,
                });
            }
            Err(error) if fallback_error(&error) => {
                attempts.push(format!("native pair discarded: {error}"))
            }
            Err(error) => return Err(error),
        }
    }
    let state = match target {
        Target::Tp(t, p) => {
            domain.check(t.si())?;
            sample_tp(
                backend,
                &restricted,
                &inventory,
                &seed,
                &spec.chemistry,
                &mut guard,
                t,
                p,
            )?
        }
        _ => {
            let mut boundaries = vec![domain.lower, domain.upper];
            for species in &reachable {
                let [_, mid, _] = species_range(species)?;
                if mid > domain.lower && mid < domain.upper {
                    boundaries.push(mid);
                }
            }
            boundaries.sort_by(f64::total_cmp);
            boundaries.dedup();
            let mut intervals = Vec::new();
            for (index, pair) in boundaries.windows(2).enumerate() {
                let lower = if index == 0 {
                    pair[0]
                } else {
                    f64::from_bits(pair[0].to_bits() + 1)
                };
                if lower <= pair[1] {
                    intervals.push((lower, pair[1]));
                }
            }
            if intervals.is_empty() {
                intervals.push((domain.lower, domain.upper));
            }
            let (goal, field, abs_tolerance) = scalar_goal(&target)?;
            let (pressure, volume) = target_constraint(&target)?;
            let fixed_tolerance = 1e-10_f64.max(abs_tolerance * 1e-3);
            let mut sample = |temperature: f64| -> Result<MixtureState, Error> {
                let t = Temperature::new(temperature)?;
                let candidate = match (pressure, volume) {
                    (Some(p), _) => sample_tp(
                        backend,
                        &restricted,
                        &inventory,
                        &seed,
                        &spec.chemistry,
                        &mut guard,
                        t,
                        p,
                    )?,
                    (_, Some(v)) => sample_tv(
                        backend,
                        &restricted,
                        &inventory,
                        &seed,
                        &spec.chemistry,
                        &mut guard,
                        t,
                        v,
                        &context,
                    )?,
                    _ => unreachable!(),
                };
                let endpoint = Target::Tp(t, candidate.pressure);
                let checked = audit_state(
                    candidate,
                    &AuditContext {
                        target: &endpoint,
                        ..context
                    },
                )?;
                let response = if frozen.is_some() {
                    &checked.state.responses.frozen
                } else {
                    &checked.state.responses.equilibrium
                };
                let heat_capacity = if volume.is_some() {
                    &response.cv
                } else {
                    &response.cp
                };
                if matches!(heat_capacity,Value::Available{number,..} if !number.is_finite() || *number<=0.0)
                {
                    return Err(failure(
                        ErrorKind::UnstablePhase,
                        "nonpositive heat capacity on root branch",
                    ));
                }
                Ok(checked.state)
            };
            let t = scan_roots(
                &intervals,
                RootOptions {
                    x_relative: 1e-13,
                    residual: fixed_tolerance,
                },
                true,
                &mut |temperature| {
                    let state = sample(temperature)?;
                    Ok(Signal::state(field(&state) - goal, &state))
                },
            )
            .map_err(|error| {
                if error.kind == ErrorKind::OutOfRange {
                    failure(
                        ErrorKind::OutOfRange,
                        format!(
                            "{}; domain [{}, {}] K limited by {} and {}",
                            error.message,
                            domain.lower,
                            domain.upper,
                            domain.lower_species,
                            domain.upper_species
                        ),
                    )
                } else {
                    error
                }
            })?;
            sample(t)?
        }
    };
    guard.check()?;
    let mut final_state = audit_state(state, &context)?;
    attempts.extend(guard.diagnostics);
    attempts.push("bounded TP/TV path independently audited".into());
    final_state.attempts = attempts;
    Ok(SolvedProblem {
        initial,
        final_state,
        normalization,
    })
}

trait IdentityList {
    fn contains_by_identity(&self, other: &CatalogSpecies) -> bool;
}
impl IdentityList for [&CatalogSpecies] {
    fn contains_by_identity(&self, other: &CatalogSpecies) -> bool {
        self.iter().any(|species| std::ptr::eq(*species, other))
    }
}

fn select_products<'a>(
    catalog: &'a Catalog,
    products: &ProductSet,
) -> Result<Vec<&'a CatalogSpecies>, Error> {
    let only = if let Selection::Only(ids) = &products.selection {
        let unique: BTreeSet<_> = ids.iter().collect();
        if unique.is_empty()
            || unique.len() != ids.len()
            || ids.iter().any(|id| {
                !catalog
                    .species
                    .iter()
                    .any(|species| species.phase == products.gas_phase && &species.id == id)
            })
        {
            return Err(failure(
                ErrorKind::InvalidInput,
                "empty, duplicate or unknown product selection",
            ));
        }
        Some(unique)
    } else {
        None
    };
    let condensed: BTreeSet<_> = products.condensed_candidates.iter().collect();
    if condensed.len() != products.condensed_candidates.len()
        || condensed.contains(&products.gas_phase)
        || condensed.iter().any(|&phase| {
            catalog
                .species
                .iter()
                .filter(|species| &species.phase == phase)
                .count()
                != 1
        })
    {
        return Err(failure(
            ErrorKind::InvalidInput,
            "invalid pure condensed phase selection",
        ));
    }
    let result: Vec<_> = catalog
        .species
        .iter()
        .filter(|species| {
            (species.phase == products.gas_phase
                && only.as_ref().is_none_or(|ids| ids.contains(&species.id)))
                || condensed.contains(&species.phase)
        })
        .collect();
    if result.is_empty() {
        return Err(failure(ErrorKind::InvalidInput, "no selected products"));
    }
    Ok(result)
}

fn validate_target(target: &Target) -> Result<(), Error> {
    let positive = match target {
        Target::Tp(t, p) => t.si() > 0.0 && p.si() > 0.0,
        Target::Hp(_, p) | Target::Sp(_, p) => p.si() > 0.0,
        Target::Uv(_, v) | Target::Sv(_, v) => v.si() > 0.0,
        _ => {
            return Err(failure(
                ErrorKind::Unsupported,
                "wave targets require a station solver",
            ));
        }
    };
    if positive {
        Ok(())
    } else {
        Err(failure(
            ErrorKind::InvalidInput,
            "nonpositive T, P or v target",
        ))
    }
}

fn native_target_eligible(target: &Target, initial: &MixtureState) -> bool {
    match *target {
        Target::Tp(..) | Target::Sp(..) | Target::Sv(..) => true,
        Target::Hp(h, p) => h == initial.enthalpy && p == initial.pressure,
        Target::Uv(u, v) => u == initial.internal_energy && v == initial.specific_volume,
        _ => false,
    }
}

fn fallback_error(error: &Error) -> bool {
    matches!(
        error.kind,
        ErrorKind::Unsupported
            | ErrorKind::OutOfRange
            | ErrorKind::NonConverged
            | ErrorKind::UnstablePhase
            | ErrorKind::PhaseBoundary
    )
}

type StateValue = fn(&MixtureState) -> f64;

fn scalar_goal(target: &Target) -> Result<(f64, StateValue, f64), Error> {
    match *target {
        Target::Hp(h, _) => Ok((h.si(), |state| state.enthalpy.si(), 0.1)),
        Target::Uv(u, _) => Ok((u.si(), |state| state.internal_energy.si(), 0.1)),
        Target::Sp(s, _) | Target::Sv(s, _) => Ok((s.si(), |state| state.entropy.si(), 1e-4)),
        _ => Err(failure(
            ErrorKind::Unsupported,
            "target has no scalar thermal constraint",
        )),
    }
}
fn target_constraint(target: &Target) -> Result<(Option<Pressure>, Option<SpecificVolume>), Error> {
    match *target {
        Target::Hp(_, p) | Target::Sp(_, p) => Ok((Some(p), None)),
        Target::Uv(_, v) | Target::Sv(_, v) => Ok((None, Some(v))),
        _ => Err(failure(
            ErrorKind::Unsupported,
            "target has no scalar pressure/volume constraint",
        )),
    }
}

fn sample_tp(
    backend: &mut dyn ThermoBackend,
    products: &ProductSet,
    inventory: &Inventory,
    seed: &MixtureState,
    chemistry: &Chemistry,
    guard: &mut BudgetGuard<'_, '_>,
    t: Temperature,
    p: Pressure,
) -> Result<MixtureState, Error> {
    guard.check()?;
    backend.prepare(products, inventory)?;
    let target = Target::Tp(t, p);
    let verify = |state: MixtureState| {
        audit_target(&state, &target)?;
        Ok(state)
    };
    let first = backend
        .at_tp(t, p, seed, chemistry, &guard.next()?)
        .and_then(verify);
    guard.check()?;
    match first {
        Err(error)
            if matches!(chemistry, Chemistry::Equilibrium)
                && error.kind == ErrorKind::NonConverged =>
        {
            guard.diagnostics.push(format!(
                "discarded TP attempt at {} K, {} Pa: {error}",
                t.si(),
                p.si()
            ));
            match backend.prepare_reestimated(products, inventory) {
                Ok(()) => {
                    let state = backend
                        .at_tp(t, p, seed, chemistry, &guard.next()?)
                        .and_then(verify)?;
                    guard.check()?;
                    Ok(state)
                }
                Err(retry) if retry.kind == ErrorKind::Unsupported => Err(error),
                Err(retry) => Err(retry),
            }
        }
        other => other,
    }
}

fn sample_tv(
    backend: &mut dyn ThermoBackend,
    products: &ProductSet,
    inventory: &Inventory,
    seed: &MixtureState,
    chemistry: &Chemistry,
    guard: &mut BudgetGuard<'_, '_>,
    t: Temperature,
    v: SpecificVolume,
    context: &AuditContext<'_>,
) -> Result<MixtureState, Error> {
    guard.check()?;
    let checked = |state: MixtureState| -> Result<MixtureState, Error> {
        let endpoint = Target::Tp(t, state.pressure);
        Ok(audit_state(
            state,
            &AuditContext {
                target: &endpoint,
                ..*context
            },
        )?
        .state)
    };
    if products.condensed_candidates.is_empty() || backend.verified_multiphase_tv() {
        backend.prepare(products, inventory)?;
        let attempt = backend
            .at_tv(t, v, seed, chemistry, &guard.next()?)
            .and_then(checked)
            .and_then(|state| {
                crate::audit::check_close(
                    state.specific_volume.si(),
                    v.si(),
                    0.0,
                    1e-9,
                    "TV volume",
                )?;
                Ok(state)
            });
        guard.check()?;
        match attempt {
            Ok(state) => return Ok(state),
            Err(error) if fallback_error(&error) => {
                guard
                    .diagnostics
                    .push(format!("discarded TV attempt at {} K: {error}", t.si()));
            }
            Err(error) => return Err(error),
        }
    }
    let mut at_pressure = |log_p: f64| {
        let p = Pressure::new(log_p.exp().clamp(1.0, 1e9))?;
        checked(sample_tp(
            backend, products, inventory, seed, chemistry, guard, t, p,
        )?)
    };
    let pressure_limit = 1e9_f64.ln();
    let pressure_guess = (seed.amount.si() / seed.mass.si() * GAS_CONSTANT_SI * t.si() / v.si())
        .clamp(1.0, 1e9)
        .ln();
    if matches!(chemistry, Chemistry::Frozen(_)) && products.condensed_candidates.is_empty() {
        let state = at_pressure(pressure_guess)?;
        crate::audit::check_close(
            state.specific_volume.si(),
            v.si(),
            0.0,
            1e-9,
            "fixed-composition TP volume",
        )?;
        return Ok(state);
    }
    let mut sampled = BTreeMap::new();
    let mut signal = |log_p: f64| {
        let key = log_p.to_bits();
        if let Some(result) = sampled.get(&key) {
            return Result::<Signal, Error>::Ok(Signal::clone(result));
        }
        let state = at_pressure(log_p)?;
        let result = Signal::state(state.specific_volume.si() - v.si(), &state);
        sampled.insert(key, result.clone());
        Ok(result)
    };
    // Find a local pressure bracket in factors of two, then scan the remaining
    // bounded intervals too, since multiphase volume can follow another branch.
    let mut intervals = vec![(0.0, pressure_limit)];
    for step in 1..=30 {
        let extent = f64::from(step) * std::f64::consts::LN_2;
        let (lo, hi) = (
            (pressure_guess - extent).max(0.0),
            (pressure_guess + extent).min(pressure_limit),
        );
        let endpoints = (signal(lo), signal(hi));
        match endpoints {
            (Ok(left), Ok(right))
                if opposite(left.residual, right.residual) && left.phases == right.phases =>
            {
                intervals.clear();
                if lo > 0.0 {
                    intervals.push((0.0, lo));
                }
                intervals.push((lo, hi));
                if hi < pressure_limit {
                    intervals.push((hi, pressure_limit));
                }
                break;
            }
            (Err(error), _) | (_, Err(error)) if !fallback_error(&error) => return Err(error),
            _ if lo == 0.0 && hi == pressure_limit => break,
            _ => {}
        }
    }
    let root = scan_roots(
        &intervals,
        RootOptions {
            x_relative: 1e-13,
            residual: 1e-10 * v.si(),
        },
        false,
        &mut signal,
    )?;
    let state = at_pressure(root)?;
    crate::audit::check_close(
        state.specific_volume.si(),
        v.si(),
        0.0,
        1e-9,
        "TP inner volume",
    )?;
    Ok(state)
}

#[path = "derivatives.rs"]
pub mod derivatives;
