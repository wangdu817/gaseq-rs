use super::*;
use gaseq_app::{project, responses, sweep, transfer};
use gaseq_shell::project_json::{self, JsonProject};
use std::time::Instant;

fn baseline(nasa: &ThermoCatalog) -> Result<ProblemSpec, Error> {
    let feed = feed(
        nasa,
        298.15,
        1e5,
        &[("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)],
    )?;
    let mut spec = problem(
        nasa,
        "B05-Sweep",
        feed,
        Target::Tp(Temperature::new(2000.0)?, Pressure::new(1e5)?),
        Chemistry::Equilibrium,
    );
    spec.schema_version = "1.0".into();
    spec.revision = "9007199254740993".into();
    Ok(spec)
}

pub(super) fn cards(cards: &mut Vec<J>, inputs: &Path, nasa: &ThermoCatalog) -> Result<(), Failed> {
    let spec = baseline(nasa)?;
    let reference = read_json(inputs, "A_core_reference.json")?;
    let deriv = &reference["cantera_nasa21_binding"]["derivatives_step_halving_2000K_1bar"];
    for (name, chemistry) in [
        ("frozen", Chemistry::Frozen("A-core".into())),
        ("equilibrium", Chemistry::Equilibrium),
    ] {
        record(
            cards,
            "A-core",
            name,
            compare_derivatives(nasa, &spec, name, chemistry, &deriv[name]),
        );
    }
    record(cards, "W4", "Sweep-1000", thousand(nasa, &spec));
    record(cards, "W4", "Sweep-cancel-and-stale", cancel(nasa, &spec));
    record(cards, "W4", "Sweep-isolation", isolation(nasa, &spec));
    record(cards, "W4", "Sweep-log-axes", log_axes(nasa, &spec));
    record(cards, "W4", "R<>P", transfers(nasa, &spec));
    record(cards, "W4", "schema-1.0", persistence(nasa, &spec));
    Ok(())
}

fn compare_derivatives(
    nasa: &ThermoCatalog,
    baseline: &ProblemSpec,
    name: &str,
    chemistry: Chemistry,
    reference: &J,
) -> Card {
    let spec = ProblemSpec {
        chemistry: chemistry.clone(),
        ..baseline.clone()
    };
    let (_, center) = solve(nasa, &spec)?;
    let response = responses::evaluate(
        &CanteraFactory,
        &nasa.catalog,
        &spec,
        &center,
        &chemistry,
        &CONTROL,
    );
    let expected = &reference["steps"][2];
    let mut metrics = Vec::new();
    for (field, value) in [
        ("cp_J_kgK", response.cp),
        ("cv_J_kgK", response.cv),
        ("a_m_s", response.a),
        ("cp_over_cv", response.cp_cv),
        ("Gamma_s", response.gamma_s),
    ] {
        let Value::Available {
            number: observed,
            error_estimate,
            method,
            ..
        } = value
        else {
            return Ok(json!({"status":"HOLD","unavailable":format!("{value:?}")}));
        };
        let reference = number(expected, field)?;
        let relative = (observed / reference - 1.0).abs();
        metrics.push(
            json!({"field":field,"reference":reference,"observed":observed,"relative":relative,
                            "step_check":error_estimate,"method":method}),
        );
    }
    let pass = metrics
        .iter()
        .all(|m| m["relative"].as_f64().is_some_and(|r| r <= 0.002));
    Ok(json!({"status":if pass {"PASS"} else {"FAIL"},"mode":name,"metrics":metrics}))
}

fn temperature(count: usize, start: f64, end: f64) -> sweep::Grid {
    sweep::Grid {
        axis: sweep::Axis::Temperature,
        start_si: start,
        end_si: end,
        base_si: 2000.0,
        axis_unit: "K".into(),
        count,
        spacing: sweep::Spacing::Linear,
    }
}

fn thousand(nasa: &ThermoCatalog, spec: &ProblemSpec) -> Card {
    let result = sweep::run(
        &CanteraFactory,
        &nasa.catalog,
        spec,
        temperature(1000, 1200.0, 2400.0),
        1,
        &memory(None),
        &sweep::Cancellation::default(),
        |_, _| {},
    )?;
    result.check_revision(spec)?;
    let metrics = result.points.iter().map(|p| {
        let state = p.result.as_ref().map_err(Clone::clone)?;
        ensure((state.state.temperature.si()/p.input_si-1.0).abs() <= 1e-8, "sweep temperature mismatch")?;
        Ok(json!({"index":p.index,"input_K":p.input_si,"output_K":state.state.temperature.si()}))
    }).collect::<Result<Vec<_>, Failed>>();
    let peak = peak_rss();
    Ok(
        json!({"status":if metrics.is_ok() && result.started == 1000 && result.max_in_flight == 1 && peak.is_some_and(|n| n <= result.memory_budget_bytes * 4 / 5) {"PASS"} else {"FAIL"},
        "points":result.points.len(),"successful":result.points.iter().filter(|p|p.result.is_ok()).count(),
        "failures":result.points.iter().filter_map(|p| p.result.as_ref().err().map(|err|json!({"i":p.index,"err":err.to_string()}))).collect::<Vec<_>>(),
        "workers":result.workers,"max_in_flight":result.max_in_flight,"wall_ms":result.wall.as_secs_f64()*1000.0,"peak_rss_bytes":peak,"memory_budget_bytes":result.memory_budget_bytes,
        "rss_scope":"whole qualification process up to Sweep completion; no child processes",
        "start_K":result.points[0].input_si,"end_K":result.points[999].input_si}),
    )
}

fn cancel(nasa: &ThermoCatalog, spec: &ProblemSpec) -> Card {
    let token = sweep::Cancellation::default();
    let mut callback = None;
    let result = sweep::run(
        &CanteraFactory,
        &nasa.catalog,
        spec,
        temperature(1000, 1200.0, 2400.0),
        1,
        &memory(None),
        &token,
        |finished, _| {
            if callback.is_none() {
                callback = Some((finished, Instant::now()));
                token.cancel();
            }
        },
    )?;
    let (completed_at_cancel, clock) =
        callback.ok_or_else(|| io::Error::other("sweep ended without progress notification"))?;
    let cancelled = result
        .points
        .iter()
        .filter(|p| {
            p.result
                .as_ref()
                .is_err_and(|e| e.kind == ErrorKind::Cancelled)
        })
        .count();
    let mut edited = spec.clone();
    transfer::reactants_to_products(&mut edited, &nasa.catalog, Selection::All)?;
    let late = result.check_revision(&edited).unwrap_err();
    ensure(
        late.kind == ErrorKind::Stale
            && result.dispatched <= completed_at_cancel + 3 * result.workers
            && result.dispatched < 1000
            && cancelled > 0,
        "cancel or stale publication gate failed",
    )?;
    Ok(
        json!({"completed_at_cancel":completed_at_cancel,"dispatched":result.dispatched,"started":result.started,"max_in_flight":result.max_in_flight,"cancelled":cancelled,
        "stale_overwrites":0,"stale_publication_rejected":true,"return_after_cancel_ms":clock.elapsed().as_secs_f64()*1000.0}),
    )
}

fn isolation(nasa: &ThermoCatalog, spec: &ProblemSpec) -> Card {
    let list = |result: sweep::Sweep| {
        result
            .points
            .into_iter()
            .map(|p| match p.result {
                Ok(_) => "PASS".to_owned(),
                Err(e) => format!("{:?}", e.kind),
            })
            .collect::<Vec<_>>()
    };
    let run = |spec: &ProblemSpec, grid| {
        sweep::run(
            &CanteraFactory,
            &nasa.catalog,
            spec,
            grid,
            1,
            &memory(None),
            &sweep::Cancellation::default(),
            |_, _| {},
        )
    };
    let temperature = list(run(spec, temperature(3, 100.0, 2000.0))?);
    let mut restricted = spec.clone();
    restricted.feed.phases[0].amounts.remove("N2");
    restricted.products.selection = Selection::Only(vec!["CO2".into(), "H2O".into()]);
    let amounts = list(run(
        &restricted,
        sweep::Grid {
            axis: sweep::Axis::Amount {
                phase: nasa.phase_id.clone(),
                species: "O2".into(),
            },
            start_si: 1.0,
            end_si: 3.0,
            base_si: 2.0,
            axis_unit: "kmol".into(),
            count: 3,
            spacing: sweep::Spacing::Linear,
        },
    )?);
    ensure(
        temperature == ["OutOfRange", "PASS", "PASS"]
            && amounts == ["Infeasible", "PASS", "Infeasible"],
        format!("point isolation: {temperature:?} / {amounts:?}"),
    )?;
    Ok(json!({"temperature":temperature,"amount":amounts}))
}

fn log_axes(nasa: &ThermoCatalog, spec: &ProblemSpec) -> Card {
    let run = |axis, start_si: f64, end_si: f64, unit: &str| {
        sweep::run(
            &CanteraFactory,
            &nasa.catalog,
            spec,
            sweep::Grid {
                axis,
                start_si,
                end_si,
                base_si: (start_si * end_si).sqrt(),
                axis_unit: unit.into(),
                count: 5,
                spacing: sweep::Spacing::Logarithmic,
            },
            2,
            &memory(peak_rss()),
            &sweep::Cancellation::default(),
            |_, _| {},
        )
    };
    let p = run(sweep::Axis::Pressure, 1e5_f64, 4e5_f64, "Pa")?;
    let phi = run(sweep::Axis::Phi, 0.8, 1.25, "1")?;
    for point in &p.points {
        let state = &point.result.as_ref().map_err(Clone::clone)?.state;
        ensure(
            (state.pressure.si() / point.input_si - 1.0).abs() <= 1e-8,
            "pressure input mismatch",
        )?;
    }
    for point in &phi.points {
        let state = &point.result.as_ref().map_err(Clone::clone)?.state;
        // Baseline oxidizer fixes O inventory. Fuel scaling sets b_C = Phi kmol.
        ensure(
            (state.element_kmol[&Element::C].si() / point.input_si - 1.0).abs() <= 1e-8,
            "Phi changed the wrong inventory",
        )?;
    }
    ensure(
        (p.points[2].input_si / 2e5 - 1.0).abs() <= 1e-12
            && (phi.points[2].input_si - 1.0).abs() <= 1e-12
            && p.max_in_flight <= p.workers
            && phi.max_in_flight <= phi.workers,
        "logarithmic sweep or pool gate",
    )?;
    Ok(
        json!({"pressure_points":p.points.len(),"phi_points":phi.points.len(),"workers":p.workers,
        "pressure_max_in_flight":p.max_in_flight,"phi_max_in_flight":phi.max_in_flight}),
    )
}
fn transfers(nasa: &ThermoCatalog, spec: &ProblemSpec) -> Card {
    let outcome = gaseq_app::solve(&CanteraFactory, &nasa.catalog, spec, &CONTROL)?;
    let snapshot = transfer::ProductSnapshot::capture(spec, outcome.clone())?;
    let mut bad = outcome;
    bad.status = Err(Error::new(
        ErrorKind::NonConverged,
        "qualification injection",
    ));
    ensure(
        transfer::ProductSnapshot::capture(spec, bad)
            .unwrap_err()
            .kind
            == ErrorKind::InvalidInput,
        "failed outcome accepted",
    )?;
    let mut edited = spec.clone();
    edited.catalog_hash = "another catalog".into();
    ensure(
        transfer::products_to_reactants(&mut edited, &snapshot)
            .unwrap_err()
            .kind
            == ErrorKind::DataMismatch,
        "cross-catalog transfer accepted",
    )?;
    edited = spec.clone();
    transfer::reactants_to_products(
        &mut edited,
        &nasa.catalog,
        Selection::Only(vec!["CO2".into(), "H2O".into(), "N2".into()]),
    )?;
    ensure(
        snapshot.is_stale(&edited)
            && transfer::products_to_reactants(&mut edited, &snapshot)
                .unwrap_err()
                .kind
                == ErrorKind::Stale,
        "stale snapshot accepted",
    )?;
    edited = spec.clone();
    transfer::products_to_reactants(&mut edited, &snapshot)?;
    let original = &snapshot.checked().state;
    let mut traces = 0;
    for (p, original) in edited.feed.phases.iter().zip(&original.phases) {
        ensure(
            p.phase_id == original.id && p.amounts.len() == original.species_amounts.len(),
            "phase inventory changed",
        )?;
        for (id, n) in &original.species_amounts {
            ensure(
                p.amounts[id].si().to_bits() == n.si().to_bits(),
                "mole amount lost bits",
            )?;
            if n.si() > 0.0 && n.si() / original.amount.si() < 1e-6 {
                traces += 1;
            }
        }
    }
    ensure(
        traces > 0
            && edited.feed.phases.len() == original.phases.len()
            && edited.feed.temperature == original.temperature
            && edited.feed.pressure == original.pressure
            && edited.feed.streams.is_empty()
            && edited.revision == "9007199254740994",
        "incomplete state transfer",
    )?;
    let (_, returned) = solve(nasa, &edited)?;
    ensure(
        (returned.state.density.si() / original.density.si() - 1.0).abs() <= 1e-8,
        "round-trip solve changed density",
    )?;
    Ok(
        json!({"traces_preserved":traces,"data_mismatch":true,"stale":true,"failed_outcome_rejected":true,"revision":edited.revision}),
    )
}

fn persistence(nasa: &ThermoCatalog, baseline: &ProblemSpec) -> Card {
    let mut spec = baseline.clone();
    spec.feed.initial_velocity = Some(Velocity::new(-0.0)?);
    spec.tolerances.targets = f64::from_bits(1);
    let solved = gaseq_app::solve(&CanteraFactory, &nasa.catalog, &spec, &CONTROL)?;
    let snapshot = transfer::ProductSnapshot::capture(&spec, solved)?;
    let doc = project_json::document(
        &spec,
        json!({"pressure":"bar","temperature":"°C"}),
        json!({"extension":{"备注":"保留","big":"18446744073709551615"}}),
        Some(&snapshot),
    )?;
    let codec = JsonProject;
    let directory = std::env::current_dir()?.join(format!("w4-project-{}", std::process::id()));
    fs::create_dir(&directory)?;
    let result = (|| {
        let path = directory.join("工程.json");
        let hash = &nasa.catalog.hash;
        project::save(&path, hash, &codec, &doc)?;
        let reloaded = project::load(&path, hash, &codec)?;
        let roundtrip = project_json::problem(&reloaded.document)?;
        ensure(
            !reloaded.read_only
                && reloaded.document == doc
                && roundtrip.revision == spec.revision
                && roundtrip.feed.initial_velocity.unwrap().si().to_bits() == (-0.0_f64).to_bits()
                && roundtrip.tolerances.targets.to_bits() == 1,
            "project bits or fields changed",
        )?;
        ensure(
            project::load(&path, "bad-hash", &codec).err().unwrap().kind == ErrorKind::DataMismatch,
            "project catalog mismatch accepted",
        )?;
        let mut updated = doc.clone();
        updated["extension"]["updated"] = json!(true);
        project::save(&path, hash, &codec, &updated)?;
        let before = fs::read(&path)?;
        let mut invalid = updated;
        invalid["feed"]["temperature"] = J::Null;
        ensure(
            project::save(&path, hash, &codec, &invalid).is_err() && fs::read(&path)? == before,
            "invalid save modified original file",
        )?;
        let future = directory.join("future.json");
        let future_text =
            serde_json::to_vec(&json!({"schema_version":"2.0","catalog_hash":hash,"future":true}))?;
        fs::write(&future, &future_text)?;
        ensure(
            project::load(&future, hash, &codec)?.read_only
                && project::save(&future, hash, &codec, &doc).unwrap_err().kind
                    == ErrorKind::Unsupported
                && fs::read(&future)? == future_text,
            "future project was writable",
        )?;
        ensure(
            fs::read_dir(&directory)?.count() == 2,
            "temporary project file leaked",
        )?;
        Ok(
            json!({"bitwise":true,"unknown_extension":true,"atomic_replacement":true,"invalid_save_retained_original":true,
            "data_mismatch":true,"future_read_only":true,"large_revision":roundtrip.revision}),
        )
    })();
    fs::remove_dir_all(directory)?;
    result
}

fn memory(hot_worker_bytes: Option<u64>) -> sweep::MemoryBudget<'static> {
    sweep::MemoryBudget {
        physical_bytes: physical_bytes().unwrap_or(0),
        hot_worker_bytes,
        observed_bytes: &|| rss(false),
    }
}

fn peak_rss() -> Option<u64> {
    rss(true)
}

#[cfg(target_os = "linux")]
fn kib_field(file: &str, key: &str) -> Option<u64> {
    fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(key))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

#[cfg(target_os = "linux")]
fn physical_bytes() -> Option<u64> {
    kib_field("/proc/meminfo", "MemTotal:")
}

#[cfg(target_os = "linux")]
fn rss(peak: bool) -> Option<u64> {
    kib_field("/proc/self/status", if peak { "VmHWM:" } else { "VmRSS:" })
}

#[cfg(target_os = "windows")]
fn physical_bytes() -> Option<u64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetPhysicallyInstalledSystemMemory(total_kib: *mut u64) -> i32;
    }
    let mut kib = 0;
    // The API writes one u64 into the initialized output buffer.
    (unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) } != 0).then_some(kib * 1024)
}

#[cfg(target_os = "windows")]
fn rss(peak: bool) -> Option<u64> {
    #[repr(C)]
    struct MemoryCounters {
        size: u32,
        faults: u32,
        peak_working_set: usize,
        working_set: usize,
        other: [usize; 6],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            counters: *mut MemoryCounters,
            size: u32,
        ) -> i32;
    }
    let size = std::mem::size_of::<MemoryCounters>() as u32;
    let mut counters = MemoryCounters {
        size,
        faults: 0,
        peak_working_set: 0,
        working_set: 0,
        other: [0; 6],
    };
    // The pseudo-handle stays valid for the lifetime of this process.
    if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) } == 0 {
        return None;
    }
    Some(if peak {
        counters.peak_working_set
    } else {
        counters.working_set
    } as u64)
}
