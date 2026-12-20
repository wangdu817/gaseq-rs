use gaseq_domain::{
    audit::PhaseDensities, catalog::ThermoCatalog, solver::solve_problem_with_densities, *,
};

/// The graphite phase's density and stoichiometry come from the verified catalog.
pub fn solve_graphite(
    factory: &dyn BackendFactory,
    gas_catalog: &ThermoCatalog,
    graphite_catalog: &ThermoCatalog,
    request: &MultiphaseSolveRequest,
    policy: SolverPolicy,
    control: &SolveControl<'_>,
) -> Result<GraphiteResult, Error> {
    let graphite_id = &graphite_catalog.phase_id;
    let density = graphite_catalog
        .condensed_density
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "missing graphite catalog density"))?;
    if !matches!(graphite_catalog.catalog.species.as_slice(), [species]
        if species.phase == *graphite_id && species.id == "C(gr)"
            && species.atoms.len() == 1 && species.atoms.get(&Element::C) == Some(&1))
        || graphite_id == &gas_catalog.phase_id
        || request
            .feed
            .phases
            .iter()
            .any(|phase| phase.phase_id != gas_catalog.phase_id)
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "expected gas feed and pure graphite candidate",
        ));
    }
    let mut catalog = gas_catalog.catalog.clone();
    if !catalog.species.iter().any(|s| s.phase == *graphite_id) {
        catalog
            .species
            .extend_from_slice(&graphite_catalog.catalog.species);
        catalog.dependencies = vec![catalog.hash.clone(), graphite_catalog.catalog.hash.clone()];
        catalog.hash = sha256::hex_digest(catalog.dependencies.join("").as_bytes());
    } else if catalog.hash != graphite_catalog.catalog.hash {
        return Err(Error::new(
            ErrorKind::DataMismatch,
            "graphite phase already exists in gas catalog",
        ));
    }
    let mut backend = factory.open(&catalog, policy)?;
    let target = match request.constraint {
        GraphiteConstraint::Tp => Target::Tp(request.feed.temperature, request.feed.pressure),
        GraphiteConstraint::Hp => {
            if (control.cancelled)() {
                return Err(Error::new(ErrorKind::Cancelled, "graphite solve cancelled"));
            }
            let inlet = backend.evaluate(&request.feed)?;
            Target::Hp(inlet.enthalpy, request.feed.pressure)
        }
    };
    let spec = ProblemSpec {
        schema_version: "1".into(),
        id: "graphite".into(),
        page: "graphite".into(),
        revision: "W9-T2".into(),
        catalog_hash: catalog.hash.clone(),
        feed: request.feed.clone(),
        products: ProductSet {
            gas_phase: gas_catalog.phase_id.clone(),
            selection: Selection::All,
            condensed_candidates: vec![graphite_id.clone()],
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        },
        chemistry: Chemistry::Equilibrium,
        target,
        origin_of_targets: TargetOrigin::Feed,
        solver_policy: policy,
        tolerances: Tolerances {
            inventory: 1e-8,
            targets: 1e-7,
        },
        budget: control.budget,
    };
    let solved = solve_problem_with_densities(
        &catalog,
        &spec,
        &PhaseDensities::from([(graphite_id.clone(), density)]),
        backend.as_mut(),
        control,
    )?;
    let state = solved.final_state;
    let (condensed_kmol, condensed_kg) = state
        .state
        .phases
        .iter()
        .find(|phase| phase.id == *graphite_id)
        .map_or((0.0, 0.0), |phase| (phase.amount.si(), phase.mass.si()));
    let x = condensed_kmol / state.state.amount.si();
    Ok(GraphiteResult {
        soot_formed: x > 1e-12,
        condensed_moles: 1000.0 * condensed_kmol,
        condensed_mole_fraction: x,
        condensed_mass_fraction: condensed_kg / state.state.mass.si(),
        state,
    })
}
