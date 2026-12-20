use super::*;
use std::{process::ExitCode, time::Instant};

const BLOCK: usize = 500;
const WARMUP: usize = 2_000;
const MODES: [&str; 5] = ["TP", "HP", "UV", "SP", "SV_CR10"];

#[cfg(target_os = "windows")]
fn resources() -> io::Result<(usize, usize)> {
    use std::ffi::c_void;
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            size: u32,
        ) -> i32;
        fn GetProcessHandleCount(process: *mut c_void, count: *mut u32) -> i32;
    }
    let mut counters = std::mem::MaybeUninit::<ProcessMemoryCounters>::uninit();
    let size = std::mem::size_of::<ProcessMemoryCounters>() as u32;
    let mut handles = 0;
    // The pseudo-handle remains valid for the current process and requires no close.
    unsafe {
        let process = GetCurrentProcess();
        if K32GetProcessMemoryInfo(process, counters.as_mut_ptr(), size) == 0
            || GetProcessHandleCount(process, &mut handles) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok((
            counters.assume_init().working_set_size / 1024,
            handles as usize,
        ))
    }
}

#[cfg(target_os = "linux")]
fn resources() -> io::Result<(usize, usize)> {
    let status = fs::read_to_string("/proc/self/status")?;
    let rss = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.trim().strip_suffix(" kB"))
        .and_then(|value| value.trim().parse().ok())
        .ok_or_else(|| io::Error::other("missing VmRSS in /proc/self/status"))?;
    let count =
        fs::read_dir("/proc/self/fd")?.try_fold(0usize, |count, entry| entry.map(|_| count + 1))?;
    // Account for the descriptor opened by read_dir itself.
    Ok((rss, count - 1))
}

struct Sample {
    iter: usize,
    rss: usize,
    count: usize,
    elapsed_ms: u128,
}

impl Sample {
    fn read(iter: usize, start: Instant) -> io::Result<Self> {
        let (rss, count) = resources()?;
        Ok(Self {
            iter,
            rss,
            count,
            elapsed_ms: start.elapsed().as_millis(),
        })
    }
}

fn fixtures(catalog: &ThermoCatalog) -> Result<[ProblemSpec; 5], Failed> {
    // A fresh native upstream session is constructed and dropped for each block.
    let first = feed(
        catalog,
        298.15,
        100_000.0,
        &[("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)],
    )?;
    let upstream = initial(catalog, &first)?;
    let targets = [
        Target::Tp(Temperature::new(2000.0)?, upstream.pressure),
        Target::Hp(upstream.enthalpy, upstream.pressure),
        Target::Uv(upstream.internal_energy, upstream.specific_volume),
        Target::Sp(
            upstream.entropy,
            Pressure::new(upstream.pressure.si() * 2.0)?,
        ),
        Target::Sv(
            upstream.entropy,
            SpecificVolume::new(upstream.specific_volume.si() / 10.0)?,
        ),
    ];
    Ok(std::array::from_fn(|idx| {
        problem(
            catalog,
            MODES[idx],
            first.clone(),
            targets[idx].clone(),
            Chemistry::Equilibrium,
        )
    }))
}

pub(crate) fn run(count: usize, inputs: &Path) -> Result<ExitCode, Failed> {
    ensure(count > 0, "iteration count must be positive")?;
    let identity = CanteraFactory.identity()?;
    ensure(
        identity.version == "3.2.0",
        "G4 requires runtime Cantera 3.2.0",
    )?;
    let catalog = ThermoCatalog::load(inputs.join("nasa21_gas.yaml"))?;
    let started = Instant::now();
    let mut samples = vec![Sample::read(0, started)?];
    let mut failures = 0;
    let mut examples = Vec::new();
    let mut attempted = [0; 5];
    for offset in (0..count).step_by(BLOCK) {
        let specs = fixtures(&catalog)?;
        let end = offset.saturating_add(BLOCK).min(count);
        for iter in offset..end {
            let idx = iter % MODES.len();
            attempted[idx] += 1;
            // The application opens and drops the native backend on every solve.
            if let Err(err) = solve(&catalog, &specs[idx]) {
                failures += 1;
                if examples.len() < 10 {
                    examples.push(
                        json!({"iter": iter + 1, "mode": MODES[idx], "error": err.to_string()}),
                    );
                }
            }
        }
        drop(specs);
        samples.push(Sample::read(end, started)?);
    }
    let warm = samples
        .iter()
        .filter(|sample| sample.iter >= WARMUP)
        .collect::<Vec<_>>();
    let stats = if let [first, _, ..] = warm.as_slice() {
        let last = warm.last().unwrap();
        let n = warm.len() as f64;
        let mean_x = warm.iter().map(|s| s.iter as f64 / 1000.0).sum::<f64>() / n;
        let mean_y = warm.iter().map(|s| s.rss as f64).sum::<f64>() / n;
        let (cov, var) = warm.iter().fold((0.0, 0.0), |(cov, var), s| {
            let x = s.iter as f64 / 1000.0 - mean_x;
            (cov + x * (s.rss as f64 - mean_y), var + x * x)
        });
        Some((
            (last.rss as f64 - first.rss as f64) / 1024.0,
            cov / var,
            last.count as i64 - first.count as i64,
        ))
    } else {
        None
    };
    let pass = failures == 0 && stats.is_some_and(|(delta, _, counts)| delta < 5.0 && counts <= 4);
    let final_rising = warm
        .windows(3)
        .last()
        .is_some_and(|tail| tail[0].rss < tail[1].rss && tail[1].rss < tail[2].rss);
    let spec_hold = final_rising
        && stats.is_some_and(|(delta, _, _)| delta * 1024.0 > warm[0].rss as f64 * 0.05);
    let receipt = json!({
        "schema": "gaseq.g4.leak.v1",
        "status": if pass { "PASS" } else { "FAIL" },
        "spec_trend_check": if stats.is_none() || spec_hold { "HOLD" } else { "PASS" },
        "platform": std::env::consts::OS,
        "version": identity.version,
        "git_commit": identity.git_commit,
        "catalog_hash": catalog.catalog.hash,
        "lang": std::env::var("LANG").ok(),
        "lc_all": std::env::var("LC_ALL").ok(),
        "iterations": count,
        "counts_by_mode": BTreeMap::from_iter(MODES.into_iter().zip(attempted)),
        "block_backend_instances": count.div_ceil(BLOCK),
        "warmup_iter": WARMUP,
        "sample_every": BLOCK,
        "samples": samples.iter().map(|s| json!({
            "iter": s.iter, "rss_kib": s.rss, "handles_or_fds": s.count, "elapsed_ms": s.elapsed_ms,
        })).collect::<Vec<_>>(),
        "warm_rss_delta_mib": stats.map(|s| s.0),
        "rss_slope_kib_per_1k": stats.map(|s| s.1),
        "handle_or_fd_delta": stats.map(|s| s.2),
        "solve_failures": failures,
        "first_failures": examples,
    });
    println!("{}", serde_json::to_string_pretty(&receipt)?);
    Ok(if pass && !spec_hold {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
