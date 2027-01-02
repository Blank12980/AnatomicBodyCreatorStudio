//! Inertial response of the four ATLAS 04 masks and the hanging hem.
//! Called on the same fixed 240 Hz clock as the rest of the figure.
use super::STEP;
use studio_anatomy::{
    blender_asset::{
        linea::{Dynamics, Slot},
        TorsoPose,
    },
    CausalDeformParams,
};
use studio_math::{Quat, Vec3};

#[derive(Default)]
pub(super) struct Tissue {
    zones: [Spring; 4],
    cloth: Spring,
    top: u8,
}

#[derive(Default)]
struct Spring {
    previous: Option<Vec3>,
    lag: Vec3,
    velocity: Vec3,
}
impl Spring {
    fn step(&mut self, target: Vec3, freq: f32, ratio: f32, limit: f32) -> Vec3 {
        let from = self.previous.replace(target).unwrap_or(target);
        let travel = target - from;
        if travel.length_squared() > 0.14 * 0.14 {
            self.lag = Vec3::ZERO;
            self.velocity = Vec3::ZERO;
            return Vec3::ZERO;
        }
        let velocity = travel / STEP;
        let relative = self.velocity - velocity;
        let a = freq * ratio.min(0.96);
        let b = (freq * freq - a * a).sqrt();
        let (s, c) = (STEP * b).sin_cos();
        let h = s / b;
        let decay = (-a * STEP).exp();
        let next = (self.lag * (c + a * h) + relative * h) * decay;
        let mut dv = (relative * (c - a * h) - self.lag * (freq * freq * h)) * decay;
        if next.length_squared() > limit * limit {
            let normal = next.normalize();
            dv -= normal * dv.dot(normal).max(0.);
        }
        self.velocity = velocity + dv;
        self.lag = next.clamp_length_max(limit);
        if self.lag.length() < 0.000004 && self.velocity.length() * 0.035 < 0.000004 {
            self.lag = Vec3::ZERO;
            self.velocity = Vec3::ZERO;
        }
        self.lag
    }
}

struct Zone {
    point: Vec3,
    axes: Vec3,
    frequency: f32,
    damping: f32,
    radius: f32,
}

impl Zone {
    fn new(at: [f32; 3], axes: [f32; 3], w: f32, d: f32, mm: f32) -> Self {
        Self {
            point: at.into(),
            axes: axes.into(),
            frequency: w,
            damping: d,
            radius: mm * 0.001,
        }
    }
    fn sample(&self, spring: &mut Spring, at: Vec3, rot: Quat, c: Dynamics) -> Vec3 {
        let freq = self.frequency * c.stiffness.sqrt();
        let down = Vec3::NEG_Y;
        let bias = ((down - rot * down)
            * c.gravity
            * (0.9 * self.radius).min(9.81 / (self.frequency * self.frequency))
            / c.stiffness)
            .clamp_length_max(0.9 * self.radius);
        let target = at + rot * self.point + bias;
        let lag = spring.step(target, freq, self.damping * c.damping, self.radius);
        let local = rot.inverse() * (lag + bias).clamp_length_max(self.radius);
        local * self.axes * c.influence
    }
}

impl Tissue {
    pub(super) fn advance(
        &mut self,
        p: &mut CausalDeformParams,
        pose: TorsoPose,
        female: bool,
        enabled: bool,
    ) {
        let at = pose.hips_anchor;
        let rot = pose.hips_rot;
        let fit = p.linea.anatomy;
        let top = p.linea.look.item(Slot::Top);
        if enabled && top != 0 && p.outfit_style == CausalDeformParams::LINEA {
            if self.top != top {
                self.cloth = Spring::default();
            }
            self.top = top;
            let target = at + rot * Vec3::new(0., -0.04, 0.1);
            let lag = self
                .cloth
                .step(target, if top >= 22 { 21. } else { 28. }, 0.69, 0.016);
            p.linea.cloth = rot.inverse() * lag * Vec3::new(0.75, 0.82, 0.65);
        } else {
            p.linea.cloth = Vec3::ZERO;
            self.cloth = Spring::default();
            self.top = 0;
        }
        if !enabled || !p.atlas_visible() || fit.influence <= 0. {
            p.linea.offsets = Default::default();
            self.zones = Default::default();
            return;
        }
        let perineum = Zone::new([0., -0.047, -0.03], [0.50, 0.72, 0.70], 54., 0.80, 1.25);
        let zones = if female {
            [
                perineum,
                Zone::new([0., -0.03, 0.029], [0.50, 0.68, 0.71], 47., 0.77, 1.45),
                Zone::new([0.01, -0.047, 0.041], [0.62, 0.85, 0.80], 39., 0.68, 2.45),
                Zone::new([-0.01, -0.047, 0.041], [0.62, 0.85, 0.80], 40., 0.68, 2.45),
            ]
        } else {
            [
                perineum,
                Zone::new([0., -0.024, 0.146], [1., 0.51, 0.66], 23., 0.53, 10.5),
                Zone::new([0.014, -0.056, 0.094], [0.92, 0.82, 0.66], 29., 0.62, 6.6),
                Zone::new([-0.014, -0.052, 0.094], [0.92, 0.82, 0.66], 31., 0.62, 6.6),
            ]
        };
        p.linea.offsets = std::array::from_fn(|i| {
            let mut d = zones[i].sample(&mut self.zones[i], at, rot, fit);
            // The raised thigh constrains travel towards it. Preserve sliding.
            let side = usize::from(d.x < 0.);
            let flex = ((p.action.thigh[side] - 6.) / 37.).clamp(0., 1.);
            d.x *= 1. - flex * 0.85;
            d
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spring_sleeps_after_motion_and_resets_after_teleport() {
        let mut state = Spring::default();
        let mut sample = |x| state.step(Vec3::X * x, 23., 0.53, 0.0105);
        for _ in 0..80 {
            assert_eq!(sample(0.), Vec3::ZERO);
        }
        assert!(sample(0.02).x < 0.);
        for _ in 0..400 {
            assert!(sample(0.02).length() <= 0.010501);
        }
        assert_eq!(sample(0.02), Vec3::ZERO);
        assert_eq!(sample(0.8), Vec3::ZERO);
    }
}
