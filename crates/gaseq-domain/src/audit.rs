//! Independent reconstruction and common hard gates for candidate states.
use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::ELEMENTS;
use crate::feasibility::{atom_column, inventory_vector};
use crate::thermo::{evaluate_nasa7, temperature_domain};
use crate::{
    Amount, CatalogSpecies, CheckedState, Element, Error, ErrorKind, GAS_CONSTANT_SI, MixtureState,
    Stability, Target, Validity,
};

const ACTIVE_GAS: f64 = 1e-10;

pub type PhaseDensities = BTreeMap<String, f64>;

pub struct AuditContext<'a> {
    pub expected_inventory: [f64; 7],
    pub expected_mass_kg: f64,
    pub allowed: &'a [&'a CatalogSpecies],
    pub gas_phase: &'a str,
    pub condensed_densities: &'a PhaseDensities,
    pub target: &'a Target,
    pub frozen: Option<&'a MixtureState>,
    pub equilibrium: bool,
}

fn reject(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::NonConverged, message)
}

pub(crate) fn check_close(
    value: f64,
    expected: f64,
    absolute: f64,
    relative: f64,
    name: &str,
) -> Result<f64, Error> {
    let residual = value - expected;
    if !residual.is_finite() || residual.abs() > absolute + relative * expected.abs() {
        Err(reject(format!(
            "{name} residual {residual:e} for target {expected:e}"
        )))
    } else {
        Ok(residual)
    }
}

pub fn audit_state(
    mut state: MixtureState,
    context: &AuditContext<'_>,
) -> Result<CheckedState, Error> {
    let t = state.temperature.si();
    let p = state.pressure.si();
    let mass = state.mass.si();
    let volume = state.volume.si();
    let amount = state.amount.si();
    if [
        t,
        p,
        mass,
        volume,
        amount,
        state.density.si(),
        state.specific_volume.si(),
        state.bulk_molecular_weight.si(),
        context.expected_mass_kg,
    ]
    .iter()
    .any(|&value| !value.is_finite() || value <= 0.0)
        || context
            .expected_inventory
            .iter()
            .any(|&value| !value.is_finite() || value < 0.0)
    {
        return Err(reject(
            "invalid temperature, pressure, volume, density, mass or inventory",
        ));
    }
    temperature_domain(context.allowed.iter().copied())?.check(t)?;
    let mut checks = Vec::new();
    let mut phase_ids = BTreeSet::new();
    let mut inventory = [0.0; 7];
    let mut totals = [0.0; 6]; // amount, mass, V, H, U, S
    let mut amounts = BTreeMap::new();
    let mut gases = BTreeMap::new();
    let mut phase_amounts = BTreeMap::new();
    for phase in &mut state.phases {
        if !phase_ids.insert(phase.id.clone()) {
            return Err(reject(format!("duplicate phase {}", phase.id)));
        }
        if phase.id != context.gas_phase
            && !context
                .allowed
                .iter()
                .any(|species| species.phase == phase.id)
        {
            return Err(reject(format!("unselected phase {}", phase.id)));
        }
        let mut n_phase = 0.0;
        let mut m_phase = 0.0;
        let mut component_masses = BTreeMap::new();
        let mut thermo_components = Vec::new();
        for (id, n) in &mut phase.species_amounts {
            let original = n.si();
            if original / mass < -1e-14 {
                return Err(reject(format!(
                    "negative species amount {id}: {original:e} kmol"
                )));
            }
            if original < 0.0 {
                checks.push(format!(
                    "clamped {id} from {original:e} kmol to zero and rechecked state"
                ));
                *n = Amount::new(0.0)?;
            }
            let resolved = context
                .allowed
                .iter()
                .find(|species| species.id == *id && species.phase == phase.id);
            if n.si() == 0.0 {
                if resolved.is_none()
                    && (phase.mole_fractions.get(id).copied().unwrap_or(0.0) != 0.0
                        || phase.mass_fractions.get(id).copied().unwrap_or(0.0) != 0.0)
                {
                    return Err(reject(format!("fraction for excluded species {id}")));
                }
                component_masses.insert(id.clone(), 0.0);
                continue;
            }
            let species = resolved.ok_or_else(|| {
                reject(format!("unexpected positive species {id} in {}", phase.id))
            })?;
            temperature_domain([*species])?.check(t)?;
            let m = n.si() * species.molecular_weight.si();
            n_phase += n.si();
            m_phase += m;
            component_masses.insert(id.clone(), m);
            amounts.insert((phase.id.clone(), id.clone()), n.si());
            thermo_components.push((*species, n.si()));
            for (total, atoms) in inventory.iter_mut().zip(atom_column(species)) {
                *total += f64::from(atoms) * n.si();
            }
        }
        check_close(
            phase.amount.si(),
            n_phase,
            1e-14 * mass,
            1e-9,
            "phase amount",
        )?;
        check_close(phase.mass.si(), m_phase, 0.0, 1e-9, "phase mass")?;
        if n_phase == 0.0 {
            if !phase.mole_fractions.is_empty()
                || !phase.mass_fractions.is_empty()
                || phase.volume.si() != 0.0
            {
                return Err(reject("empty phase carries composition or volume"));
            }
            continue;
        }
        let v = phase.volume.si();
        if m_phase <= 0.0
            || v <= 0.0
            || phase.density.si() <= 0.0
            || phase.molecular_weight.si() <= 0.0
        {
            return Err(reject(
                "nonempty phase has invalid mass, volume, density or MW",
            ));
        }
        check_close(phase.density.si(), m_phase / v, 0.0, 1e-7, "phase density")?;
        check_close(
            phase.molecular_weight.si(),
            m_phase / n_phase,
            0.0,
            1e-9,
            "phase MW",
        )?;
        check_fractions(
            &phase.mole_fractions,
            n_phase,
            phase.species_amounts.iter().map(|(id, n)| (id, n.si())),
        )?;
        check_fractions(
            &phase.mass_fractions,
            m_phase,
            component_masses.iter().map(|(id, &m)| (id, m)),
        )?;
        if phase.id == context.gas_phase {
            check_close(
                v,
                n_phase * GAS_CONSTANT_SI * t / p,
                0.0,
                1e-7,
                "phase gas EOS volume",
            )?;
            gases.extend(
                phase
                    .species_amounts
                    .iter()
                    .map(|(id, n)| (id.clone(), n.si() / n_phase)),
            );
        } else {
            let density = condensed_density(context, &phase.id)?;
            check_close(
                v,
                m_phase / density,
                0.0,
                1e-7,
                "phase condensed EOS volume",
            )?;
        }
        let h = phase.enthalpy.si() * m_phase;
        let u = phase.internal_energy.si() * m_phase;
        let s = phase.entropy.si() * m_phase;
        let mut reference_h = 0.0;
        let mut reference_s = 0.0;
        for (record, n) in thermo_components {
            let reference_pressure = record.reference_pressure.si();
            let molar_volume = if phase.id == context.gas_phase {
                None
            } else {
                Some(record.molecular_weight.si() / condensed_density(context, &phase.id)?)
            };
            let values = evaluate_nasa7(record, t, molar_volume)?;
            let (h_molar, s_molar) = if let Some(molar_volume) = molar_volume {
                (
                    values.h_molar + (p - reference_pressure) * molar_volume,
                    values.s_molar_std,
                )
            } else {
                let log_activity = p.ln() - reference_pressure.ln() + n.ln() - n_phase.ln();
                (
                    values.h_molar,
                    values.s_molar_std - GAS_CONSTANT_SI * log_activity,
                )
            };
            reference_h += n * h_molar;
            reference_s += n * s_molar;
        }
        check_close(
            h / m_phase,
            reference_h / m_phase,
            0.1,
            1e-7,
            "NASA7 phase enthalpy",
        )?;
        check_close(
            s / m_phase,
            reference_s / m_phase,
            1e-4,
            1e-7,
            "NASA7 phase entropy",
        )?;
        check_close((h - p * v) / m_phase, u / m_phase, 0.1, 1e-7, "phase H-PV")?;
        phase_amounts.insert(phase.id.clone(), n_phase);
        for (total, value) in totals.iter_mut().zip([n_phase, m_phase, v, h, u, s]) {
            *total += value;
        }
    }
    for (value, expected, name, relative) in [
        (amount, totals[0], "total amount", 1e-9),
        (mass, totals[1], "reconstructed mass", 1e-9),
        (mass, context.expected_mass_kg, "feed mass", 1e-9),
        (volume, totals[2], "total volume", 1e-7),
        (state.density.si(), mass / volume, "density", 1e-7),
        (
            state.specific_volume.si(),
            volume / mass,
            "specific volume",
            1e-7,
        ),
        (
            state.bulk_molecular_weight.si(),
            mass / amount,
            "bulk molecular weight",
            1e-9,
        ),
    ] {
        check_close(value, expected, 0.0, relative, name)?;
    }
    for (value, total, specific, absolute, name) in [
        (
            state.total_enthalpy.si(),
            totals[3],
            state.enthalpy.si(),
            0.1,
            "enthalpy",
        ),
        (
            state.total_internal_energy.si(),
            totals[4],
            state.internal_energy.si(),
            0.1,
            "internal energy",
        ),
        (
            state.total_entropy.si(),
            totals[5],
            state.entropy.si(),
            1e-4,
            "entropy",
        ),
    ] {
        check_close(value / mass, total / mass, absolute, 1e-7, name)?;
        check_close(specific, total / mass, absolute, 1e-7, name)?;
    }
    check_close(
        (state.total_enthalpy.si() - p * volume) / mass,
        state.total_internal_energy.si() / mass,
        0.1,
        1e-7,
        "mixture H-PV",
    )?;
    let reported = inventory_vector(&state.element_kmol);
    let mut inventory_residuals = BTreeMap::new();
    for (i, element) in ELEMENTS.into_iter().enumerate() {
        let expected = context.expected_inventory[i] / context.expected_mass_kg;
        let observed = inventory[i] / context.expected_mass_kg;
        inventory_residuals.insert(element, check_inventory(observed, expected, element)?);
        check_inventory(reported[i] / context.expected_mass_kg, observed, element)?;
    }
    if let Some(seed) = context.frozen {
        let mut expected = BTreeMap::new();
        for phase in &seed.phases {
            expected.extend(
                phase
                    .species_amounts
                    .iter()
                    .filter(|(_, n)| n.si() > 0.0)
                    .map(|(id, n)| ((phase.id.clone(), id.clone()), n.si())),
            );
        }
        if expected.keys().ne(amounts.keys()) {
            return Err(reject("frozen species or phase support changed"));
        }
        for (id, n) in expected {
            check_close(amounts[&id], n, 0.0, 1e-12, "frozen amount")?;
        }
    }
    let target_residuals = audit_target(&state, context.target)?;
    let stability = if context.equilibrium {
        check_stability(context, t, p, amount, &gases, &phase_amounts)?;
        Stability::Stable
    } else {
        Stability::Unassessed
    };
    state.validity = Validity::Checked;
    for phase in &mut state.phases {
        phase.validity = Validity::Checked;
    }
    checks
        .push("reconstructed inventory, mass, composition, energy, EOS, domain and targets".into());
    Ok(CheckedState {
        state,
        inventory_residuals,
        target_residuals,
        stability,
        checks,
        attempts: Vec::new(),
    })
}

fn check_fractions<'a>(
    fractions: &BTreeMap<String, f64>,
    total: f64,
    components: impl Iterator<Item = (&'a String, f64)>,
) -> Result<(), Error> {
    if fractions
        .values()
        .any(|&x| !x.is_finite() || !(0.0..=1.0 + 1e-10).contains(&x))
    {
        return Err(reject("invalid phase fraction"));
    }
    check_close(
        fractions.values().sum(),
        1.0,
        1e-10,
        0.0,
        "phase normalization",
    )?;
    let components = components.collect::<BTreeMap<_, _>>();
    for (&id, &component) in &components {
        check_close(
            fractions.get(id).copied().unwrap_or(0.0),
            component / total,
            1e-10,
            0.0,
            "phase fraction",
        )?;
    }
    if fractions.keys().any(|id| !components.contains_key(id)) {
        return Err(reject("phase fractions reference missing amount"));
    }
    Ok(())
}

fn check_inventory(value: f64, expected: f64, element: Element) -> Result<f64, Error> {
    let residue = check_close(
        value,
        expected,
        1e-12,
        1e-8,
        &format!("{element:?} inventory per kg"),
    )?;
    if expected > 0.0 && residue.abs() / expected > 1e-8 {
        return Err(reject(format!(
            "{element:?} positive inventory relative error"
        )));
    }
    Ok(residue)
}

pub fn audit_target(state: &MixtureState, target: &Target) -> Result<BTreeMap<String, f64>, Error> {
    let t = state.temperature.si();
    let p = state.pressure.si();
    let v = state.specific_volume.si();
    let h = state.enthalpy.si();
    let u = state.internal_energy.si();
    let s = state.entropy.si();
    let pairs = match *target {
        Target::Tp(t2, p2) => [(t, t2.si(), 0.0, "T"), (p, p2.si(), 0.0, "P")],
        Target::Hp(h2, p2) => [(h, h2.si(), 0.1, "h"), (p, p2.si(), 0.0, "P")],
        Target::Uv(u2, v2) => [(u, u2.si(), 0.1, "u"), (v, v2.si(), 0.0, "v")],
        Target::Sp(s2, p2) => [(s, s2.si(), 1e-4, "s"), (p, p2.si(), 0.0, "P")],
        Target::Sv(s2, v2) => [(s, s2.si(), 1e-4, "s"), (v, v2.si(), 0.0, "v")],
        _ => {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "station targets need wave audit",
            ));
        }
    };
    pairs
        .into_iter()
        .map(|(value, expected, absolute, name)| {
            if matches!(name, "T" | "P" | "v") && expected <= 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!("nonpositive {name} target"),
                ));
            }
            Ok((
                name.into(),
                check_close(value, expected, absolute, 1e-7, name)?,
            ))
        })
        .collect()
}

pub(crate) fn condensed_density(context: &AuditContext<'_>, phase: &str) -> Result<f64, Error> {
    context
        .condensed_densities
        .get(phase)
        .copied()
        .filter(|density| density.is_finite() && *density > 0.0)
        .ok_or_else(|| {
            Error::new(
                ErrorKind::Unsupported,
                format!("no validated density for condensed phase {phase}"),
            )
        })
}

/// Row-reduce active composition equations to recover identifiable elemental potentials.
fn check_stability(
    context: &AuditContext<'_>,
    t: f64,
    p: f64,
    total: f64,
    gas: &BTreeMap<String, f64>,
    phase_amounts: &BTreeMap<String, f64>,
) -> Result<(), Error> {
    let unstable = |message| Error::new(ErrorKind::UnstablePhase, message);
    let mut equations = Vec::new();
    let mut tests = Vec::new();
    for &species in context.allowed {
        let mut row = [0.0; 8];
        for (slot, count) in row.iter_mut().zip(atom_column(species)) {
            *slot = f64::from(count);
        }
        let is_gas = species.phase == context.gas_phase;
        let pref = species.reference_pressure.si();
        let (active, mole_fraction, molar_volume) = if is_gas {
            let x = gas.get(&species.id).copied().unwrap_or(0.0);
            (x >= ACTIVE_GAS, x, None)
        } else {
            let v = species.molecular_weight.si() / condensed_density(context, &species.phase)?;
            (
                phase_amounts.get(&species.phase).copied().unwrap_or(0.0) / total > 1e-12,
                0.0,
                Some(v),
            )
        };
        let mut mu = evaluate_nasa7(species, t, molar_volume)?.g_molar_std / (GAS_CONSTANT_SI * t);
        if let Some(v) = molar_volume {
            mu += (p - pref) * v / (GAS_CONSTANT_SI * t);
        } else {
            mu += p.ln() - pref.ln();
        }
        row[7] = mu;
        if active {
            if is_gas {
                row[7] += mole_fraction.ln();
            }
            equations.push(row);
        }
        tests.push((species, row, active, is_gas, mole_fraction));
    }
    if equations.is_empty() {
        return Err(reject("no active species for stability assessment"));
    }
    let mut rank = 0;
    let mut pivots = Vec::new();
    for col in 0..7 {
        let pivot = (rank..equations.len())
            .max_by(|&i, &j| equations[i][col].abs().total_cmp(&equations[j][col].abs()));
        let Some(pivot) = pivot else { break };
        let divisor = equations[pivot][col];
        if divisor.abs() <= 1e-12 {
            continue;
        }
        equations.swap(rank, pivot);
        for value in &mut equations[rank][col..] {
            *value /= divisor;
        }
        let pivot_row = equations[rank];
        for (i, row) in equations.iter_mut().enumerate() {
            if i == rank {
                continue;
            }
            let scale = row[col];
            for (value, pivot) in row[col..].iter_mut().zip(&pivot_row[col..]) {
                *value -= scale * pivot;
            }
        }
        pivots.push(col);
        rank += 1;
    }
    for (species, mut row, active, is_gas, x) in tests {
        for (&pivot, equation) in pivots.iter().zip(&equations) {
            let scale = row[pivot];
            for (value, &entry) in row[pivot..].iter_mut().zip(&equation[pivot..]) {
                *value -= scale * entry;
            }
        }
        if row[..7].iter().any(|value| value.abs() > 1e-9) {
            return Err(reject(format!(
                "unidentified element potential for reachable {}",
                species.id
            )));
        }
        let drive = row[7];
        if !drive.is_finite()
            || active && drive.abs() > 1e-6
            || !is_gas && !active && drive < -1e-6
            || is_gas
                && !active
                && ((-drive).exp() >= ACTIVE_GAS || (x > 0.0 && (drive + x.ln()).abs() > 1e-6))
        {
            return Err(unstable(format!(
                "{} chemical potential residual / RT: {drive:e}",
                species.id
            )));
        }
    }
    Ok(())
}
