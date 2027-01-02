pub mod hair;
pub mod soft_tissue;
pub mod xpbd;

pub use soft_tissue::{AnatomicalSoftBodySolver, SoftTissueInputs, SoftTissuePhysicsConfig};
use studio_math::Vec3;
use thiserror::Error;
pub use xpbd::{ParticleKind, XpbdParticle, XpbdSoftBodySolver};

#[derive(Debug, Error)]
pub enum PhysicsError {
    #[error("simulation step failed: {0}")]
    StepFailed(String),
}

/// Real-time XPBD compute budget configuration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XpbdBudget {
    pub substeps: u32,
    pub max_particles: u32,
    pub max_constraints: u32,
    pub target_dt_sec: f32,
}

impl Default for XpbdBudget {
    fn default() -> Self {
        Self {
            substeps: 4,
            max_particles: 8_192,
            max_constraints: 32_768,
            target_dt_sec: 1.0 / 60.0,
        }
    }
}

/// Abstract soft-body solver contract allowing future FEM backend swap without scene changes.
pub trait SoftBodySolver: Send + Sync {
    fn name(&self) -> &'static str;
    fn step(&mut self, dt_sec: f32, gravity: Vec3) -> Result<(), PhysicsError>;
    fn particle_count(&self) -> usize;
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_anatomy::{build_hairstyle, build_muscle_specs, build_outfit, evaluate_muscles};
    use studio_rig::{evaluate_skeleton, ParamGraph, PoseControls};
    use studio_schema::{HairstylePreset, OutfitPreset, StyleProfile};

    #[test]
    fn xpbd_survives_600_step_impulse_stress_without_nan_or_clipping() {
        let params = ParamGraph::new_for_style(StyleProfile::Anime);
        let skel = evaluate_skeleton(&params, &PoseControls::from_preset_name("A-Pose"));
        let muscles = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
        let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
        let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);

        let mut solver = XpbdSoftBodySolver::default();
        solver.seed_from_character(&skel, &muscles, &hair.chains, outfit.as_ref());
        assert!(solver.particle_count() > 60);

        for step_idx in 0..600 {
            if step_idx % 90 == 0 {
                solver.apply_impulse(Vec3::new(3.5, 0.8, -2.5));
            }
            solver.step(1.0 / 60.0, Vec3::new(0.0, -9.81, 0.0)).unwrap();
        }
        let (stable, penetrations) = solver.check_stability();
        assert!(stable);
        assert_eq!(penetrations, 0, "expected 0 collider penetrations");
    }
}
