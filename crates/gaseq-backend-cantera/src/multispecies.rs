use gaseq_domain::{
    audit::audit_target,
    catalog::ELEMENTS,
    solver::{RootOptions, bounded_brent},
    thermo::temperature_domain,
    *,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    marker::PhantomData,
    rc::Rc,
    time::Instant,
};

#[cxx::bridge(namespace = "gaseq::multi")]
mod ffi {
    struct Trial {
        temperature: f64,
        pressure: f64,
        specific_volume: f64,
        tv: bool,
        pair: u8,
        equilibrium: bool,
        rtol: f64,
        steps: i32,
        iterations: i32,
        estimate: i32,
    }
    struct PhasePoint {
        id: String,
        names: Vec<String>,
        kmol: f64,
        density: f64,
        mw: f64,
        volume: f64,
        h: f64,
        u: f64,
        s: f64,
        cp: f64,
        cv: f64,
        x: Vec<f64>,
        y: Vec<f64>,
    }
    struct Point {
        t: f64,
        p: f64,
        initial_volume: f64,
        volume: f64,
        phases: Vec<PhasePoint>,
        elements: Vec<String>,
        element_kmol: Vec<f64>,
        rejection: String,
    }
    struct GasPoint {
        t: f64,
        p: f64,
        rho: f64,
        h: f64,
        s: f64,
        sound: f64,
        x: Vec<f64>,
        in_range: bool,
    }
    struct RawResult {
        initial_volume: f64,
        volume: f64,
        pressure: f64,
        solid_kmol: f64,
    }
    unsafe extern "C++" {
        include!("gaseq-backend-cantera/cpp/multispecies.hpp");
        type WaveGas;
        fn make_wave_gas(yaml: &str, phase_name: &str) -> Result<UniquePtr<WaveGas>>;
        fn names(self: &WaveGas) -> Result<Vec<String>>;
        fn evaluate(
            self: Pin<&mut WaveGas>,
            seed: &[f64],
            value: f64,
            pressure: f64,
            pair: u8,
            frozen: bool,
        ) -> Result<GasPoint>;
        type Model;
        fn make_model(yaml: &str) -> Result<UniquePtr<Model>>;
        fn run(self: &Model, amounts: &[f64], trial: &Trial) -> Result<Point>;
        fn fatal_deprecations() -> Result<()>;
        fn qualification_stderr() -> Result<()>;
        fn raw_diagnostic(
            gri: &str,
            graphite: &str,
            fixture: u8,
            tv: bool,
            estimate: i32,
            gibbs: bool,
        ) -> Result<RawResult>;
    }
}

pub fn route_qualification_logs_to_stderr() -> Result<(), Error> {
    ffi::qualification_stderr().map_err(super::failure)
}

pub fn enable_qualification_warnings() -> Result<(), Error> {
    ffi::fatal_deprecations().map_err(super::failure)
}

#[derive(Clone, Copy)]
pub enum FixedDefect {
    ZeroCarbon { tv: bool, estimate: i32 },
    MethaneTv { gibbs: bool },
    HydrogenTv { gibbs: bool },
}

pub fn diagnose_raw(
    gri: &str,
    graphite: &str,
    defect: FixedDefect,
) -> Result<(f64, f64, f64, f64), Error> {
    let (fixture, tv, estimate, gibbs) = match defect {
        FixedDefect::ZeroCarbon { tv, estimate } => (0, tv, estimate, false),
        FixedDefect::MethaneTv { gibbs } => (1, true, 0, gibbs),
        FixedDefect::HydrogenTv { gibbs } => (2, true, 0, gibbs),
    };
    let result =
        ffi::raw_diagnostic(gri, graphite, fixture, tv, estimate, gibbs).map_err(super::failure)?;
    Ok((
        result.initial_volume,
        result.volume,
        result.pressure,
        result.solid_kmol,
    ))
}

/// Exercise the production path with the prescribed diagnostic input and TV budget.
pub fn protected_diagnostic(
    catalog: &Catalog,
    feed: &FeedState,
    products: &ProductSet,
    defect: FixedDefect,
    ordinary_tv_budget: bool,
    rejected_tv_ratio: Option<f64>,
    control: &SolveControl<'_>,
) -> Result<(MixtureState, MixtureState), Error> {
    let mut backend = new_session(
        catalog,
        SolverPolicy {
            relative_tolerance: 1e-9,
            max_steps: 50000,
            max_iterations: 100,
        },
    )?;
    let tv = match defect {
        FixedDefect::ZeroCarbon { tv, estimate } => {
            backend.estimate = estimate;
            tv
        }
        _ => {
            if !ordinary_tv_budget {
                backend.tv_iterations = Some(1);
            }
            true
        }
    };
    backend.diagnostic_tv_ratio = rejected_tv_ratio;
    let initial = backend.evaluate(feed)?;
    backend.prepare(products, &initial.element_kmol)?;
    let chemistry = Chemistry::Equilibrium;
    let result = if tv {
        backend.at_tv(
            initial.temperature,
            initial.specific_volume,
            &initial,
            &chemistry,
            control,
        )?
    } else {
        backend.at_tp(
            initial.temperature,
            initial.pressure,
            &initial,
            &chemistry,
            control,
        )?
    };
    Ok((initial, result))
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}

fn convergence(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::NonConverged, message)
}

fn inventory_matches(actual: &Inventory, expected: &Inventory) -> bool {
    ELEMENTS.into_iter().all(|element| {
        let a = actual.get(&element).map_or(0.0, |n| n.si());
        let b = expected.get(&element).map_or(0.0, |n| n.si());
        (a - b).abs() <= 1e-10 * a.abs().max(b.abs()) && (a == 0.0) == (b == 0.0)
    })
}

fn element_name(e: Element) -> &'static str {
    match e {
        Element::C => "C",
        Element::H => "H",
        Element::O => "O",
        Element::N => "N",
        Element::S => "S",
        Element::Ar => "Ar",
        Element::He => "He",
    }
}

fn condensed(record: &CatalogSpecies) -> bool {
    record.id == "C(gr)" && record.atoms == BTreeMap::from([(Element::C, 1)])
}

fn quoted(id: &str) -> String {
    format!("'{}'", id.replace('\'', "''"))
}

struct Model {
    native: cxx::UniquePtr<ffi::Model>,
    groups: Vec<(String, Vec<usize>)>,
    yaml_sha256: String,
}

impl Model {
    fn new(catalog: &Catalog, indices: &[usize]) -> Result<Self, Error> {
        let mut grouped = BTreeMap::<String, Vec<usize>>::new();
        for &index in indices {
            grouped
                .entry(catalog.species[index].phase.clone())
                .or_default()
                .push(index);
        }
        let groups: Vec<_> = grouped.into_iter().collect();
        let mut yaml = String::from("phases:\n");
        for (id, members) in &groups {
            let records = || members.iter().map(|&i| &catalog.species[i]);
            let solid = records().any(condensed);
            if solid && (members.len() != 1 || !records().all(condensed)) {
                return Err(invalid("graphite must be a pure condensed phase"));
            }
            let thermo = if solid {
                "fixed-stoichiometry"
            } else {
                "ideal-gas"
            };
            let elements = records()
                .flat_map(|r| r.atoms.keys().copied())
                .collect::<BTreeSet<_>>();
            let elements = elements
                .into_iter()
                .map(element_name)
                .collect::<Vec<_>>()
                .join(", ");
            let species = records()
                .map(|r| quoted(&r.id))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                yaml,
                "- name: {}\n  thermo: {thermo}\n  elements: [{elements}]\n  species: [{species}]\n  transport: none",
                quoted(id)
            );
        }
        yaml.push_str("species:\n");
        for &index in indices {
            let record = &catalog.species[index];
            let atoms = record
                .atoms
                .iter()
                .map(|(&e, n)| format!("{}: {n}", element_name(e)))
                .collect::<Vec<_>>()
                .join(", ");
            let ranges = record
                .ranges
                .iter()
                .map(|t| t.si().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                yaml,
                "- name: {}\n  composition: {{{atoms}}}\n  thermo:\n    model: NASA7\n    temperature-ranges: [{ranges}]\n    reference-pressure: {} Pa\n    data:",
                quoted(&record.id),
                record.reference_pressure.si()
            );
            for row in record.coefficients.chunks_exact(7) {
                let values = row
                    .iter()
                    .map(|value| format!("{value:.17e}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = writeln!(yaml, "    - [{values}]");
            }
            if condensed(record) {
                yaml.push_str(
                    "  equation-of-state: {model: constant-volume, density: 2160 kg/m^3}\n",
                );
            }
        }
        let native = ffi::make_model(&yaml).map_err(super::failure)?;
        if native.is_null() {
            return Err(super::failure("null native thermo model"));
        }
        Ok(Self {
            native,
            groups,
            yaml_sha256: gaseq_domain::sha256::hex_digest(yaml.as_bytes()),
        })
    }

    fn point(
        &self,
        catalog: &Catalog,
        amounts: &BTreeMap<String, f64>,
        trial: &ffi::Trial,
    ) -> Result<MixtureState, Error> {
        let ordered = self
            .groups
            .iter()
            .flat_map(|(_, members)| members.iter())
            .map(|&i| amounts.get(&catalog.species[i].id).copied().unwrap_or(0.0))
            .collect::<Vec<_>>();
        let raw = self
            .native
            .as_ref()
            .ok_or_else(|| super::failure("missing native model"))?
            .run(&ordered, trial)
            .map_err(super::failure)?;
        if !raw.rejection.is_empty() {
            return Err(convergence(raw.rejection));
        }
        let mut state = assemble(catalog, &self.groups, raw)?;
        let route = match (trial.equilibrium, trial.tv, trial.pair) {
            (true, _, 1) => "VCS HP",
            (true, _, 2) => "VCS UV",
            (true, _, 3) => "VCS SP",
            (true, _, 4) => "VCS SV",
            (true, true, _) => "VCS TV",
            (true, false, _) => "VCS TP",
            (false, true, _) => "frozen TV",
            (false, false, _) => "frozen TP",
        };
        state.provenance = format!(
            "{route}; estimate_equil={}; thermo YAML SHA-256={}",
            trial.estimate, self.yaml_sha256
        );
        Ok(state)
    }
}

struct Prepared {
    indices: Vec<usize>,
    inventory: Inventory,
    model: Model,
}

struct Session {
    catalog: Catalog,
    policy: SolverPolicy,
    feed: Option<(Vec<usize>, Model)>,
    product: Option<Prepared>,
    _local: PhantomData<Rc<()>>,
    estimate: i32,
    tv_iterations: Option<i32>,
    diagnostic_tv_ratio: Option<f64>,
}

pub(super) fn open(
    catalog: &Catalog,
    policy: SolverPolicy,
) -> Result<Box<dyn ThermoBackend>, Error> {
    Ok(Box::new(new_session(catalog, policy)?))
}

fn new_session(catalog: &Catalog, policy: SolverPolicy) -> Result<Session, Error> {
    let mut ids = BTreeSet::new();
    let mut gas = BTreeSet::new();
    for record in &catalog.species {
        if record.id.is_empty()
            || record.phase.is_empty()
            || !ids.insert(&record.id)
            || record.thermo_model != "NASA7"
            || record.atoms.is_empty()
            || record.atoms.values().any(|&n| n == 0)
            || record.coefficients.len() != 7 * record.ranges.len().saturating_sub(1)
            || record.coefficients.iter().any(|v| !v.is_finite())
            || record.reference_pressure.si() <= 0.0
        {
            return Err(invalid("invalid or duplicate NASA7 catalog species"));
        }
        temperature_domain([record])?;
        if !condensed(record) {
            gas.insert(&record.phase);
        }
    }
    if catalog.eos != Eos::IdealGas || gas.len() != 1 {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "expected one ideal-gas phase and optional graphite",
        ));
    }
    Ok(Session {
        catalog: catalog.clone(),
        policy,
        feed: None,
        product: None,
        _local: PhantomData,
        estimate: 0,
        tv_iterations: None,
        diagnostic_tv_ratio: None,
    })
}

struct Limit<'a, 'b> {
    control: &'a SolveControl<'b>,
    start: Instant,
    used: u32,
}

impl<'a, 'b> Limit<'a, 'b> {
    fn new(control: &'a SolveControl<'b>) -> Self {
        Self {
            control,
            start: Instant::now(),
            used: 0,
        }
    }
    fn check(&self) -> Result<(), Error> {
        if (self.control.cancelled)() {
            return Err(Error::new(ErrorKind::Cancelled, "solve cancelled"));
        }
        let ms = self.control.budget.max_milliseconds;
        if ms > 0 && self.start.elapsed().as_millis() >= u128::from(ms) {
            return Err(Error::new(
                ErrorKind::ResourceLimit,
                "native solve time budget exceeded",
            ));
        }
        Ok(())
    }
    fn next(&mut self) -> Result<(), Error> {
        self.check()?;
        if self.used >= self.control.budget.max_evaluations {
            return Err(Error::new(
                ErrorKind::ResourceLimit,
                "native evaluation budget exhausted",
            ));
        }
        self.used += 1;
        Ok(())
    }
}

impl Session {
    fn trial(&self, t: f64, p: f64, volume: Option<f64>, equilibrium: bool) -> ffi::Trial {
        ffi::Trial {
            temperature: t,
            pressure: p,
            specific_volume: volume.unwrap_or(0.0),
            tv: volume.is_some(),
            pair: 0,
            equilibrium,
            rtol: self.policy.relative_tolerance,
            steps: self.policy.max_steps as i32,
            iterations: if volume.is_some() {
                self.tv_iterations
                    .unwrap_or(self.policy.max_iterations as i32)
            } else {
                self.policy.max_iterations as i32
            },
            estimate: self.estimate,
        }
    }

    fn point(
        &self,
        seed: &MixtureState,
        chemistry: &Chemistry,
        t: f64,
        p: f64,
        v: Option<f64>,
        limit: &mut Limit<'_, '_>,
    ) -> Result<MixtureState, Error> {
        if p <= 0.0 || !p.is_finite() || v.is_some_and(|v| v <= 0.0 || !v.is_finite()) {
            return Err(invalid("invalid positive pressure or specific volume"));
        }
        let product = self
            .product
            .as_ref()
            .ok_or_else(|| invalid("product model is not prepared"))?;
        let amounts: BTreeMap<_, _> = seed
            .phases
            .iter()
            .flat_map(|phase| phase.species_amounts.iter())
            .filter(|(_, n)| n.si() != 0.0)
            .map(|(id, n)| (id.clone(), n.si()))
            .collect();
        if !inventory_matches(&product.inventory, &seed.element_kmol)
            || amounts.keys().any(|id| {
                !product
                    .indices
                    .iter()
                    .any(|&i| &self.catalog.species[i].id == id)
            })
        {
            return Err(Error::new(
                ErrorKind::DataMismatch,
                "seed differs from prepared inventory or support",
            ));
        }
        temperature_domain(product.indices.iter().map(|&i| &self.catalog.species[i]))?.check(t)?;
        let equilibrium = matches!(chemistry, Chemistry::Equilibrium);
        let run = |mut trial: ffi::Trial, limit: &mut Limit<'_, '_>| {
            let mut last = None;
            for estimate in [self.estimate, -1] {
                trial.estimate = estimate;
                limit.next()?;
                let result = product.model.point(&self.catalog, &amounts, &trial);
                limit.check()?;
                match result {
                    Err(e)
                        if equilibrium && e.kind == ErrorKind::NonConverged && estimate != -1 =>
                    {
                        last = Some(e)
                    }
                    Ok(mut state) => {
                        if let Some(error) = last {
                            state
                                .provenance
                                .push_str(&format!("; discarded estimate_equil=0: {error}"));
                        }
                        return Ok(state);
                    }
                    Err(e) => return Err(e),
                }
            }
            Err(last.unwrap_or_else(|| convergence("VCS retries exhausted")))
        };
        let check_volume = |ratio: f64| {
            let drift = (ratio - 1.0).abs();
            if !drift.is_finite() || drift > 1e-9 {
                Err(convergence(format!("TV relative volume drift {drift:e}")))
            } else {
                Ok(())
            }
        };
        let verify = |state: MixtureState, volume: f64| {
            check_volume(state.specific_volume.si() / volume)?;
            Ok(state)
        };
        let trial = self.trial(t, p, v, equilibrium);
        let Some(v) = v else { return run(trial, limit) };
        let tv_result = if let Some(ratio) = self.diagnostic_tv_ratio {
            match check_volume(ratio) {
                Ok(()) => return Err(invalid("expected a rejected diagnostic volume")),
                Err(error) => Err(error),
            }
        } else if equilibrium && product.model.groups.len() > 1 {
            Err(convergence("multiphase TV uses the bounded TP route"))
        } else {
            run(trial, limit).and_then(|state| verify(state, v))
        };
        let failure = match tv_result {
            Ok(state) => return Ok(state),
            Err(e) if e.kind == ErrorKind::NonConverged => e,
            Err(e) => return Err(e),
        };
        let mut at_pressure = |ln_p: f64| run(self.trial(t, ln_p.exp(), None, equilibrium), limit);
        let ceiling = 1e9_f64.ln();
        let mut interval = (0.0, ceiling);
        if product.model.groups.len() == 1 {
            let guess = (seed.amount.si() * GAS_CONSTANT_SI * t / (seed.mass.si() * v))
                .ln()
                .clamp(0.0, ceiling);
            for factor in 1..=30 {
                let width = f64::from(factor) * std::f64::consts::LN_2;
                let lo = (guess - width).max(0.0);
                let hi = (guess + width).min(ceiling);
                if (lo, hi) == interval
                    || (at_pressure(lo)?.specific_volume.si() >= v
                        && at_pressure(hi)?.specific_volume.si() <= v)
                {
                    interval = (lo, hi);
                    break;
                }
            }
        }
        let ln_p = bounded_brent(
            &[interval],
            RootOptions {
                x_relative: 1e-13,
                residual: v * 1e-10,
            },
            |ln_p| Ok(at_pressure(ln_p)?.specific_volume.si() - v),
        )?;
        let mut state = verify(at_pressure(ln_p)?, v)?;
        state
            .provenance
            .push_str(&format!("; bounded ln P fallback after {failure}"));
        Ok(state)
    }
}

impl ThermoBackend for Session {
    fn native_graphite_hp(&self) -> bool {
        true
    }

    fn verified_native_pair(&self, target: &Target) -> bool {
        matches!(
            target,
            Target::Tp(..) | Target::Hp(..) | Target::Uv(..) | Target::Sp(..) | Target::Sv(..)
        )
    }

    fn evaluate(&mut self, feed: &FeedState) -> Result<MixtureState, Error> {
        if feed.pressure.si() <= 0.0 {
            return Err(invalid("nonpositive feed pressure"));
        }
        let mut amounts = BTreeMap::new();
        for phase in &feed.phases {
            for (id, amount) in &phase.amounts {
                if amount.si() < 0.0
                    || !self
                        .catalog
                        .species
                        .iter()
                        .any(|r| r.id == *id && r.phase == phase.phase_id)
                    || amounts.insert(id.clone(), amount.si()).is_some()
                {
                    return Err(invalid(format!("invalid feed amount or species {id}")));
                }
            }
        }
        let indices = self
            .catalog
            .species
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (amounts.get(&r.id).copied().unwrap_or(0.0) > 0.0).then_some(i))
            .collect::<Vec<_>>();
        temperature_domain(indices.iter().map(|&i| &self.catalog.species[i]))?
            .check(feed.temperature.si())?;
        if self
            .feed
            .as_ref()
            .is_none_or(|(prior, _)| prior != &indices)
        {
            self.feed = Some((indices.clone(), Model::new(&self.catalog, &indices)?));
        }
        let (_, model) = self
            .feed
            .as_ref()
            .ok_or_else(|| super::failure("missing feed model"))?;
        model.point(
            &self.catalog,
            &amounts,
            &self.trial(feed.temperature.si(), feed.pressure.si(), None, false),
        )
    }

    fn prepare(&mut self, products: &ProductSet, inventory: &Inventory) -> Result<(), Error> {
        if products.eos != Eos::IdealGas || products.transport_policy != TransportPolicy::Disabled {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "requires ideal gas with transport disabled",
            ));
        }
        if inventory.values().any(|n| n.si() < 0.0) {
            return Err(invalid("negative inventory"));
        }
        let only = if let Selection::Only(ids) = &products.selection {
            let unique = ids.iter().collect::<BTreeSet<_>>();
            if unique.is_empty()
                || unique.len() != ids.len()
                || ids.iter().any(|id| {
                    !self
                        .catalog
                        .species
                        .iter()
                        .any(|r| r.id == *id && r.phase == products.gas_phase && !condensed(r))
                })
            {
                return Err(invalid("empty, duplicate or unknown gas selection"));
            }
            Some(unique)
        } else {
            None
        };
        let solids = products
            .condensed_candidates
            .iter()
            .collect::<BTreeSet<_>>();
        if solids.len() != products.condensed_candidates.len()
            || solids.iter().any(|id| {
                !self
                    .catalog
                    .species
                    .iter()
                    .any(|r| &r.phase == *id && condensed(r))
            })
        {
            return Err(invalid("duplicate or unsupported condensed candidate"));
        }
        let indices = self
            .catalog
            .species
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let selected = if condensed(r) {
                    solids.contains(&r.phase)
                } else {
                    r.phase == products.gas_phase
                        && only.as_ref().is_none_or(|ids| ids.contains(&r.id))
                };
                (selected
                    && r.atoms
                        .keys()
                        .all(|e| inventory.get(e).is_some_and(|n| n.si() > 0.0)))
                .then_some(i)
            })
            .collect::<Vec<_>>();
        if !indices.iter().any(|&i| {
            self.catalog.species[i].phase == products.gas_phase
                && !condensed(&self.catalog.species[i])
        }) {
            return Err(Error::new(
                ErrorKind::Infeasible,
                "inventory leaves no selected gas carrier",
            ));
        }
        if let Some(product) = &mut self.product {
            if product.indices == indices {
                product.inventory = inventory.clone();
                return Ok(());
            }
        }
        self.product = Some(Prepared {
            model: Model::new(&self.catalog, &indices)?,
            indices,
            inventory: inventory.clone(),
        });
        Ok(())
    }

    fn at_tp(
        &mut self,
        t: Temperature,
        p: Pressure,
        seed: &MixtureState,
        chemistry: &Chemistry,
        control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        self.point(
            seed,
            chemistry,
            t.si(),
            p.si(),
            None,
            &mut Limit::new(control),
        )
    }

    fn at_tv(
        &mut self,
        t: Temperature,
        v: SpecificVolume,
        seed: &MixtureState,
        chemistry: &Chemistry,
        control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        self.point(
            seed,
            chemistry,
            t.si(),
            seed.pressure.si(),
            Some(v.si()),
            &mut Limit::new(control),
        )
    }

    fn solve_pair(
        &mut self,
        target: &Target,
        seed: &MixtureState,
        chemistry: &Chemistry,
        control: &SolveControl<'_>,
    ) -> Result<MixtureState, Error> {
        type Field = fn(&MixtureState) -> f64;
        let (goal, field, p, v, residual): (f64, Field, f64, Option<f64>, f64) = match *target {
            Target::Tp(t, p) => return self.at_tp(t, p, seed, chemistry, control),
            Target::Hp(h, p) => (h.si(), |s| s.enthalpy.si(), p.si(), None, 1e-4),
            Target::Uv(u, v) => (
                u.si(),
                |s| s.internal_energy.si(),
                seed.pressure.si(),
                Some(v.si()),
                1e-4,
            ),
            Target::Sp(s, p) => (s.si(), |s| s.entropy.si(), p.si(), None, 1e-7),
            Target::Sv(s, v) => (
                s.si(),
                |s| s.entropy.si(),
                seed.pressure.si(),
                Some(v.si()),
                1e-7,
            ),
            _ => {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "wave pair is unavailable",
                ));
            }
        };
        let prepared = self
            .product
            .as_ref()
            .ok_or_else(|| invalid("product model is not prepared"))?;
        if matches!(chemistry, Chemistry::Equilibrium)
            && audit_target(seed, target).is_ok()
            && (prepared.model.groups.len() == 1
                || (matches!(target, Target::Hp(..))
                    && matches!(prepared.model.groups.as_slice(), [_, (_, members)]
                        if matches!(members.as_slice(), [i] if self.catalog.species[*i].id == "C(gr)"))))
            && inventory_matches(&prepared.inventory, &seed.element_kmol)
        {
            let amounts: BTreeMap<_, _> = seed
                .phases
                .iter()
                .flat_map(|phase| &phase.species_amounts)
                .map(|(id, n)| (id.clone(), n.si()))
                .collect();
            if amounts.iter().any(|(id, &n)| {
                n != 0.0
                    && !prepared
                        .indices
                        .iter()
                        .any(|&i| self.catalog.species[i].id == *id)
            }) {
                return Err(Error::new(
                    ErrorKind::DataMismatch,
                    "native preset has excluded species",
                ));
            }
            let mut trial = self.trial(seed.temperature.si(), seed.pressure.si(), None, true);
            trial.pair = match target {
                Target::Hp(..) => 1,
                Target::Uv(..) => 2,
                Target::Sp(..) => 3,
                Target::Sv(..) => 4,
                _ => return Err(invalid("invalid native pair")),
            };
            let domain =
                temperature_domain(prepared.indices.iter().map(|&i| &self.catalog.species[i]))?;
            let mut limit = Limit::new(control);
            let mut rejected = None;
            for estimate in [0, -1] {
                limit.next()?;
                trial.estimate = estimate;
                let candidate = prepared.model.point(&self.catalog, &amounts, &trial);
                limit.check()?;
                match candidate.and_then(|state| {
                    domain.check(state.temperature.si())?;
                    audit_target(&state, target)?;
                    if let Some(v) = v {
                        if (state.specific_volume.si() / v - 1.0).abs() > 1e-9 {
                            return Err(convergence("native pair volume drift"));
                        }
                    }
                    Ok(state)
                }) {
                    Ok(mut state) => {
                        if let Some(error) = rejected {
                            state
                                .provenance
                                .push_str(&format!("; discarded estimate_equil=0: {error}"));
                        }
                        return Ok(state);
                    }
                    Err(error)
                        if matches!(
                            error.kind,
                            ErrorKind::NonConverged | ErrorKind::OutOfRange
                        ) =>
                    {
                        rejected = Some(error)
                    }
                    Err(error) => return Err(error),
                }
            }
            return Err(rejected.unwrap_or_else(|| convergence("native pair retries exhausted")));
        }
        let records = || prepared.indices.iter().map(|&i| &self.catalog.species[i]);
        let domain = temperature_domain(records())?;
        let mut ends = vec![domain.lower, domain.upper];
        ends.extend(
            records()
                .map(|r| r.ranges[1].si())
                .filter(|&t| t > domain.lower && t < domain.upper),
        );
        ends.sort_by(f64::total_cmp);
        ends.dedup();
        let intervals = ends
            .windows(2)
            .enumerate()
            .map(|(i, ends)| {
                (
                    if i == 0 {
                        ends[0]
                    } else {
                        f64::from_bits(ends[0].to_bits() + 1)
                    },
                    ends[1],
                )
            })
            .collect::<Vec<_>>();
        let mut limit = Limit::new(control);
        let mut at = |t| self.point(seed, chemistry, t, p, v, &mut limit);
        let t = bounded_brent(
            &intervals,
            RootOptions {
                x_relative: 1e-13,
                residual,
            },
            |t| Ok(field(&at(t)?) - goal),
        )?;
        let state = at(t)?;
        audit_target(&state, target)?;
        Ok(state)
    }
}

fn response(n: f64, unit: &str) -> Value {
    Value::Available {
        number: n,
        unit: unit.into(),
        method: "Cantera frozen NASA7".into(),
        error_estimate: None,
    }
}

fn assemble(
    catalog: &Catalog,
    groups: &[(String, Vec<usize>)],
    raw: ffi::Point,
) -> Result<MixtureState, Error> {
    if raw.phases.len() != groups.len()
        || raw.elements.len() != raw.element_kmol.len()
        || [raw.t, raw.p, raw.initial_volume, raw.volume]
            .iter()
            .any(|n| !n.is_finite() || *n <= 0.0)
    {
        return Err(super::failure(
            "invalid phase or inventory dimensions or TPV",
        ));
    }
    let mut phase_states = Vec::new();
    let mut total = [0.0; 7];
    for (phase, (id, indices)) in raw.phases.into_iter().zip(groups) {
        let fractions_valid = |values: &[f64]| {
            values.len() == indices.len()
                && values.iter().all(|x| (-1e-14..=1.0 + 1e-10).contains(x))
                && (values.iter().sum::<f64>() - 1.0).abs() <= 1e-10
        };
        if &phase.id != id
            || phase.names.len() != indices.len()
            || phase
                .names
                .iter()
                .zip(indices)
                .any(|(name, &i)| *name != catalog.species[i].id)
            || !fractions_valid(&phase.x)
            || !fractions_valid(&phase.y)
            || phase.kmol < 0.0
            || phase.density <= 0.0
            || phase.mw <= 0.0
            || [
                phase.kmol,
                phase.density,
                phase.mw,
                phase.volume,
                phase.h,
                phase.u,
                phase.s,
                phase.cp,
                phase.cv,
            ]
            .iter()
            .any(|n| !n.is_finite())
        {
            return Err(super::failure(
                "invalid native phase ID, quantities or normalization",
            ));
        }
        if phase.kmol == 0.0 {
            continue;
        }
        let m = phase.kmol * phase.mw;
        for (sum, q) in total.iter_mut().zip([
            phase.kmol,
            m,
            phase.h * m,
            phase.u * m,
            phase.s * m,
            phase.cp * m,
            phase.cv * m,
        ]) {
            *sum += q;
        }
        let composition = |fraction: Vec<f64>| phase.names.iter().cloned().zip(fraction).collect();
        phase_states.push(PhaseState {
            id: phase.id,
            species_amounts: phase
                .names
                .iter()
                .zip(&phase.x)
                .map(|(id, x)| Ok((id.clone(), Amount::new(x * phase.kmol)?)))
                .collect::<Result<_, Error>>()?,
            amount: Amount::new(phase.kmol)?,
            mass: Mass::new(m)?,
            volume: Volume::new(phase.volume)?,
            mole_fractions: composition(phase.x),
            mass_fractions: composition(phase.y),
            density: Density::new(phase.density)?,
            molecular_weight: MolarMass::new(phase.mw)?,
            enthalpy: SpecificEnergy::new(phase.h)?,
            internal_energy: SpecificEnergy::new(phase.u)?,
            entropy: SpecificEntropy::new(phase.s)?,
            transport: Value::Unavailable(UnavailableReason::Disabled),
            validity: Validity::Candidate,
        });
    }
    let [n, m, h, u, s, cp, cv] = total;
    let mut inventory = ELEMENTS
        .into_iter()
        .map(|e| Ok((e, Amount::new(0.0)?)))
        .collect::<Result<Inventory, Error>>()?;
    let mut elements = BTreeSet::new();
    for (name, amount) in raw.elements.iter().zip(raw.element_kmol) {
        let element = Element::try_from(name.as_str())?;
        if amount < 0.0 || !elements.insert(element) {
            return Err(super::failure("invalid native element inventory"));
        }
        inventory.insert(element, Amount::new(amount)?);
    }
    let mut frozen = ResponseSet::unavailable();
    frozen.cp = response(cp / m, "J/(kg K)");
    frozen.cv = response(cv / m, "J/(kg K)");
    if cv > 0.0 {
        frozen.cp_cv = response(cp / cv, "1");
    }
    Ok(MixtureState {
        temperature: Temperature::new(raw.t)?,
        pressure: Pressure::new(raw.p)?,
        mass: Mass::new(m)?,
        amount: Amount::new(n)?,
        volume: Volume::new(raw.volume)?,
        density: Density::new(m / raw.volume)?,
        specific_volume: SpecificVolume::new(raw.volume / m)?,
        total_enthalpy: Energy::new(h)?,
        total_internal_energy: Energy::new(u)?,
        total_entropy: Entropy::new(s)?,
        enthalpy: SpecificEnergy::new(h / m)?,
        internal_energy: SpecificEnergy::new(u / m)?,
        entropy: SpecificEntropy::new(s / m)?,
        bulk_molecular_weight: MolarMass::new(m / n)?,
        element_kmol: inventory,
        phases: phase_states,
        responses: Responses {
            frozen,
            equilibrium: ResponseSet::unavailable(),
        },
        provenance: String::new(),
        validity: Validity::Candidate,
    })
}

/// Independent, reusable Cantera session for single-gas wave-state evaluations.
pub struct CanteraWaveGas {
    native: cxx::UniquePtr<ffi::WaveGas>,
    phase_id: String,
    species: Vec<String>,
    _single_thread: PhantomData<Rc<()>>,
}

impl CanteraWaveGas {
    pub fn new(yaml: &str, phase_id: &str) -> Result<Self, Error> {
        let native = ffi::make_wave_gas(yaml, phase_id).map_err(super::failure)?;
        let species = native.names().map_err(super::failure)?;
        Ok(Self {
            native,
            species,
            phase_id: phase_id.into(),
            _single_thread: PhantomData,
        })
    }
}

impl WaveThermo for CanteraWaveGas {
    fn gas_phase(&self) -> &str {
        &self.phase_id
    }

    fn evaluate_wave_gas(
        &mut self,
        seed: &BTreeMap<String, f64>,
        point: WaveThermoPoint,
        frozen: bool,
    ) -> Result<GasWaveState, Error> {
        let (pair, value, pressure) = match point {
            WaveThermoPoint::Tp(t, p) => (0, t, p),
            WaveThermoPoint::Hp(h, p) => (1, h, p),
            WaveThermoPoint::Sp(s, p) => (2, s, p),
        };
        let total = seed.values().sum::<f64>();
        if !value.is_finite()
            || !pressure.is_finite()
            || pressure <= 0.0
            || (pair == 0 && value <= 0.0)
            || !total.is_finite()
            || total <= 0.0
            || seed
                .iter()
                .any(|(id, x)| !x.is_finite() || *x < 0.0 || !self.species.contains(id))
        {
            return Err(invalid("invalid gas composition or state pair"));
        }
        let amounts = self
            .species
            .iter()
            .map(|id| seed.get(id).copied().unwrap_or(0.0))
            .collect::<Vec<_>>();
        let raw = self
            .native
            .pin_mut()
            .evaluate(&amounts, value, pressure, pair, frozen)
            .map_err(|error| convergence(error.to_string()))?;
        if !raw.in_range {
            return Err(Error::new(
                ErrorKind::OutOfRange,
                "wave state outside gas thermo range",
            ));
        }
        if raw.x.len() != self.species.len()
            || raw.x.iter().any(|x| !(0.0..=1.0 + 1e-12).contains(x))
            || (raw.x.iter().sum::<f64>() - 1.0).abs() > 1e-10
            || [raw.t, raw.p, raw.rho, raw.sound]
                .iter()
                .any(|x| !x.is_finite() || *x <= 0.0)
            || !raw.h.is_finite()
            || !raw.s.is_finite()
        {
            return Err(super::failure(
                "invalid gas state from native wave evaluator",
            ));
        }
        let actual = [raw.t, raw.h, raw.s][usize::from(pair)];
        if (raw.p / pressure - 1.0).abs() > 1e-8
            || (actual - value).abs() > 1e-8 * actual.abs().max(value.abs()).max(1e3)
        {
            return Err(convergence(
                "wave state did not reproduce enforced state pair",
            ));
        }
        Ok(GasWaveState {
            t_k: raw.t,
            p_pa: raw.p,
            rho_kg_m3: raw.rho,
            h_j_kg: raw.h,
            s_j_kg_k: raw.s,
            a_frozen_m_s: raw.sound,
            mole_fractions: self.species.iter().cloned().zip(raw.x).collect(),
        })
    }
}
