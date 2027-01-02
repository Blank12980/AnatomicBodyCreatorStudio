use serde::{Deserialize, Serialize};
use studio_anatomy::{SoftLobeOffset, SoftTissueFrameOffsets};
use studio_math::{Quat, Vec3};

/// Tunable physical parameters for real-time breast & glute soft-tissue dynamics.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoftTissuePhysicsConfig {
    pub enabled: bool,
    /// Spring stiffness multiplier (`0.2..2.0`).
    pub stiffness: f32,
    /// Damping ratio multiplier (`0.15..1.5`).
    pub damping: f32,
    /// Gravity sag multiplier (`0.0..2.0`).
    pub gravity_scale: f32,
    /// Overall motion amplitude multiplier (`0.0..2.0`).
    pub jiggle_scale: f32,
}

impl Default for SoftTissuePhysicsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            stiffness: 1.0,
            damping: 0.52,
            gravity_scale: 1.0,
            jiggle_scale: 1.0,
        }
    }
}

/// Per-frame anatomical volumes and kinematic anchor poses fed into the 4-lobe solver.
#[derive(Clone, Copy, Debug)]
pub struct SoftTissueInputs {
    pub bust_volume: f32,
    pub bust_ptosis: f32,
    pub glute_volume: f32,
    pub glute_lift: f32,
    pub chest_anchor: Vec3,
    pub chest_rot: Quat,
    /// Effective centres relative to the chest joint. The default supports
    /// callers without a sculpted skeleton.
    pub breast_centres: Option<[Vec3; 2]>,
    pub hips_anchor: Vec3,
    pub hips_rot: Quat,
    pub external_accel: Vec3,
    pub torso_ang_vel_y: f32,
    pub is_female: bool,
    /// Off for looks whose chest is fixed. The remaining tissue still moves.
    pub breast_motion: bool,
    /// Tissue tone, from soft (`-1`) to firm (`1`).
    pub breast_firmness: f32,
    /// Hold of the worn outfit, from none (`0`) to a compressive top (`1`).
    pub breast_support: f32,
    /// Size difference as a share of volume, positive on the left.
    pub breast_asymmetry: f32,
}

impl Default for SoftTissueInputs {
    fn default() -> Self {
        Self {
            bust_volume: 1.0,
            bust_ptosis: 0.0,
            glute_volume: 1.0,
            glute_lift: 0.0,
            chest_anchor: Vec3::new(0.0, 1.24, 0.0),
            chest_rot: Quat::IDENTITY,
            breast_centres: None,
            hips_anchor: Vec3::new(0.0, 0.91, 0.0),
            hips_rot: Quat::IDENTITY,
            external_accel: Vec3::ZERO,
            torso_ang_vel_y: 0.0,
            is_female: true,
            breast_motion: true,
            breast_firmness: 0.0,
            breast_support: 0.0,
            breast_asymmetry: 0.0,
        }
    }
}

impl SoftTissueInputs {
    fn side_volume(&self, side: f32) -> f32 {
        let share = 1.0 + 0.5 * side * self.breast_asymmetry.clamp(-0.4, 0.4);
        (self.bust_volume * share).clamp(0.15, 2.5)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct LobeState {
    pos: Vec3,
    vel: Vec3,
}

impl LobeState {
    const REST: Self = Self {
        pos: Vec3::ZERO,
        vel: Vec3::ZERO,
    };

    fn integrate(&mut self, acceleration: Vec3, dt: f32) {
        self.vel = (self.vel + acceleration * dt).clamp_length_max(2.2);
        self.pos += self.vel * dt;
    }
}

/// Differences of successive interval velocities are separated by the mean interval.
#[derive(Clone, Copy, Debug)]
struct AnchorMotion {
    pos: Vec3,
    vel: Vec3,
    dt: f32,
}

impl AnchorMotion {
    const NEW: Self = Self {
        pos: Vec3::ZERO,
        vel: Vec3::ZERO,
        dt: 0.0,
    };

    fn acceleration(&mut self, pos: Vec3, dt: f32) -> Vec3 {
        let delta = pos - self.pos;
        if self.dt == 0.0 || delta.length_squared() > 0.20 * 0.20 {
            *self = Self {
                pos,
                vel: Vec3::ZERO,
                dt,
            };
            return Vec3::ZERO;
        }
        let vel = (delta / dt).clamp_length_max(8.0);
        let acc = (vel - self.vel) * (2.0 / (dt + self.dt));
        *self = Self { pos, vel, dt };
        acc
    }
}

/// Two equal effective masses in series. The deep tissue follows the ribcage more
/// closely. Relative motion of the surface drives rotation and strain of the skin.
#[derive(Clone, Copy, Debug)]
struct BreastState {
    support: LobeState,
    surface: LobeState,
    anchor: AnchorMotion,
    basis: Quat,
}

impl BreastState {
    const REST: Self = Self {
        support: LobeState::REST,
        surface: LobeState::REST,
        anchor: AnchorMotion::NEW,
        basis: Quat::IDENTITY,
    };

    // The compliant axis is tilted towards the lower attachment. Vertical
    // acceleration also excites the stiffer depth axis with a different phase.
    fn axes() -> Quat {
        Quat::from_rotation_x(0.26)
    }

    fn impulse(&mut self, dv: Vec3) {
        let dv = Self::axes().inverse() * dv;
        self.support.vel += dv * 0.55;
        self.surface.vel += dv;
    }

    fn advance(
        &mut self,
        dt: f32,
        steps: u32,
        side: f32,
        cfg: &SoftTissuePhysicsConfig,
        inp: &SoftTissueInputs,
    ) {
        let volume = inp.side_volume(side);
        let support = inp.breast_support.clamp(0.0, 1.0);
        let tone = inp.breast_firmness.clamp(-1.0, 1.0);
        let ptosis = inp.bust_ptosis.clamp(-0.4, 1.0);
        // Sampling each attachment in world space includes both angular acceleration
        // and centripetal acceleration without another artificial yaw impulse.
        let arm = inp.breast_centres.map_or_else(
            || Vec3::new(side * 0.068, 0.045, 0.082 + volume * 0.024),
            |centres| centres[usize::from(side < 0.0)],
        );
        let point = inp.chest_anchor + inp.chest_rot * arm;
        let first = self.anchor.dt == 0.0;
        let acc = (self.anchor.acceleration(point, dt) + inp.external_accel).clamp_length_max(36.0);
        let basis = inp.chest_rot * Self::axes();
        let inverse = basis.inverse();
        if !first && basis != self.basis {
            // Preserve world-space momentum as the torso pitches and turns.
            // Differentiating the attachment already accounts for its orbit.
            let transport = inverse * self.basis;
            for layer in [&mut self.support, &mut self.surface] {
                layer.pos = transport * layer.pos;
                layer.vel = transport * layer.vel;
            }
        }
        self.basis = basis;
        let weight =
            inp.chest_rot.inverse() * Vec3::NEG_Y * (9.81 * cfg.gravity_scale.clamp(0.0, 2.0));
        // On the back the ribs carry most of the load. What is left runs
        // along the convex wall, so the tissue spreads towards the arms.
        let wall = Vec3::new(side * 0.45, 0.0, 0.893);
        let weight = weight - wall * (0.75 * weight.dot(wall).min(0.0));
        // Straps and cups take a share of the weight before the tissue does.
        let gravity = Self::axes().inverse() * weight * (1.0 - 0.55 * support);

        // Per-unit-mass coefficients. Depth is more constrained than vertical travel.
        let mass = (0.48 + 0.52 * volume) * (1.0 + 0.24 * ptosis);
        let hold = (1.0 + 0.40 * tone) * (1.0 + 1.5 * support);
        let omega =
            21.5 * (cfg.stiffness.clamp(0.2, 2.0) * hold / mass).sqrt() * (1.0 + side * 0.009);
        let freq = Vec3::new(1.16, 1.0, 1.35) * omega;
        let k = freq * freq;
        let damping =
            freq * (2.0 * (0.15 + 0.52 * cfg.damping.clamp(0.15, 1.5)) * (1.0 + 0.45 * support));
        let root_k = k * 2.75;
        let link_k = k * 1.55;
        let mobility = 0.30 + 0.035 * volume + 0.035 * ptosis;
        let support_rest = gravity * (2.0 * mobility) / root_k;
        let link_rest = gravity * mobility / link_k;
        if first {
            // Start in static balance without cancelling a queued test impulse.
            self.support.pos = support_rest;
            self.surface.pos = support_rest + link_rest;
        }
        let load = (gravity - inverse * acc) * mobility;
        let h = dt / steps as f32;
        // Solve the two coupled damping forces implicitly per axis. Explicit
        // damping can add energy at high stiffness on the smallest volume.
        let coupling = damping * (1.45 * h);
        let a = Vec3::ONE + damping * (2.55 * h) + coupling;
        let b = Vec3::ONE + coupling;
        let inv_det = (a * b - coupling * coupling).recip();
        for _ in 0..steps {
            let root = root_k * self.support.pos;
            // Progressive resistance beyond resting strain. A bounded tangent
            // stiffness keeps the same substep stable at the slider extremes.
            let span = self.surface.pos - self.support.pos;
            let strain = span - link_rest;
            let extension = strain.length_squared() / (0.012 + 0.004 * volume).powi(2);
            let link = link_k * (span + strain * (0.65 * extension / (1.0 + extension)));
            let u = self.support.vel + (load - root + link) * h;
            let v = self.surface.vel + (load - link) * h;
            self.support.vel = ((b * u + coupling * v) * inv_det).clamp_length_max(2.2);
            self.surface.vel = ((a * v + coupling * u) * inv_det).clamp_length_max(2.2);
            self.support.pos += self.support.vel * h;
            self.surface.pos += self.surface.vel * h;
        }
        if !self.surface.pos.is_finite() || !self.support.pos.is_finite() {
            *self = Self::REST;
        }
    }

    fn offset(&self, side: f32, volume: f32, support: f32, gain: f32) -> SoftLobeOffset {
        let travel = (0.019 + 0.012 * volume).min(0.048) * (1.0 - 0.40 * support.clamp(0.0, 1.0));
        let limit = |p: Vec3| {
            Vec3::new(
                side * soft_limit(side * p.x, 0.009, travel * 0.68),
                soft_limit(p.y, travel, travel * 0.82),
                soft_limit(p.z, 0.008, travel * 0.70),
            )
        };
        let axes = Self::axes();
        let disp = limit(axes * self.surface.pos * gain);
        let stretch = disp - limit(axes * self.support.pos * gain);
        SoftLobeOffset {
            disp_m: disp,
            rot_rad: Vec3::new(
                (-stretch.y * 7.0).clamp(-0.16, 0.16),
                (stretch.x * 6.0).clamp(-0.12, 0.12),
                (stretch.x * 2.0).clamp(-0.06, 0.06),
            ),
            // A downward pull lengthens the tissue. The mesh compensates along X/Z.
            squash_y: (-stretch.y * 4.0).clamp(-0.09, 0.09),
        }
    }
}

/// Continuous position and slope at contact. No velocity reversal at the wall.
fn soft_limit(value: f32, negative: f32, positive: f32) -> f32 {
    let limit = if value < 0.0 { negative } else { positive };
    let width = 0.35 * limit;
    let excess = value.abs() - (limit - width);
    if excess <= 0.0 {
        value
    } else {
        value.signum() * (limit - width / (1.0 + excess / width))
    }
}

/// Local soft-tissue dynamics for `Breast.L/R` and `Glute.L/R`.
#[derive(Clone, Debug)]
pub struct AnatomicalSoftBodySolver {
    breast_l: BreastState,
    breast_r: BreastState,
    glute_l: LobeState,
    glute_r: LobeState,
    hips: AnchorMotion,
}

impl Default for AnatomicalSoftBodySolver {
    fn default() -> Self {
        Self::new()
    }
}

impl AnatomicalSoftBodySolver {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            breast_l: BreastState::REST,
            breast_r: BreastState::REST,
            glute_l: LobeState::REST,
            glute_r: LobeState::REST,
            hips: AnchorMotion::NEW,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn apply_impulse(&mut self, linear_vel: Vec3, lateral_twist: f32) {
        if !linear_vel.is_finite() || !lateral_twist.is_finite() {
            return;
        }
        let v = linear_vel.clamp_length_max(2.2);
        let twist = lateral_twist.clamp(-2.0, 2.0);
        self.breast_l
            .impulse(v + Vec3::new(0.10, 0.0, -0.068) * twist);
        self.breast_r
            .impulse(v + Vec3::new(0.10, 0.0, 0.068) * twist);
        self.glute_l.vel += v * 0.72 + Vec3::new(-0.32, 0.0, -0.06) * twist;
        self.glute_r.vel += v * 0.68 + Vec3::new(0.28, 0.0, 0.05) * twist;
    }

    pub fn step(
        &mut self,
        dt_sec: f32,
        cfg: &SoftTissuePhysicsConfig,
        inp: &SoftTissueInputs,
    ) -> SoftTissueFrameOffsets {
        if !cfg.enabled || cfg.jiggle_scale <= 1e-4 {
            self.reset();
            return SoftTissueFrameOffsets::default();
        }
        let sex_scale = if inp.is_female { 1.0 } else { 0.36 };
        let glute_vol = inp.glute_volume.clamp(0.20, 2.5);
        if dt_sec.is_finite() && dt_sec > 1e-6 {
            let dt = dt_sec.min(0.25);
            let steps = (dt * 240.0).ceil() as u32;
            if inp.breast_motion {
                self.breast_l.advance(dt, steps, 1.0, cfg, inp);
                self.breast_r.advance(dt, steps, -1.0, cfg, inp);
            }
            let hips_acc = (self.hips.acceleration(inp.hips_anchor, dt)
                + inp.external_accel * 0.78)
                .clamp_length_max(28.0);
            let hips_g = inp.hips_rot.inverse() * Vec3::NEG_Y * cfg.gravity_scale.clamp(0.0, 2.0);
            let droop =
                (0.002 + glute_vol * 0.0035 + (-inp.glute_lift).max(0.0) * 0.006) * sex_scale;
            let eq = hips_g * Vec3::new(0.35, 1.0, 0.22) * droop;
            let linear = inp.hips_rot.inverse() * -hips_acc;
            let ang = inp.torso_ang_vel_y.clamp(-12.0, 12.0);
            let h = dt / steps as f32;
            for (state, side, rate) in [
                (&mut self.glute_l, 1.0, 1.02),
                (&mut self.glute_r, -1.0, 0.97),
            ] {
                let mass = 0.55 + 0.65 * glute_vol;
                let omega = 14.0 * cfg.stiffness.clamp(0.2, 2.0).sqrt() / mass.powf(0.26) * rate;
                let c = 2.0 * (0.16 + cfg.damping.clamp(0.15, 1.5) * 0.24) * omega;
                let spin = Vec3::new(ang * 0.405, 0.0, side * ang * ang * 0.015);
                let target = eq + linear * (0.042 * (0.45 + 0.55 * glute_vol) * 0.18);
                for _ in 0..steps {
                    let force = (target - state.pos) * (omega * omega) - state.vel * c
                        + spin * (0.28 + 0.35 * glute_vol);
                    state.integrate(force, h);
                    state.vel.z += state.vel.y * 0.8 * h;
                }
            }
        }

        if !inp.breast_motion {
            // Drop queued impulses too, so nothing is released later.
            self.breast_l = BreastState::REST;
            self.breast_r = BreastState::REST;
        }
        let gain = cfg.jiggle_scale.clamp(0.0, 2.0) * sex_scale;
        // As the projecting volume approaches zero only a thin compliant layer
        // remains. Attenuate test impulses as well as gravity and inertial loads.
        let breast = |state: &BreastState, side: f32| {
            let volume = inp.side_volume(side);
            let free = (volume / 0.95).clamp(0.0, 1.0);
            let gain = gain * free * (2.0 - free) * free.sqrt();
            state.offset(side, volume, inp.breast_support, gain)
        };
        SoftTissueFrameOffsets {
            breast_l: breast(&self.breast_l, 1.0),
            breast_r: breast(&self.breast_r, -1.0),
            glute_l: glute_offset(&self.glute_l, 1.0, glute_vol, gain),
            glute_r: glute_offset(&self.glute_r, -1.0, glute_vol, gain),
        }
    }
}

fn glute_offset(state: &LobeState, side: f32, volume: f32, gain: f32) -> SoftLobeOffset {
    let max_amp = 0.020 * (0.50 + 0.50 * volume);
    let p = state.pos * gain;
    let disp = Vec3::new(
        side * soft_limit(side * p.x, 0.009, max_amp * 0.72),
        soft_limit(p.y, max_amp * 1.15, max_amp * 0.95),
        soft_limit(p.z, max_amp * 0.85, 0.006),
    );
    SoftLobeOffset {
        disp_m: disp,
        rot_rad: Vec3::new(
            (disp.y * 10.5).clamp(-0.34, 0.34),
            (-disp.x * 8.2).clamp(-0.28, 0.28),
            (disp.x * 5.0 * side).clamp(-0.20, 0.20),
        ),
        squash_y: ((disp.y * 5.2 + state.vel.y * 0.16 * gain) * (0.65 + 0.35 * volume))
            .clamp(-0.14, 0.14),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gravity_is_linear_in_chest_space_and_a_new_character_starts_at_rest() {
        let sample = |gravity_scale, pitch| {
            let mut solver = AnatomicalSoftBodySolver::new();
            let cfg = SoftTissuePhysicsConfig {
                gravity_scale,
                ..Default::default()
            };
            let inp = SoftTissueInputs {
                chest_rot: Quat::from_rotation_x(pitch),
                ..Default::default()
            };
            let first = solver.step(1.0 / 60.0, &cfg, &inp).breast_l;
            let mut end = first;
            for _ in 0..180 {
                end = solver.step(1.0 / 60.0, &cfg, &inp).breast_l;
            }
            assert!(
                first.disp_m.distance(end.disp_m) < 0.0001,
                "{first:?} -> {end:?}"
            );
            end.disp_m
        };
        let upright = sample(1.0, 0.0);
        assert!((-0.016..-0.004).contains(&upright.y));
        assert!(sample(0.5, 0.0).distance(upright * 0.5) < 0.0001);
        assert!(sample(1.0, 0.6).z > 0.001);
        assert!(sample(1.0, -0.6).z < -0.001);
    }

    #[test]
    fn zero_impulse_is_neutral_and_slow_frames_consume_the_full_interval() {
        let cfg = SoftTissuePhysicsConfig {
            gravity_scale: 0.0,
            ..Default::default()
        };
        let inp = SoftTissueInputs::default();
        let mut solver = AnatomicalSoftBodySolver::new();
        solver.apply_impulse(Vec3::ZERO, 0.0);
        assert_eq!(
            solver.step(0.01, &cfg, &inp).breast_l,
            SoftLobeOffset::default()
        );
        solver.apply_impulse(Vec3::new(0.13, 0.35, -0.04), 0.0);
        let mut fast = solver.clone();
        for _ in 0..8 {
            let slow = solver.step(1.0 / 15.0, &cfg, &inp);
            let mut reference = SoftTissueFrameOffsets::default();
            for _ in 0..8 {
                reference = fast.step(1.0 / 120.0, &cfg, &inp);
            }
            assert!(slow.breast_l.disp_m.distance(reference.breast_l.disp_m) < 0.0003);
        }
    }

    #[test]
    fn chest_turn_accelerates_each_attachment_in_its_own_direction() {
        let mut solver = AnatomicalSoftBodySolver::new();
        let cfg = SoftTissuePhysicsConfig::default();
        let mut inp = SoftTissueInputs::default();
        let rest = solver.step(0.01, &cfg, &inp);
        for i in 1..=10 {
            let t = i as f32 * 0.01;
            inp.chest_rot = Quat::from_rotation_y(8.0 * t * t);
            solver.step(0.01, &cfg, &inp);
        }
        let out = solver.step(0.0, &cfg, &inp);
        assert!(out.breast_l.disp_m.x < -0.0005 && out.breast_r.disp_m.x < -0.0005);
        assert!(out.breast_l.disp_m.z - rest.breast_l.disp_m.z > 0.0002);
        assert!(out.breast_r.disp_m.z - rest.breast_r.disp_m.z < -0.0002);
    }

    #[test]
    fn breast_limits_hold_and_velocity_decays_at_slider_extremes() {
        for (volume, ptosis, stiffness, damping) in [
            (0.15, -0.4, 2.0, 1.5),
            (2.5, 1.0, 0.2, 0.15),
            (2.5, 1.0, 2.0, 1.5),
        ] {
            let mut solver = AnatomicalSoftBodySolver::new();
            let cfg = SoftTissuePhysicsConfig {
                stiffness,
                damping,
                gravity_scale: 2.0,
                jiggle_scale: 2.0,
                enabled: true,
            };
            let inp = SoftTissueInputs {
                bust_volume: volume,
                bust_ptosis: ptosis,
                ..Default::default()
            };
            solver.apply_impulse(Vec3::new(-1.2, 1.0, -1.3), 0.2);
            for _ in 0..3000 {
                let frame = solver.step(1.0 / 240.0, &cfg, &inp);
                for (side, lobe) in [(1.0, frame.breast_l), (-1.0, frame.breast_r)] {
                    assert!(lobe.disp_m.is_finite() && lobe.rot_rad.is_finite());
                    assert!(lobe.disp_m.x * side >= -0.009 && lobe.disp_m.z >= -0.008);
                    assert!(lobe.disp_m.length() < 0.070);
                }
            }
            let speed = solver.breast_l.surface.vel.length();
            assert!(
                speed < 0.0001,
                "residual speed at volume {volume} = {speed}"
            );
        }
    }

    #[test]
    fn soft_tissue_survives_600_step_impulses_and_decays_cleanly() {
        let mut solver = AnatomicalSoftBodySolver::new();
        let cfg = SoftTissuePhysicsConfig::default();
        let inp = SoftTissueInputs {
            bust_volume: 1.4,
            glute_volume: 1.3,
            ..SoftTissueInputs::default()
        };

        let mut peak = 0.0_f32;
        for step_idx in 0..600 {
            if step_idx % 120 == 0 {
                solver.apply_impulse(Vec3::new(0.65, -1.25, 0.85), 0.75);
            }
            let out = solver.step(1.0 / 60.0, &cfg, &inp);
            for lobe in [out.breast_l, out.breast_r, out.glute_l, out.glute_r] {
                assert!(lobe.disp_m.is_finite());
                assert!(lobe.rot_rad.is_finite());
                assert!(lobe.squash_y.is_finite());
                assert!(lobe.disp_m.length() < 0.085);
                assert!(lobe.squash_y.abs() <= 0.14 + 1e-5);
            }
            peak = peak.max(out.max_disp_len());
            // Verify strict anatomical wall bounds (no deep ribcage / pelvis penetration).
            assert!(out.breast_l.disp_m.z >= -0.0085);
            assert!(out.breast_r.disp_m.z >= -0.0085);
            assert!(out.glute_l.disp_m.z <= 0.0065);
            assert!(out.glute_r.disp_m.z <= 0.0065);
        }
        assert!(peak > 0.012, "expected visible dynamic motion, got {peak}");

        // Let oscillations settle without impulses and confirm decay toward equilibrium.
        let mut prev_pos = solver.breast_l.surface.pos;
        let mut max_step_delta = 0.0_f32;
        for _ in 0..240 {
            let _ = solver.step(1.0 / 60.0, &cfg, &inp);
            max_step_delta = (solver.breast_l.surface.pos - prev_pos).length();
            prev_pos = solver.breast_l.surface.pos;
        }
        assert!(
            max_step_delta < 1e-4,
            "expected damped settling, got delta={max_step_delta}"
        );
    }

    #[test]
    fn larger_volume_produces_stronger_dynamic_response() {
        let cfg = SoftTissuePhysicsConfig {
            gravity_scale: 0.0,
            ..SoftTissuePhysicsConfig::default()
        };
        let mut small = AnatomicalSoftBodySolver::new();
        let mut large = AnatomicalSoftBodySolver::new();
        small.apply_impulse(Vec3::new(0.0, -0.9, 0.35), 0.25);
        large.apply_impulse(Vec3::new(0.0, -0.9, 0.35), 0.25);

        let inp_small = SoftTissueInputs {
            bust_volume: 0.35,
            glute_volume: 0.35,
            ..SoftTissueInputs::default()
        };
        let inp_large = SoftTissueInputs {
            bust_volume: 1.85,
            glute_volume: 1.85,
            ..SoftTissueInputs::default()
        };
        let mut peak_small = 0.0_f32;
        let mut peak_large = 0.0_f32;
        for _ in 0..60 {
            peak_small = peak_small.max(small.step(1.0 / 60.0, &cfg, &inp_small).max_disp_len());
            peak_large = peak_large.max(large.step(1.0 / 60.0, &cfg, &inp_large).max_disp_len());
        }
        assert!(
            peak_large > peak_small * 1.15,
            "expected larger volume peak ({peak_large}) > small ({peak_small})"
        );
    }

    /// Static balance and the vertical range while the chest is shaken.
    fn respond(inp: SoftTissueInputs) -> (SoftTissueFrameOffsets, f32) {
        let cfg = SoftTissuePhysicsConfig::default();
        let mut solver = AnatomicalSoftBodySolver::new();
        let rest = solver.step(1.0 / 240.0, &cfg, &inp);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for tick in 1..=960 {
            let mut now = inp;
            let phase = tick as f32 / 240.0 * std::f32::consts::TAU * 1.6;
            now.chest_anchor.y += 0.03 * phase.sin();
            let y = solver.step(1.0 / 240.0, &cfg, &now).breast_l.disp_m.y;
            if tick > 480 {
                low = low.min(y);
                high = high.max(y);
            }
        }
        (rest, high - low)
    }

    #[test]
    fn posture_changes_where_the_tissue_rests() {
        let pose = |rot| {
            respond(SoftTissueInputs {
                chest_rot: rot,
                bust_volume: 1.6,
                ..Default::default()
            })
            .0
        };
        let quarter = std::f32::consts::FRAC_PI_2;
        let upright = pose(Quat::IDENTITY);
        let back = pose(Quat::from_rotation_x(-quarter));
        let front = pose(Quat::from_rotation_x(quarter));
        let left = pose(Quat::from_rotation_z(-quarter));
        // Lying on the back: shallower, and each side spreads outwards.
        assert!(back.breast_l.disp_m.z < -0.002 && back.breast_r.disp_m.z < -0.002);
        assert!(back.breast_l.disp_m.x > 0.0015 && back.breast_r.disp_m.x < -0.0015);
        assert!(back.breast_l.disp_m.y > upright.breast_l.disp_m.y + 0.004);
        // Leaning over: it hangs freely away from the ribs, without spreading.
        assert!(front.breast_l.disp_m.z > 2.0 * back.breast_l.disp_m.z.abs());
        assert!(front.breast_l.disp_m.x.abs() < 0.001);
        // Lying on one side: both follow the same direction in space.
        let (l, r) = (left.breast_l.disp_m.x, left.breast_r.disp_m.x);
        assert!(l * r > 0.0 && l.abs() > 0.002, "{l} {r}");
    }

    #[test]
    fn clothing_and_tone_reduce_sag_and_travel_step_by_step() {
        let run = |support, tone| {
            let (rest, range) = respond(SoftTissueInputs {
                breast_support: support,
                breast_firmness: tone,
                bust_volume: 1.6,
                ..Default::default()
            });
            (-rest.breast_l.disp_m.y, range)
        };
        for series in [
            [run(0.0, 0.0), run(0.45, 0.0), run(0.75, 0.0)],
            [run(0.0, -1.0), run(0.0, 0.0), run(0.0, 1.0)],
        ] {
            for pair in series.windows(2) {
                assert!(pair[1].0 < 0.92 * pair[0].0, "sag {series:?}");
                assert!(pair[1].1 < 0.95 * pair[0].1, "range {series:?}");
            }
        }
        // A sports top removes at least half of the movement.
        assert!(run(0.75, 0.0).1 < 0.5 * run(0.0, 0.0).1);
    }

    #[test]
    fn unequal_sides_settle_and_move_unequally() {
        let even = respond(SoftTissueInputs::default()).0;
        assert!((even.breast_l.disp_m.y - even.breast_r.disp_m.y).abs() < 0.0004);
        let uneven = respond(SoftTissueInputs {
            breast_asymmetry: 0.3,
            ..Default::default()
        })
        .0;
        assert!(uneven.breast_l.disp_m.y < uneven.breast_r.disp_m.y - 0.0008);
    }

    #[test]
    fn a_fixed_chest_ignores_impulses_while_other_tissue_moves() {
        let cfg = SoftTissuePhysicsConfig::default();
        let inp = SoftTissueInputs {
            breast_motion: false,
            ..Default::default()
        };
        let mut solver = AnatomicalSoftBodySolver::new();
        for _ in 0..30 {
            solver.apply_impulse(Vec3::new(0.4, -1.0, 0.4), 0.5);
            let out = solver.step(1.0 / 60.0, &cfg, &inp);
            assert_eq!(out.breast_l, SoftLobeOffset::default());
            assert_eq!(out.breast_r, SoftLobeOffset::default());
            assert!(out.glute_l.disp_m.length() > 0.0005);
        }
    }
}
