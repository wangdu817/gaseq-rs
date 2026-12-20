use gaseq_domain::{
    Catalog, CheckedState, Error, ErrorKind, FeedPhase, Outcome, ProblemSpec, Selection, Validity,
};

pub fn input_hash(spec: &ProblemSpec) -> String {
    gaseq_domain::sha256::hex_digest(format!("{spec:?}").as_bytes())
}

fn next_revision(spec: &ProblemSpec) -> Result<String, Error> {
    spec.revision
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_add(1))
        .map(|n| n.to_string())
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "invalid or exhausted revision"))
}

/// A result retains its original revision so callers can continue showing it as stale.
pub fn reactants_to_products(
    spec: &mut ProblemSpec,
    catalog: &Catalog,
    selection: Selection,
) -> Result<(), Error> {
    if catalog.hash != spec.catalog_hash {
        return Err(Error::new(
            ErrorKind::DataMismatch,
            "product selection catalog differs",
        ));
    }
    if let Selection::Only(ids) = &selection {
        let unique = ids.iter().collect::<std::collections::BTreeSet<_>>();
        if ids.is_empty()
            || unique.len() != ids.len()
            || ids.iter().any(|id| {
                !catalog
                    .species
                    .iter()
                    .any(|r| r.phase == spec.products.gas_phase && r.id == *id)
            })
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "empty, duplicate or unknown product selection",
            ));
        }
    }
    let revision = next_revision(spec)?;
    spec.products.selection = selection;
    spec.revision = revision;
    Ok(())
}

#[derive(Clone, Debug)]
pub struct ProductSnapshot {
    catalog_hash: String,
    outcome: Outcome,
}

impl ProductSnapshot {
    pub fn capture(spec: &ProblemSpec, outcome: Outcome) -> Result<Self, Error> {
        validate_outcome(spec, &outcome)?;
        Ok(Self {
            catalog_hash: spec.catalog_hash.clone(),
            outcome,
        })
    }

    pub fn is_stale(&self, spec: &ProblemSpec) -> bool {
        self.catalog_hash != spec.catalog_hash || !matches_problem(spec, &self.outcome)
    }

    pub fn checked(&self) -> &CheckedState {
        &self.outcome.final_or_stations[0]
    }
}

fn matches_problem(spec: &ProblemSpec, outcome: &Outcome) -> bool {
    outcome.page == spec.page
        && outcome.run_id == spec.id
        && outcome.revision == spec.revision
        && outcome.input_hash == input_hash(spec)
}

fn validate_outcome(spec: &ProblemSpec, outcome: &Outcome) -> Result<(), Error> {
    if !matches_problem(spec, outcome) {
        return Err(Error::new(
            ErrorKind::Stale,
            "product result does not match the current problem",
        ));
    }
    if outcome.status.is_err() || outcome.final_or_stations.len() != 1 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "transfer requires a successful single checked state",
        ));
    }
    let state = &outcome.final_or_stations[0].state;
    if !matches!(state.validity, Validity::Checked)
        || matches!(
            outcome.final_or_stations[0].stability,
            gaseq_domain::Stability::Unstable
        )
        || state.temperature.si() <= 0.0
        || state.pressure.si() <= 0.0
        || state.phases.is_empty()
        || state
            .phases
            .iter()
            .any(|p| !matches!(p.validity, Validity::Checked) || p.species_amounts.is_empty())
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "invalid checked product state",
        ));
    }
    Ok(())
}

pub fn products_to_reactants(
    spec: &mut ProblemSpec,
    snapshot: &ProductSnapshot,
) -> Result<(), Error> {
    if snapshot.catalog_hash != spec.catalog_hash {
        return Err(Error::new(
            ErrorKind::DataMismatch,
            "product snapshot catalog differs",
        ));
    }
    validate_outcome(spec, &snapshot.outcome)?;
    let revision = next_revision(spec)?;
    let state = &snapshot.checked().state;
    spec.feed.temperature = state.temperature;
    spec.feed.pressure = state.pressure;
    spec.feed.phases = state
        .phases
        .iter()
        .map(|p| FeedPhase {
            phase_id: p.id.clone(),
            amounts: p.species_amounts.clone(),
        })
        .collect();
    spec.feed.streams.clear();
    spec.revision = revision;
    Ok(())
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
