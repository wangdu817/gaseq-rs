use gaseq_domain::{
    BackendFactory, Budget, Catalog, CheckedState, Chemistry, ErrorKind, ProblemSpec, ResponseSet,
    SolveControl, solver::derivatives,
};
use std::time::Instant;

/// Evaluate an explicitly requested response without adding derivative work to every solve.
pub fn evaluate(
    factory: &dyn BackendFactory,
    catalog: &Catalog,
    spec: &ProblemSpec,
    center: &CheckedState,
    chemistry: &Chemistry,
    control: &SolveControl<'_>,
) -> ResponseSet {
    let started = Instant::now();
    let mut policy = spec.solver_policy;
    let attempt = |policy| {
        let time = [
            spec.budget.max_milliseconds,
            control.budget.max_milliseconds,
        ]
        .into_iter()
        .filter(|&x| x > 0)
        .min()
        .unwrap_or(0);
        let elapsed = started.elapsed().as_millis() as u64;
        if (control.cancelled)() {
            return Err(gaseq_domain::Error::new(
                ErrorKind::Cancelled,
                "derivative evaluation interrupted",
            ));
        }
        if time > 0 && elapsed >= time {
            return Err(gaseq_domain::Error::new(
                ErrorKind::NonConverged,
                "Deadline: derivative evaluation",
            ));
        }
        let control = SolveControl {
            budget: Budget {
                max_evaluations: spec
                    .budget
                    .max_evaluations
                    .min(control.budget.max_evaluations)
                    / 2,
                max_milliseconds: time.saturating_sub(elapsed),
            },
            cancelled: control.cancelled,
        };
        let mut backend = factory.open(catalog, policy)?;
        derivatives::check(catalog, spec, center, chemistry, backend.as_mut(), &control)
    };
    let result = attempt(policy).or_else(|error| {
        if !matches!(
            error.kind,
            ErrorKind::NonConverged | ErrorKind::UnstablePhase | ErrorKind::DerivativeUndefined
        ) {
            return Err(error);
        }
        policy.relative_tolerance *= 0.1;
        attempt(policy).map_err(|retry| {
            gaseq_domain::Error::new(
                retry.kind,
                format!("first derivative attempt: {error}; tighter retry: {retry}"),
            )
        })
    });
    result.unwrap_or_else(derivatives::unavailable)
}

/// Populate both paths on a solved checked state when the equilibrium center
/// qualifies. A non-equilibrium center has no same-state equilibrium response.
pub fn populate(
    factory: &dyn BackendFactory,
    catalog: &Catalog,
    spec: &ProblemSpec,
    center: &mut CheckedState,
    control: &SolveControl<'_>,
) {
    let frozen = evaluate(
        factory,
        catalog,
        spec,
        center,
        &Chemistry::Frozen("checked state".into()),
        control,
    );
    let equilibrium = if matches!(center.stability, gaseq_domain::Stability::Stable)
        && matches!(spec.chemistry, Chemistry::Equilibrium)
    {
        evaluate(
            factory,
            catalog,
            spec,
            center,
            &Chemistry::Equilibrium,
            control,
        )
    } else {
        derivatives::unavailable(gaseq_domain::Error::new(
            ErrorKind::DerivativeUndefined,
            "center was not solved in equilibrium",
        ))
    };
    center.state.responses = gaseq_domain::Responses {
        frozen,
        equilibrium,
    };
}
