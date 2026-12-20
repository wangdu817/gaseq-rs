//! Requests and result records for graphite equilibrium and one-dimensional gas waves.
use crate::{Branch, CheckedState, FeedState, WaveSpeed};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub enum GraphiteConstraint {
    Tp,
    Hp,
}

#[derive(Clone, Debug)]
pub struct MultiphaseSolveRequest {
    pub feed: FeedState,
    pub constraint: GraphiteConstraint,
}

#[derive(Clone, Debug)]
pub struct GraphiteResult {
    pub soot_formed: bool,
    /// Physical moles of C(gr), using the extensive feed amount.
    pub condensed_moles: f64,
    /// Fraction of all gas and solid moles.
    pub condensed_mole_fraction: f64,
    pub condensed_mass_fraction: f64,
    pub state: CheckedState,
}

#[derive(Clone, Debug)]
pub struct ShockRequest {
    /// Supplies upstream T (K), P (Pa) and composition. Upstream must be at rest.
    pub feed: FeedState,
    pub speed: WaveSpeed,
    pub frozen: bool,
    pub compute_reflected: bool,
    pub branch: Branch,
}

#[derive(Clone, Debug)]
pub struct DetonationRequest {
    /// Supplies upstream T (K), P (Pa) and composition. Upstream must be at rest.
    pub feed: FeedState,
}

#[derive(Clone, Debug)]
pub struct GasWaveState {
    pub t_k: f64,
    pub p_pa: f64,
    pub rho_kg_m3: f64,
    pub h_j_kg: f64,
    pub s_j_kg_k: f64,
    pub a_frozen_m_s: f64,
    pub mole_fractions: BTreeMap<String, f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct JumpResiduals {
    pub mass: f64,
    pub momentum: f64,
    pub energy: f64,
}

impl JumpResiduals {
    pub fn max(self) -> f64 {
        self.mass.max(self.momentum).max(self.energy)
    }
}

#[derive(Clone, Debug)]
pub struct ShockState {
    pub gas: GasWaveState,
    pub wave_speed_lab_m_s: f64,
    pub u_lab_m_s: f64,
    pub u_wave_frame_m_s: f64,
    pub a_m_s: f64,
    pub mach_wave_frame: f64,
    pub residuals: JumpResiduals,
}

#[derive(Clone, Debug)]
pub struct ShockResult {
    pub incident: ShockState,
    pub reflected: Option<ShockState>,
    pub branch: Branch,
    pub u1_m_s: f64,
    pub mach1: f64,
}

#[derive(Clone, Debug)]
pub struct DetonationResult {
    pub d_cj_m_s: f64,
    pub m_cj: f64,
    pub p_cj_pa: f64,
    pub t_cj_k: f64,
    pub rho_cj: f64,
    pub gamma_s_cj: f64,
    pub a_eq_cj_m_s: f64,
    /// Downstream speed relative to the wave.
    pub u2_cj_m_s: f64,
    pub sonic_rel_err: f64,
    /// Independent Hugoniot slope relative to minus the squared mass flux.
    pub tangency_rel_err: f64,
    pub grid_speed_rel_err: f64,
    pub cj_state: ShockState,
}

/// Evaluation points share the element inventory of the seed composition.
#[derive(Clone, Copy, Debug)]
pub enum WaveThermoPoint {
    Tp(f64, f64),
    Hp(f64, f64),
    Sp(f64, f64),
}

pub trait WaveThermo {
    fn gas_phase(&self) -> &str;

    fn evaluate_wave_gas(
        &mut self,
        seed: &BTreeMap<String, f64>,
        point: WaveThermoPoint,
        frozen: bool,
    ) -> Result<GasWaveState, crate::Error>;
}
