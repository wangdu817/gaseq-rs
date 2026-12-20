use crate::{solve_in_session, transfer::input_hash};
use gaseq_domain::{
    phi::{PhiStatus, assess_phi},
    *,
};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub const BLAS_ENV: [&str; 6] = [
    "OPENBLAS_NUM_THREADS",
    "OMP_NUM_THREADS",
    "MKL_NUM_THREADS",
    "BLIS_NUM_THREADS",
    "GOTO_NUM_THREADS",
    "VECLIB_MAXIMUM_THREADS",
];

/// Launch the executable with these variables set before loading the native SDK.
pub fn verify_blas_environment() -> Result<(), Error> {
    for key in BLAS_ENV {
        if std::env::var(key).as_deref() != Ok("1") {
            return Err(Error::new(
                ErrorKind::ResourceLimit,
                format!("{key} must be 1 at process startup"),
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub enum Axis {
    Temperature,
    Pressure,
    Phi,
    Amount { phase: String, species: String },
}

#[derive(Clone, Copy, Debug)]
pub enum Spacing {
    Linear,
    Logarithmic,
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub axis: Axis,
    pub start_si: f64,
    pub end_si: f64,
    pub base_si: f64,
    pub axis_unit: String,
    pub count: usize,
    pub spacing: Spacing,
}

impl Grid {
    pub fn inputs(&self) -> Result<Vec<f64>, Error> {
        let endpoints = [self.start_si, self.end_si];
        if self.count < 2
            || self.axis_unit.is_empty()
            || !self.base_si.is_finite()
            || endpoints.iter().any(|n| {
                !n.is_finite() || (matches!(self.spacing, Spacing::Logarithmic) && *n <= 0.0)
            })
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid sweep grid, unit or baseline",
            ));
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(self.count)
            .map_err(|_| Error::new(ErrorKind::ResourceLimit, "sweep grid allocation"))?;
        for i in 0..self.count {
            let f = i as f64 / (self.count - 1) as f64;
            let value = match self.spacing {
                Spacing::Linear => (1.0 - f) * self.start_si + f * self.end_si,
                Spacing::Logarithmic => {
                    ((1.0 - f) * self.start_si.ln() + f * self.end_si.ln()).exp()
                }
            };
            values.push(value);
        }
        values[0] = self.start_si;
        values[self.count - 1] = self.end_si;
        Ok(values)
    }
}

#[derive(Default)]
pub struct Cancellation(AtomicBool);
impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

pub struct Point {
    pub index: usize,
    pub input_si: f64,
    pub result: Result<CheckedState, Error>,
}

pub struct Sweep {
    pub grid: Grid,
    pub points: Vec<Point>,
    pub workers: usize,
    pub dispatched: usize,
    pub started: usize,
    pub max_in_flight: usize,
    pub wall: Duration,
    pub backend: BackendIdentity,
    pub baseline: ProblemSpec,
    pub memory_budget_bytes: u64,
    baseline_hash: String,
}

impl Sweep {
    /// Call with the current page problem while holding its edit/publication lock.
    pub fn check_revision(&self, current: &ProblemSpec) -> Result<(), Error> {
        if input_hash(current) == self.baseline_hash {
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::Stale,
                "sweep belongs to an earlier problem revision",
            ))
        }
    }
}

fn feed_for_axis(
    spec: &mut ProblemSpec,
    axis: &Axis,
    value: f64,
    catalog: &Catalog,
) -> Result<(), Error> {
    let invalid = |message| Error::new(ErrorKind::InvalidInput, message);
    match axis {
        Axis::Temperature => {
            let t = Temperature::new(value)?;
            if let Target::Tp(_, p) = spec.target {
                spec.target = Target::Tp(t, p);
            } else {
                spec.feed.temperature = t;
            }
        }
        Axis::Pressure => {
            let p = Pressure::new(value)?;
            spec.target = match spec.target {
                Target::Tp(t, _) => Target::Tp(t, p),
                Target::Hp(h, _) => Target::Hp(h, p),
                Target::Sp(s, _) => Target::Sp(s, p),
                _ => {
                    spec.feed.pressure = p;
                    return Ok(());
                }
            };
        }
        Axis::Amount { phase, species } => {
            if value < 0.0 {
                return Err(invalid("negative sweep amount"));
            }
            let amount = Amount::new(value)?;
            let edited = spec
                .feed
                .phases
                .iter_mut()
                .find(|p| p.phase_id == *phase)
                .ok_or_else(|| invalid("missing reactant phase"))?;
            if !catalog
                .species
                .iter()
                .any(|r| r.phase == *phase && r.id == *species)
            {
                return Err(invalid("unknown reactant species"));
            }
            if !spec.feed.streams.is_empty() {
                let mut owners = spec
                    .feed
                    .streams
                    .iter_mut()
                    .filter(|s| s.amounts.contains_key(species));
                let owner = owners
                    .next()
                    .ok_or_else(|| invalid("reactant species has no assigned stream"))?;
                if owners.next().is_some() {
                    return Err(invalid("reactant species is shared by multiple streams"));
                }
                owner.amounts.insert(species.clone(), amount);
            }
            edited.amounts.insert(species.clone(), amount);
        }
        Axis::Phi => {
            let assessment = assess_phi(catalog, &spec.feed)?;
            let streams = assessment.set_phi(value)?;
            let mut totals = SpeciesAmounts::new();
            for stream in &streams {
                for (id, amount) in &stream.amounts {
                    let previous = totals.get(id).map_or(0.0, |n| n.si());
                    totals.insert(id.clone(), Amount::new(previous + amount.si())?);
                }
            }
            for phase in &mut spec.feed.phases {
                for (id, amount) in &mut phase.amounts {
                    *amount = totals.remove(id).unwrap_or(Amount::new(0.0)?);
                }
            }
            if !totals.is_empty() {
                return Err(invalid("scaled stream has no reactant phase assignment"));
            }
            if assessment.status() == PhiStatus::Confirmed {
                spec.feed.streams = streams;
            }
        }
    }
    Ok(())
}

fn cancelled() -> Error {
    Error::new(ErrorKind::Cancelled, "sweep cancelled")
}

fn deadline() -> Error {
    Error::new(
        ErrorKind::NonConverged,
        "Deadline: waited for the current cooperative kernel",
    )
}

/// Current RSS/working set covers this process and any child processes. The
/// optional hot-peak measurement controls admission above the first worker.
pub struct MemoryBudget<'a> {
    pub physical_bytes: u64,
    pub hot_worker_bytes: Option<u64>,
    pub observed_bytes: &'a dyn Fn() -> Option<u64>,
}

impl MemoryBudget<'_> {
    fn limit(&self) -> u64 {
        (self.physical_bytes / 4).min(2 * 1024 * 1024 * 1024)
    }

    fn admit(&self, count: usize, species: usize, worker_slots: usize) -> Result<usize, Error> {
        let result_bytes =
            (count as u64).saturating_mul(4096 + (species as u64).saturating_mul(512));
        let measured = (self.observed_bytes)().ok_or_else(memory_limit)?;
        let available =
            (self.limit() * 4 / 5).saturating_sub(measured.saturating_add(result_bytes));
        let mut slots = 0;
        if available > 0 {
            slots = self
                .hot_worker_bytes
                .filter(|&peak| peak > 0)
                .map_or(1, |peak| (available / peak).min(4) as usize);
        }
        let workers = worker_slots
            .min(slots)
            .min(std::thread::available_parallelism().map_or(1, |n| n.get()));
        if workers == 0 {
            Err(memory_limit())
        } else {
            Ok(workers)
        }
    }
}

fn memory_limit() -> Error {
    Error::new(
        ErrorKind::ResourceLimit,
        "sweep working set exceeds its admission budget",
    )
}
/// Owns one independent backend per worker on the worker's stack. A caller
/// supplies the worker slots admitted by its memory measurements (one on first use).
pub fn run(
    factory: &(dyn BackendFactory + Sync),
    catalog: &Catalog,
    spec: &ProblemSpec,
    grid: Grid,
    worker_slots: usize,
    memory: &MemoryBudget<'_>,
    cancel: &Cancellation,
    mut progress: impl FnMut(usize, usize),
) -> Result<Sweep, Error> {
    verify_blas_environment()?;
    if spec.catalog_hash != catalog.hash {
        return Err(Error::new(ErrorKind::DataMismatch, "sweep catalog differs"));
    }
    let workers = memory.admit(grid.count, catalog.species.len(), worker_slots)?;
    let inputs = grid.inputs()?;
    let backend = factory.identity()?;
    let start = Instant::now();
    let mut points = Vec::new();
    points
        .try_reserve_exact(inputs.len())
        .map_err(|_| Error::new(ErrorKind::ResourceLimit, "sweep result allocation"))?;
    points.extend(
        inputs
            .iter()
            .copied()
            .enumerate()
            .map(|(index, input_si)| Point {
                index,
                input_si,
                result: Err(cancelled()),
            }),
    );
    let (send, receive) = mpsc::sync_channel::<usize>(2 * workers);
    let receive = Mutex::new(receive);
    let (results, completed) = mpsc::channel();
    let (mut dispatched, mut finished) = (0, 0);
    let mut last_progress = start;
    let mut resource_stop = false;
    let resource_exhausted = AtomicBool::new(false);
    let started_points = AtomicUsize::new(0);
    let in_flight = AtomicUsize::new(0);
    let max_in_flight = AtomicUsize::new(0);
    let scheduling_limit = memory.limit() * 4 / 5;
    std::thread::scope(|scope| -> Result<(), Error> {
        for _ in 0..workers {
            let results = results.clone();
            let (receive, axis, inputs) = (&receive, &grid.axis, &inputs);
            let (resource_exhausted, started_points, in_flight, max_in_flight) = (
                &resource_exhausted,
                &started_points,
                &in_flight,
                &max_in_flight,
            );
            scope.spawn(move || {
                let mut session = None;
                loop {
                    let index = match receive.lock().expect("sweep queue lock").recv() {
                        Ok(index) => index,
                        Err(_) => break,
                    };
                    let started = Instant::now();
                    let time_limit = match spec.budget.max_milliseconds {
                        0 => 30_000,
                        n => n.min(30_000),
                    };
                    let timed_out = || started.elapsed() >= Duration::from_millis(time_limit);
                    let mut launched = false;
                    let result = (|| {
                        if cancel.is_cancelled() {
                            return Err(cancelled());
                        }
                        if resource_exhausted.load(Ordering::Acquire) {
                            return Err(memory_limit());
                        }
                        launched = true;
                        started_points.fetch_add(1, Ordering::Relaxed);
                        let active = in_flight.fetch_add(1, Ordering::Relaxed) + 1;
                        max_in_flight.fetch_max(active, Ordering::Relaxed);
                        let mut point = spec.clone();
                        feed_for_axis(&mut point, axis, inputs[index], catalog)?;
                        if session.is_none() {
                            session = Some(factory.open(catalog, spec.solver_policy)?);
                        }
                        let control = SolveControl {
                            budget: Budget {
                                max_milliseconds: time_limit,
                                ..spec.budget
                            },
                            cancelled: &|| {
                                cancel.is_cancelled()
                                    || timed_out()
                                    || resource_exhausted.load(Ordering::Acquire)
                            },
                        };
                        solve_in_session(
                            catalog,
                            &point,
                            session.as_mut().unwrap().as_mut(),
                            &control,
                            started,
                        )
                        .map(|solved| solved.final_state)
                    })();
                    if launched {
                        in_flight.fetch_sub(1, Ordering::Relaxed);
                    }
                    if result
                        .as_ref()
                        .is_err_and(|e| e.kind == ErrorKind::BackendFailure)
                    {
                        session = None;
                    }
                    let result = if cancel.is_cancelled() {
                        Err(cancelled())
                    } else if resource_exhausted.load(Ordering::Acquire) {
                        Err(memory_limit())
                    } else if timed_out() {
                        Err(deadline())
                    } else {
                        result
                    };
                    if results.send((index, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(results);
        let mut send = Some(send);
        let mut outstanding_limit = 3 * workers;
        loop {
            let over_budget =
                (memory.observed_bytes)().is_none_or(|bytes| bytes >= scheduling_limit);
            if over_budget {
                outstanding_limit = 1;
            }
            if over_budget
                && (finished == dispatched
                    || (memory.observed_bytes)().is_none_or(|b| b >= memory.limit()))
            {
                resource_stop = true;
                resource_exhausted.store(true, Ordering::Release);
                send.take();
            }
            if let Some(tx) = &send {
                while dispatched < inputs.len()
                    && dispatched - finished < outstanding_limit
                    && !cancel.is_cancelled()
                    && !over_budget
                {
                    match tx.try_send(dispatched) {
                        Ok(()) => dispatched += 1,
                        Err(mpsc::TrySendError::Full(_)) => break,
                        Err(mpsc::TrySendError::Disconnected(_)) => break,
                    }
                }
                if dispatched == inputs.len() || cancel.is_cancelled() {
                    send.take();
                }
            }
            if send.is_none() && finished == dispatched {
                break;
            }
            let (index, result) = completed
                .recv()
                .map_err(|_| Error::new(ErrorKind::BackendFailure, "sweep workers disconnected"))?;
            points[index].result = result;
            finished += 1;
            if last_progress.elapsed() >= Duration::from_millis(100) {
                progress(finished, inputs.len());
                last_progress = Instant::now();
            }
        }
        Ok(())
    })?;
    if resource_stop {
        for point in &mut points[dispatched..] {
            point.result = Err(memory_limit());
        }
    }
    Ok(Sweep {
        grid,
        points,
        workers,
        dispatched,
        started: started_points.load(Ordering::Relaxed),
        max_in_flight: max_in_flight.load(Ordering::Relaxed),
        wall: start.elapsed(),
        backend,
        baseline: spec.clone(),
        memory_budget_bytes: memory.limit(),
        baseline_hash: input_hash(spec),
    })
}
