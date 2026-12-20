//! Oxidation-equivalent accounting for complete, explicitly assigned streams.
use crate::rational::BigRational as Q;
use crate::{
    Amount, Catalog, CatalogSpecies, Element, Eos, Error, ErrorKind, FeedState, FeedStream,
    SpeciesAmounts, StreamRole,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhiStatus {
    Auto,
    Confirmed,
    NeedsConfirmation,
    Undefined,
}

#[derive(Clone, Debug)]
pub struct PhiAssessment {
    status: PhiStatus,
    value: Option<f64>,
    streams: Vec<FeedStream>,
    suggestions: Vec<String>,
}

impl PhiAssessment {
    pub fn status(&self) -> PhiStatus {
        self.status
    }
    pub fn value(&self) -> Option<f64> {
        self.value
    }
    pub fn streams(&self) -> &[FeedStream] {
        &self.streams
    }
    pub fn suggestions(&self) -> &[String] {
        &self.suggestions
    }

    /// Preview only: the caller applies or discards the modified whole-stream amounts.
    pub fn set_phi(&self, target_phi: f64) -> Result<Vec<FeedStream>, Error> {
        let current = self.value.filter(|value| value.is_finite() && *value > 0.0);
        if !matches!(self.status, PhiStatus::Auto | PhiStatus::Confirmed)
            || !target_phi.is_finite()
            || target_phi <= 0.0
            || current.is_none()
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "Set Phi requires an authorized, positive, finite current and target Phi",
            ));
        }
        let scale = target_phi / current.unwrap();
        if !scale.is_finite() || scale <= 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "unrepresentable Phi scale",
            ));
        }
        let mut preview = self.streams.clone();
        for stream in &mut preview {
            if matches!(stream.role, StreamRole::Fuel) {
                for amount in stream.amounts.values_mut() {
                    let before = amount.si();
                    let after = before * scale;
                    if before > 0.0 && after == 0.0 {
                        return Err(Error::new(
                            ErrorKind::InvalidInput,
                            "Phi scaling loses a positive component",
                        ));
                    }
                    *amount = Amount::new(after)?;
                }
            }
        }
        Ok(preview)
    }
}

fn q_quarters(species: &CatalogSpecies) -> i64 {
    let atoms = |element| i64::from(species.atoms.get(&element).copied().unwrap_or(0));
    4 * atoms(Element::C) + atoms(Element::H) + 4 * atoms(Element::S) - 2 * atoms(Element::O)
}

pub fn oxidation_equivalent(species: &CatalogSpecies) -> f64 {
    q_quarters(species) as f64 / 4.0
}

pub fn kmol_from_mass(kg: f64, species: &CatalogSpecies) -> Result<Amount, Error> {
    if !kg.is_finite() || kg < 0.0 || species.molecular_weight.si() <= 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "invalid component mass or MW",
        ));
    }
    let kmol = kg / species.molecular_weight.si();
    if kg > 0.0 && kmol == 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "mass conversion loses a positive component",
        ));
    }
    Amount::new(kmol)
}

fn decimal(value: Amount) -> Result<Q, Error> {
    if value.si() < 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "negative stream amount",
        ));
    }
    Q::from_f64(value.si())
        .map_err(|_| Error::new(ErrorKind::InvalidInput, "invalid stream amount"))
}

pub(crate) fn validated_feed_amounts<'a>(
    catalog: &'a Catalog,
    feed: &FeedState,
) -> Result<BTreeMap<&'a str, (&'a CatalogSpecies, Q)>, Error> {
    let mut records = BTreeMap::new();
    for species in &catalog.species {
        if records.insert(species.id.as_str(), species).is_some() {
            return Err(Error::new(
                ErrorKind::DataMismatch,
                "ambiguous catalog species ID",
            ));
        }
    }
    let mut feed_amounts = BTreeMap::new();
    let mut phases = BTreeSet::new();
    for phase in &feed.phases {
        if !phases.insert(&phase.phase_id) {
            return Err(Error::new(ErrorKind::InvalidInput, "duplicate feed phase"));
        }
        for (id, &value) in &phase.amounts {
            let species = records
                .get(id.as_str())
                .filter(|record| record.phase == phase.phase_id)
                .ok_or_else(|| {
                    Error::new(
                        ErrorKind::InvalidInput,
                        format!("unknown feed species {id} in {}", phase.phase_id),
                    )
                })?;
            feed_amounts.insert(species.id.as_str(), (*species, decimal(value)?));
        }
    }
    if !feed_amounts.values().any(|(_, n)| !n.is_zero()) {
        return Err(Error::new(ErrorKind::InvalidInput, "empty feed"));
    }
    if !feed.streams.is_empty() {
        let mut streams = BTreeSet::new();
        let mut assigned = BTreeMap::<&str, Q>::new();
        for stream in &feed.streams {
            if stream.stream_id.is_empty() || !streams.insert(&stream.stream_id) {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "invalid or duplicate stream ID",
                ));
            }
            for (id, &n) in &stream.amounts {
                if !feed_amounts.contains_key(id.as_str()) {
                    return Err(Error::new(
                        ErrorKind::InvalidInput,
                        format!("stream species {id} is absent from feed"),
                    ));
                }
                let total = assigned.entry(id).or_insert_with(|| Q::from(0));
                *total = &*total + &decimal(n)?;
            }
        }
        for (&id, (_, n)) in &feed_amounts {
            let total = assigned.get(id).cloned().unwrap_or_else(|| Q::from(0));
            // A rounded sum of decimal stream entries can differ from its feed total by one ULP.
            // Keep exact zeros strict, and reject any larger allocation mismatch.
            let difference = (&total - n).abs().to_f64();
            let magnitude = n.to_f64();
            if total.is_zero() != n.is_zero() || difference > magnitude * f64::EPSILON {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!("stream allocation differs from feed for {id}"),
                ));
            }
        }
    }
    Ok(feed_amounts)
}

fn matches_locked_stoichiometry(species: &CatalogSpecies) -> bool {
    use Element::*;
    let expected: &[(Element, u32)] = match species.id.as_str() {
        "CH4" => &[(C, 1), (H, 4)],
        "H2" => &[(H, 2)],
        "CO" => &[(C, 1), (O, 1)],
        "NH3" => &[(N, 1), (H, 3)],
        "O2" => &[(O, 2)],
        "N2O" => &[(N, 2), (O, 1)],
        "N2" => &[(N, 2)],
        "Ar" => &[(Ar, 1)],
        "He" => &[(He, 1)],
        "CO2" => &[(C, 1), (O, 2)],
        "H2O" => &[(H, 2), (O, 1)],
        _ => return false,
    };
    expected.len() == species.atoms.len()
        && expected
            .iter()
            .all(|(element, count)| species.atoms.get(element) == Some(count))
}

pub fn assess_phi(catalog: &Catalog, feed: &FeedState) -> Result<PhiAssessment, Error> {
    let amounts = validated_feed_amounts(catalog, feed)?;
    let mut assessment = PhiAssessment {
        status: PhiStatus::Undefined,
        value: None,
        streams: Vec::new(),
        suggestions: Vec::new(),
    };
    let positive: Vec<_> = amounts
        .iter()
        .filter(|(_, (_, n))| !n.is_zero())
        .map(|(&id, _)| id)
        .collect();
    if feed.streams.is_empty() {
        let special_oxidizer = positive.contains(&"N2O");
        let mut groups = [
            SpeciesAmounts::new(),
            SpeciesAmounts::new(),
            SpeciesAmounts::new(),
        ];
        let mut signs = (false, false);
        for &id in &positive {
            let (species, n) = &amounts[id];
            let q = q_quarters(species);
            signs.0 |= q > 0;
            signs.1 |= q < 0;
            let group = match id {
                "CH4" if q == 8 => Some(0),
                "H2" | "CO" if !special_oxidizer && q == 2 => Some(0),
                "NH3" if !special_oxidizer && q == 3 => Some(0),
                "O2" if !special_oxidizer && q == -4 => Some(1),
                "N2O" if q == -2 => Some(1),
                "N2" | "Ar" | "He" | "CO2" | "H2O" if q == 0 => Some(2),
                _ => None,
            };
            if let Some(index) = group.filter(|_| {
                species.phase == "gas"
                    && catalog.eos == Eos::IdealGas
                    && species.raw_name == id
                    && matches_locked_stoichiometry(species)
            }) {
                groups[index].insert(id.into(), Amount::new(n.to_f64())?);
            } else {
                assessment.suggestions.push(format!(
                    "Confirm role for {id} (q={})",
                    oxidation_equivalent(species)
                ));
            }
        }
        if !assessment.suggestions.is_empty() {
            assessment.status = if signs.0 && signs.1
                || positive
                    .iter()
                    .any(|id| matches!(*id, "NO" | "NO2" | "C(gr)"))
            {
                PhiStatus::NeedsConfirmation
            } else {
                PhiStatus::Undefined
            };
            return Ok(assessment);
        }
        assessment.streams = [StreamRole::Fuel, StreamRole::Oxidizer, StreamRole::Diluent]
            .into_iter()
            .zip(groups)
            .filter(|(_, amounts)| !amounts.is_empty())
            .map(|(role, amounts)| FeedStream {
                stream_id: format!("{role:?}"),
                role,
                amounts,
                source: "locked catalog IDs".into(),
                confirmed: false,
            })
            .collect();
    } else {
        assessment.streams = feed.streams.clone();
        if feed
            .streams
            .iter()
            .any(|stream| !stream.confirmed || matches!(stream.role, StreamRole::Other))
        {
            assessment.status = PhiStatus::NeedsConfirmation;
            assessment
                .suggestions
                .push("Confirm the complete role of each explicit stream".into());
            return Ok(assessment);
        }
    }
    let mut fuel = Q::from(0);
    let mut oxidizer = Q::from(0);
    for stream in &assessment.streams {
        let mut q = Q::from(0);
        let mut absolute = Q::from(0);
        for (id, &value) in &stream.amounts {
            let contribution = &decimal(value)? * &Q::from(q_quarters(amounts[id.as_str()].0));
            q = &q + &contribution;
            absolute = &absolute + &contribution.abs();
        }
        if !q.is_zero() && q.abs().to_f64() <= f64::EPSILON * absolute.to_f64() {
            return Ok(assessment);
        }
        match stream.role {
            StreamRole::Fuel if q > Q::from(0) => fuel = &fuel + &q,
            StreamRole::Oxidizer if q.is_negative() => oxidizer = &oxidizer + &q,
            StreamRole::Diluent if q.is_zero() => {}
            _ => {
                assessment.status = PhiStatus::NeedsConfirmation;
                assessment.suggestions.push(format!(
                    "Confirm a net reactive role for {}",
                    stream.stream_id
                ));
                return Ok(assessment);
            }
        }
    }
    if fuel > Q::from(0) && oxidizer.is_negative() {
        let value = (&fuel / &-&oxidizer).to_f64();
        if value.is_finite() && value > 0.0 {
            assessment.value = Some(value);
            assessment.status = if feed.streams.is_empty() {
                PhiStatus::Auto
            } else {
                PhiStatus::Confirmed
            };
        }
    }
    Ok(assessment)
}
