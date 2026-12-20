use gaseq_domain::*;
use std::time::Instant;

const CONSERVATION_LIMIT: f64 = 1e-6;

fn convergence(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::NonConverged, message)
}

struct Evaluator<'a, 'b> {
    gas: &'a mut dyn WaveThermo,
    control: &'a SolveControl<'b>,
    start: Instant,
    used: u32,
}

impl<'a, 'b> Evaluator<'a, 'b> {
    fn new(gas: &'a mut dyn WaveThermo, control: &'a SolveControl<'b>) -> Self {
        Self {
            gas,
            control,
            start: Instant::now(),
            used: 0,
        }
    }

    fn evaluate(
        &mut self,
        seed: &std::collections::BTreeMap<String, f64>,
        point: WaveThermoPoint,
        frozen: bool,
    ) -> Result<GasWaveState, Error> {
        if (self.control.cancelled)() {
            return Err(Error::new(ErrorKind::Cancelled, "wave solve cancelled"));
        }
        let budget = self.control.budget;
        if self.used >= budget.max_evaluations
            || (budget.max_milliseconds > 0
                && self.start.elapsed().as_millis() >= u128::from(budget.max_milliseconds))
        {
            return Err(Error::new(
                ErrorKind::ResourceLimit,
                "wave solve budget exhausted",
            ));
        }
        self.used += 1;
        self.gas.evaluate_wave_gas(seed, point, frozen)
    }

    fn upstream(&mut self, feed: &FeedState) -> Result<GasWaveState, Error> {
        let [phase] = feed.phases.as_slice() else {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "expected one gas feed phase",
            ));
        };
        if phase.phase_id != self.gas.gas_phase()
            || feed.initial_velocity.is_some_and(|u| u.si() != 0.0)
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "wave feed must be the selected gas at rest",
            ));
        }
        let amounts = phase
            .amounts
            .iter()
            .map(|(id, amount)| (id.clone(), amount.si()))
            .collect();
        self.evaluate(
            &amounts,
            WaveThermoPoint::Tp(feed.temperature.si(), feed.pressure.si()),
            true,
        )
    }

    fn sound_speed(&mut self, state: &GasWaveState, frozen: bool) -> Result<f64, Error> {
        if frozen {
            return Ok(state.a_frozen_m_s);
        }
        let mut derivative = |epsilon: f64| {
            let p = state.p_pa;
            let mut density = |factor| {
                self.evaluate(
                    &state.mole_fractions,
                    WaveThermoPoint::Sp(state.s_j_kg_k, p * factor),
                    false,
                )
                .map(|point| point.rho_kg_m3)
            };
            let delta_rho = density(1.0 + epsilon)? - density(1.0 - epsilon)?;
            let a_squared = 2.0 * p * epsilon / delta_rho;
            if !a_squared.is_finite() || a_squared <= 0.0 {
                return Err(Error::new(
                    ErrorKind::DerivativeUndefined,
                    "nonpositive SP sound speed",
                ));
            }
            Ok(a_squared.sqrt())
        };
        let a = derivative(4e-4)?;
        let fine = derivative(2e-4)?;
        if (a / fine - 1.0).abs() > 2e-5 {
            return Err(Error::new(
                ErrorKind::DerivativeUndefined,
                "SP sound speed step did not converge",
            ));
        }
        Ok(fine)
    }
}

fn recoverable(error: &Error) -> bool {
    matches!(error.kind, ErrorKind::OutOfRange | ErrorKind::NonConverged)
}

fn relative(a: f64, b: f64, floor: f64) -> f64 {
    (a - b).abs() / a.abs().max(b.abs()).max(floor)
}

fn shock_state(
    first: &GasWaveState,
    next: GasWaveState,
    d: f64,
    u_first: f64,
    u_next: f64,
    sound: f64,
) -> Result<ShockState, Error> {
    let w1 = d - u_first;
    let w2 = d - u_next;
    let residuals = JumpResiduals {
        mass: relative(first.rho_kg_m3 * w1, next.rho_kg_m3 * w2, 1.0),
        momentum: relative(
            first.p_pa + first.rho_kg_m3 * w1 * w1,
            next.p_pa + next.rho_kg_m3 * w2 * w2,
            1.0,
        ),
        energy: relative(
            first.h_j_kg + 0.5 * w1 * w1,
            next.h_j_kg + 0.5 * w2 * w2,
            1.0e3,
        ),
    };
    if next.p_pa <= first.p_pa
        || next.rho_kg_m3 <= first.rho_kg_m3
        || next.s_j_kg_k + 1e-7 < first.s_j_kg_k
        || w1 * w2 <= 0.0
        || residuals.max() >= CONSERVATION_LIMIT
    {
        return Err(convergence(format!(
            "inadmissible compressive jump or RH residual: {residuals:?}"
        )));
    }
    Ok(ShockState {
        gas: next,
        wave_speed_lab_m_s: d,
        u_lab_m_s: u_next,
        u_wave_frame_m_s: w2,
        a_m_s: sound,
        mach_wave_frame: w2.abs() / sound,
        residuals,
    })
}

fn normal_shock_compression(gamma: f64, m: f64) -> f64 {
    2.0 * (1.0 - 1.0 / (m * m)) / (gamma + 1.0)
}

fn bracket_root(
    (mut left, mut fl): (f64, f64),
    (mut right, mut fr): (f64, f64),
    mut evaluate: impl FnMut(f64) -> Result<f64, Error>,
) -> Result<f64, Error> {
    for _ in 0..95 {
        if fl.abs() <= 1e-11 {
            return Ok(left);
        }
        if fr.abs() <= 1e-11 {
            return Ok(right);
        }
        let mid = 0.5 * (left + right);
        let secant = left + (right - left) * (fl / (fl - fr));
        let margin = 0.1 * (right - left);
        let x = if (left + margin..right - margin).contains(&secant) {
            secant
        } else {
            mid
        };
        if x <= left || x >= right {
            break;
        }
        let fx = evaluate(x)?;
        if fx.is_sign_positive() == fl.is_sign_positive() {
            (left, fl) = (x, fx);
        } else {
            (right, fr) = (x, fx);
        }
    }
    Err(convergence(
        "bracketed wave iteration did not reach the RH tolerance",
    ))
}

fn scan_compression(
    mut sample: impl FnMut(f64) -> Result<f64, Error>,
    guess: f64,
) -> Result<(Vec<f64>, bool), Error> {
    let mut grid: Vec<f64> = (1..=256).map(|i| f64::from(i) / 257.0).collect();
    grid.extend([1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 0.999, 0.9999]);
    if (0.0..1.0).contains(&guess) {
        grid.extend(
            [0.5 * guess, 0.9 * guess, guess, 1.1 * guess, 1.5 * guess]
                .into_iter()
                .filter(|z| (0.0..1.0).contains(z)),
        );
    }
    grid.sort_by(f64::total_cmp);
    grid.dedup();
    let mut previous: Option<(f64, f64)> = None;
    let mut roots = Vec::new();
    let mut complete = true;
    for z in grid {
        let value = match sample(z) {
            Ok(value) => value,
            Err(error) if recoverable(&error) => {
                previous = None;
                complete = false;
                continue;
            }
            Err(error) => return Err(error),
        };
        if let Some(left) = previous {
            if left.1.is_sign_positive() != value.is_sign_positive() {
                match bracket_root(left, (z, value), &mut sample) {
                    Ok(root) => roots.push(root),
                    Err(error) if recoverable(&error) => complete = false,
                    Err(error) => return Err(error),
                }
            }
        }
        previous = Some((z, value));
    }
    Ok((roots, complete))
}

enum Wave {
    Incident { speed: f64 },
    Reflection { particle: f64 },
}

impl Wave {
    /// Returns pressure, enthalpy, signed lab wave speed, and lab velocities across the wave.
    fn jump(&self, first: &GasWaveState, z: f64) -> (f64, f64, f64, f64, f64) {
        let (d, u1, u2) = match *self {
            Self::Incident { speed } => (speed, 0.0, speed * z),
            Self::Reflection { particle } => (particle - particle / z, particle, 0.0),
        };
        let w = d - u1;
        let dp = first.rho_kg_m3 * w * w * z;
        (
            first.p_pa + dp,
            first.h_j_kg + w * w * z * (1.0 - 0.5 * z),
            d,
            u1,
            u2,
        )
    }
}

fn compressive_wave(
    evaluator: &mut Evaluator<'_, '_>,
    first: &GasWaveState,
    wave: Wave,
    guess: f64,
    frozen: bool,
    branch: Branch,
) -> Result<ShockState, Error> {
    let mut at = |z| {
        let (p, h, _, _, _) = wave.jump(first, z);
        evaluator.evaluate(&first.mole_fractions, WaveThermoPoint::Hp(h, p), frozen)
    };
    let (roots, complete) = scan_compression(
        |z| Ok(first.rho_kg_m3 / at(z)?.rho_kg_m3 - (1.0 - z)),
        guess,
    )?;
    let mut choices = Vec::new();
    for z in roots {
        // At z=0 the unchanged state satisfies the jump. Exclude roundoff roots.
        if z < 1e-7 {
            continue;
        }
        let (p, h, d, u1, u2) = wave.jump(first, z);
        let next = evaluator.evaluate(&first.mole_fractions, WaveThermoPoint::Hp(h, p), frozen)?;
        let a = evaluator.sound_speed(&next, frozen)?;
        let candidate = shock_state(first, next, d, u1, u2, a)?;
        let matches = match branch {
            Branch::Strong => candidate.mach_wave_frame < 1.0,
            Branch::Weak => candidate.mach_wave_frame > 1.0,
        };
        if matches {
            choices.push(candidate);
        }
    }
    match choices.len() {
        1 => Ok(choices.remove(0)),
        0 if complete => Err(convergence(
            "no admissible requested branch on sampled compression line",
        )),
        0 => Err(convergence(
            "no admissible requested branch; compression line contains unevaluated states",
        )),
        _ => Err(Error::new(
            ErrorKind::NonUnique,
            "multiple admissible shocks on requested branch",
        )),
    }
}

pub fn solve_shock(
    gas: &mut dyn WaveThermo,
    request: &ShockRequest,
    control: &SolveControl<'_>,
) -> Result<ShockResult, Error> {
    let mut evaluator = Evaluator::new(gas, control);
    let first = evaluator.upstream(&request.feed)?;
    let u1 = match request.speed {
        WaveSpeed::Mach(mach) => mach * first.a_frozen_m_s,
        WaveSpeed::Speed(velocity) => velocity.si(),
    };
    let m = u1 / first.a_frozen_m_s;
    if !m.is_finite() || m <= 1.0 {
        return Err(Error::new(
            ErrorKind::NoPhysicalBranch,
            "incident speed must exceed the upstream frozen sound speed",
        ));
    }
    let gamma = first.rho_kg_m3 * first.a_frozen_m_s.powi(2) / first.p_pa;
    let incident = match compressive_wave(
        &mut evaluator,
        &first,
        Wave::Incident { speed: u1 },
        normal_shock_compression(gamma, m),
        request.frozen,
        request.branch,
    ) {
        Ok(state) => state,
        Err(error) if !request.frozen && error.kind == ErrorKind::NonConverged => {
            // Establish the minimum on the independently sampled equilibrium Hugoniot.
            match cj(&mut evaluator, &first) {
                Ok(cj) if u1 < cj.d_cj_m_s * (1.0 - 1e-4) => {
                    return Err(Error::new(
                        ErrorKind::NoPhysicalBranch,
                        format!(
                            "incident speed {u1:.6} m/s below equilibrium compression minimum {:.6} m/s",
                            cj.d_cj_m_s
                        ),
                    ));
                }
                Err(cause)
                    if !recoverable(&cause)
                        && cause.kind != ErrorKind::DerivativeUndefined
                        && cause.kind != ErrorKind::NonUnique =>
                {
                    return Err(cause);
                }
                _ => return Err(error),
            }
        }
        Err(error) => return Err(error),
    };
    let reflected = if request.compute_reflected {
        Some(compressive_wave(
            &mut evaluator,
            &incident.gas,
            Wave::Reflection {
                particle: incident.u_lab_m_s,
            },
            0.5,
            request.frozen,
            Branch::Strong,
        )?)
    } else {
        None
    };
    Ok(ShockResult {
        incident,
        reflected,
        branch: request.branch,
        u1_m_s: u1,
        mach1: m,
    })
}

#[derive(Clone)]
struct HugoniotPoint {
    gas: GasWaveState,
    z: f64,
    speed: f64,
}

fn hugoniot(
    evaluator: &mut Evaluator<'_, '_>,
    first: &GasWaveState,
    z: f64,
) -> Result<Option<HugoniotPoint>, Error> {
    let v = (1.0 - z) / first.rho_kg_m3;
    let mut at = |p| {
        let h = first.h_j_kg + 0.5 * (p - first.p_pa) * (1.0 / first.rho_kg_m3 + v);
        evaluator.evaluate(&first.mole_fractions, WaveThermoPoint::Hp(h, p), false)
    };
    let residual = |state: &GasWaveState| 1.0 / (state.rho_kg_m3 * v) - 1.0;
    let mut prior = None;
    let mut roots = Vec::new();
    for i in 0..=24 {
        let p = first.p_pa * 1.6_f64.powi(i);
        match at(p) {
            Ok(state) => {
                let f = residual(&state);
                if let Some((pl, fl)) = prior {
                    if (fl < 0.0 && f >= 0.0) || (fl > 0.0 && f <= 0.0) {
                        roots.push(bracket_root((pl, fl), (p, f), |p| Ok(residual(&at(p)?)))?);
                    }
                }
                prior = Some((p, f));
            }
            Err(error) if recoverable(&error) => {
                // Loss of a valid temperature/pressure interval ends this continuous segment.
                if error.kind == ErrorKind::OutOfRange && prior.is_some() {
                    break;
                }
                prior = None;
            }
            Err(error) => return Err(error),
        }
    }
    match roots.as_slice() {
        [] => Ok(None),
        &[p] => {
            let gas = at(p)?;
            let speed = ((gas.p_pa - first.p_pa) / (first.rho_kg_m3 * z)).sqrt();
            if !speed.is_finite() || speed <= 0.0 || gas.s_j_kg_k < first.s_j_kg_k {
                return Ok(None);
            }
            Ok(Some(HugoniotPoint { gas, z, speed }))
        }
        _ => Err(Error::new(
            ErrorKind::NonUnique,
            "multiple isochoric Hugoniot pressures",
        )),
    }
}

fn local_minimum(
    mut left: f64,
    mut right: f64,
    at: &mut impl FnMut(f64) -> Result<HugoniotPoint, Error>,
) -> Result<HugoniotPoint, Error> {
    let r = (5_f64.sqrt() - 1.0) * 0.5;
    let mut a = at(right - r * (right - left))?;
    let mut b = at(left + r * (right - left))?;
    while right - left > 2e-7 {
        if a.speed < b.speed {
            right = b.z;
            b = a;
            a = at(right - r * (right - left))?;
        } else {
            left = a.z;
            a = b;
            b = at(left + r * (right - left))?;
        }
    }
    Ok(if a.speed < b.speed { a } else { b })
}

fn scan_hugoniot(
    evaluator: &mut Evaluator<'_, '_>,
    first: &GasWaveState,
    intervals: u32,
) -> Result<HugoniotPoint, Error> {
    let mut points = Vec::with_capacity(intervals as usize + 1);
    for i in 0..=intervals {
        // Quadratic spacing near z=0 resolves the low-compression endpoint.
        let z = 1e-5 + 0.99998 * (f64::from(i) / f64::from(intervals)).powi(2);
        points.push(hugoniot(evaluator, first, z)?);
    }
    let mut candidates = Vec::new();
    for window in points.windows(3) {
        if let [Some(a), Some(b), Some(c)] = window {
            if b.speed < a.speed && b.speed < c.speed {
                candidates.push((a.z, c.z));
            }
        }
    }
    let [(left, right)] = candidates.as_slice() else {
        return Err(convergence(format!(
            "expected one interior CJ valley, saw {}",
            candidates.len()
        )));
    };
    let optimum = local_minimum(*left, *right, &mut |z| {
        hugoniot(evaluator, first, z)?.ok_or_else(|| convergence("gap in CJ refinement"))
    })?;
    // Reject disconnected branches and boundaries with a competitive speed.
    let mut segments = 0;
    let mut in_segment = false;
    for point in &points {
        if point.is_some() && !in_segment {
            segments += 1;
        }
        in_segment = point.is_some();
    }
    let connected = points.iter().flatten().collect::<Vec<_>>();
    if segments != 1
        || [connected.first(), connected.last()]
            .into_iter()
            .flatten()
            .any(|p| p.speed <= optimum.speed * (1.0 + 1e-7))
    {
        return Err(convergence(
            "ambiguous or boundary-limited Hugoniot minimum",
        ));
    }
    Ok(optimum)
}

fn cj(evaluator: &mut Evaluator<'_, '_>, first: &GasWaveState) -> Result<DetonationResult, Error> {
    let coarse = scan_hugoniot(evaluator, first, 256)?;
    let best = scan_hugoniot(evaluator, first, 512)?;
    let grid_speed_rel_err = relative(coarse.speed, best.speed, 1.0);
    let dp_dz = |evaluator: &mut Evaluator<'_, '_>, dz| {
        let mut at = |z| {
            hugoniot(evaluator, first, z)?
                .map(|p| p.gas.p_pa)
                .ok_or_else(|| convergence("Hugoniot derivative crossed branch boundary"))
        };
        Ok::<_, Error>((at(best.z + dz)? - at(best.z - dz)?) / (2.0 * dz))
    };
    let slope = dp_dz(evaluator, 1e-4)?;
    let fine_slope = dp_dz(evaluator, 5e-5)?;
    let slope_target = first.rho_kg_m3 * best.speed.powi(2);
    let tangency_rel_err = (fine_slope / slope_target - 1.0).abs();
    let a = evaluator.sound_speed(&best.gas, false)?;
    let state = shock_state(first, best.gas, best.speed, 0.0, best.speed * best.z, a)?;
    let sonic_rel_err = (state.mach_wave_frame - 1.0).abs();
    if relative(slope, fine_slope, 1.0) > 2e-5
        || grid_speed_rel_err > 1e-4
        || tangency_rel_err >= 2e-3
        || sonic_rel_err >= 1e-3
    {
        return Err(convergence(format!(
            "CJ verification failed: sonic {sonic_rel_err:.3e}, tangent {tangency_rel_err:.3e}, grid {grid_speed_rel_err:.3e}"
        )));
    }
    Ok(DetonationResult {
        d_cj_m_s: best.speed,
        m_cj: best.speed / first.a_frozen_m_s,
        p_cj_pa: state.gas.p_pa,
        t_cj_k: state.gas.t_k,
        rho_cj: state.gas.rho_kg_m3,
        gamma_s_cj: a * a * state.gas.rho_kg_m3 / state.gas.p_pa,
        a_eq_cj_m_s: a,
        u2_cj_m_s: state.u_wave_frame_m_s,
        sonic_rel_err,
        tangency_rel_err,
        grid_speed_rel_err,
        cj_state: state,
    })
}

pub fn solve_detonation(
    gas: &mut dyn WaveThermo,
    request: &DetonationRequest,
    control: &SolveControl<'_>,
) -> Result<DetonationResult, Error> {
    let mut evaluator = Evaluator::new(gas, control);
    let first = evaluator.upstream(&request.feed)?;
    cj(&mut evaluator, &first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const GAMMA: f64 = 1.4;
    const R: f64 = 287.0;
    const CP: f64 = GAMMA * R / (GAMMA - 1.0);

    struct PerfectGas;

    impl WaveThermo for PerfectGas {
        fn gas_phase(&self) -> &str {
            "gas"
        }

        fn evaluate_wave_gas(
            &mut self,
            seed: &BTreeMap<String, f64>,
            point: WaveThermoPoint,
            _: bool,
        ) -> Result<GasWaveState, Error> {
            let (t, p) = match point {
                WaveThermoPoint::Tp(t, p) => (t, p),
                WaveThermoPoint::Hp(h, p) => (h / CP, p),
                WaveThermoPoint::Sp(s, p) => (((s + R * p.ln()) / CP).exp(), p),
            };
            Ok(GasWaveState {
                t_k: t,
                p_pa: p,
                rho_kg_m3: p / (R * t),
                h_j_kg: CP * t,
                s_j_kg_k: CP * t.ln() - R * p.ln(),
                a_frozen_m_s: (GAMMA * R * t).sqrt(),
                mole_fractions: seed.clone(),
            })
        }
    }

    fn request(mach: f64) -> ShockRequest {
        ShockRequest {
            feed: FeedState {
                temperature: Temperature::new(300.0).unwrap(),
                pressure: Pressure::new(101325.0).unwrap(),
                phases: vec![FeedPhase {
                    phase_id: "gas".into(),
                    amounts: BTreeMap::from([("air".into(), Amount::new(1.0).unwrap())]),
                }],
                streams: Vec::new(),
                initial_velocity: None,
            },
            speed: WaveSpeed::Mach(mach),
            frozen: true,
            compute_reflected: true,
            branch: Branch::Strong,
        }
    }

    const CONTROL: SolveControl<'static> = SolveControl {
        budget: Budget {
            max_evaluations: 10000,
            max_milliseconds: 0,
        },
        cancelled: &|| false,
    };

    #[test]
    fn a_wave_constant_gamma_and_stationary_wall() {
        for m in [1.01_f64, 2.0, 5.0] {
            let result = solve_shock(&mut PerfectGas, &request(m), &CONTROL).unwrap();
            let i = result.incident;
            let r = result.reflected.unwrap();
            let m2 = m * m;
            let density = (GAMMA + 1.0) * m2 / (2.0 + (GAMMA - 1.0) * m2);
            let pressure = 1.0 + 2.0 * GAMMA * (m2 - 1.0) / (GAMMA + 1.0);
            assert!(relative(i.gas.p_pa, 101325.0 * pressure, 1.0) < 1e-6);
            assert!(relative(i.gas.t_k, 300.0 * pressure / density, 1.0) < 1e-6);
            assert!(relative(i.gas.rho_kg_m3, 101325.0 / (300.0 * R) * density, 1.0) < 1e-6);
            assert!(
                relative(
                    i.a_m_s,
                    (GAMMA * R * 300.0 * pressure / density).sqrt(),
                    1.0
                ) < 1e-6
            );
            assert!(i.residuals.max() < 1e-8);
            assert!(r.residuals.max() < 1e-8);
            assert_eq!(r.u_lab_m_s, 0.0);
            assert!(r.wave_speed_lab_m_s < 0.0 && r.u_wave_frame_m_s < 0.0);
        }
    }

    #[test]
    fn upstream_velocity_and_mach_agree_and_sonic_input_is_rejected() {
        let mut by_velocity = request(2.0);
        by_velocity.speed =
            WaveSpeed::Speed(Velocity::new(2.0 * (GAMMA * R * 300.0).sqrt()).unwrap());
        let result = solve_shock(&mut PerfectGas, &by_velocity, &CONTROL).unwrap();
        assert!((result.mach1 - 2.0).abs() < 1e-14);
        assert_eq!(
            solve_shock(&mut PerfectGas, &request(1.0), &CONTROL)
                .unwrap_err()
                .kind,
            ErrorKind::NoPhysicalBranch
        );
    }

    #[test]
    fn sp_difference_recovers_analytic_sound_speed() {
        let mut gas = PerfectGas;
        let mut evaluator = Evaluator::new(&mut gas, &CONTROL);
        let first = evaluator.upstream(&request(2.0).feed).unwrap();
        let a = evaluator.sound_speed(&first, false).unwrap();
        assert!(relative(a, first.a_frozen_m_s, 1.0) < 1e-7);
    }
}
