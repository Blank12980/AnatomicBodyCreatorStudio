//! Facial response on the same fixed clock as the hair and torso.
//! All state here is transient. Sliders remain the rest pose.
use super::STEP;
use studio_anatomy::blender_asset::{hair::HairPose, FaceMotion};
use studio_math::{Quat, Vec2, Vec3};
use studio_physics::SoftTissuePhysicsConfig;

#[derive(Default)]
pub(super) struct FaceSolver {
    previous: Option<(Vec3, Quat)>,
    last_velocity: Vec3,
    cheek: Vec3,
    velocity: Vec3,
    compensation: Vec2,
    ticks: u64,
}

fn smooth(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// Variable spacing, fast closing, short dwell and a slower release.
// Integer ticks keep blink timings identical across refresh rates.
fn blink(tick: u64) -> f32 {
    let phase = (tick % 2600) as f32;
    for start in [471., 1350., 1933.] {
        let t = phase - start;
        if (0.0..55.).contains(&t) {
            return smooth(t / 17.) * (1. - smooth((t - 22.) / 33.));
        }
    }
    0.
}

impl FaceSolver {
    pub(super) fn step(&mut self, head: HairPose, cfg: &SoftTissuePhysicsConfig) -> FaceMotion {
        self.ticks += 1;
        let rotation = head.rotation;
        let anchor = head.position + rotation * (head.scale * Vec3::new(0., 0.055, 0.082));
        if let Some((previous, orientation)) = self.previous {
            // Counter-rotate the gaze, then relax towards the artist's target.
            let old_forward = rotation.conjugate() * (orientation * Vec3::Z);
            let angle = Vec2::new(
                old_forward.x.atan2(old_forward.z),
                old_forward.y.clamp(-1., 1.).asin(),
            );
            let decay = (-STEP / 0.145).exp();
            self.compensation = (self.compensation * decay + angle * 0.57).clamp_length_max(0.119);
            // Local acceleration excites a damped cheek layer. Bound impulses
            // from discontinuities (pose edits, jumps, camera presets).
            let velocity = (anchor - previous) / STEP;
            let acceleration = (rotation.conjugate() * (velocity - self.last_velocity) / STEP)
                .clamp_length_max(48.);
            self.last_velocity = velocity;
            let omega = 63. * cfg.stiffness.clamp(0.2, 2.).sqrt();
            let damping = cfg.damping.clamp(0.15, 1.5);
            let force = -acceleration * 0.105 - self.cheek * (omega * omega);
            self.velocity = (self.velocity + STEP * force) / (1. + 2. * damping * omega * STEP);
            self.cheek = (self.cheek + self.velocity * STEP).clamp_length_max(0.0022);
        }
        self.previous = Some((anchor, rotation));
        let t = (self.ticks % 2600) as f32 / 2600. * std::f32::consts::TAU;
        // Small fixation drift. Keep rapid motion entirely pose-driven.
        let yaw = 0.49 * (3. * t).sin() + 0.18 * (7. * t).sin();
        let pitch = 0.24 * (4. * t).sin();
        FaceMotion {
            gaze_yaw_deg: self.compensation.x.to_degrees() + yaw,
            gaze_pitch_deg: self.compensation.y.to_degrees() + pitch,
            blink: blink(self.ticks),
            cheek_m: (self.cheek * cfg.jiggle_scale).clamp_length_max(0.0025),
        }
    }
}
