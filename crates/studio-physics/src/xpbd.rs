use studio_anatomy::{EvaluatedMuscle, HairStrandChain, OutfitAsset};
use studio_math::{Capsule3, GpuXpbdCollider, GpuXpbdParams, GpuXpbdParticle, Vec3};
use studio_rig::{EvaluatedSkeleton, HumanoidJoint};

use crate::{PhysicsError, SoftBodySolver, XpbdBudget};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticleKind {
    SoftTissue,
    HairStrand,
    ClothHem,
}

impl ParticleKind {
    #[must_use]
    pub const fn gpu_code(self) -> f32 {
        match self {
            Self::SoftTissue => 0.0,
            Self::HairStrand => 1.0,
            Self::ClothHem => 2.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct XpbdParticle {
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub vel: Vec3,
    pub inv_mass: f32,
    pub parent_index: Option<usize>,
    pub rest_len: f32,
    pub damping: f32,
    pub compliance: f32,
    pub radius_margin: f32,
    pub kind: ParticleKind,
}

/// Real-time Extended Position Based Dynamics solver for muscle tissue, hair chains, and outfit hems.
#[derive(Clone, Debug)]
pub struct XpbdSoftBodySolver {
    pub budget: XpbdBudget,
    pub particles: Vec<XpbdParticle>,
    pub colliders: Vec<Capsule3>,
    pub max_speed_mps: f32,
}

impl Default for XpbdSoftBodySolver {
    fn default() -> Self {
        Self::new(XpbdBudget::default())
    }
}

impl XpbdSoftBodySolver {
    #[must_use]
    pub const fn new(budget: XpbdBudget) -> Self {
        Self {
            budget,
            particles: Vec::new(),
            colliders: Vec::new(),
            max_speed_mps: 6.0,
        }
    }

    /// Rebuilds body capsule colliders from an evaluated skeleton.
    pub fn update_body_colliders(&mut self, skel: &EvaluatedSkeleton) {
        let s = skel.params.height_m / 1.65;
        let hh = skel.params.head_height_m();
        let p = |j: HumanoidJoint| skel.posed_pos(j);
        self.colliders = vec![
            // Head sphere/capsule
            Capsule3::new(
                p(HumanoidJoint::Head) + Vec3::new(0.0, hh * 0.12, 0.0),
                p(HumanoidJoint::Head) + Vec3::new(0.0, hh * 0.48, 0.0),
                hh * 0.36,
            ),
            // Torso core
            Capsule3::new(p(HumanoidJoint::Hips), p(HumanoidJoint::Chest), 0.105 * s),
            Capsule3::new(
                p(HumanoidJoint::Chest),
                p(HumanoidJoint::UpperChest),
                0.115 * s,
            ),
            // Limbs
            Capsule3::new(
                p(HumanoidJoint::LeftUpperArm),
                p(HumanoidJoint::LeftLowerArm),
                0.036 * s,
            ),
            Capsule3::new(
                p(HumanoidJoint::RightUpperArm),
                p(HumanoidJoint::RightLowerArm),
                0.036 * s,
            ),
            Capsule3::new(
                p(HumanoidJoint::LeftUpperLeg),
                p(HumanoidJoint::LeftLowerLeg),
                0.058 * s,
            ),
            Capsule3::new(
                p(HumanoidJoint::RightUpperLeg),
                p(HumanoidJoint::RightLowerLeg),
                0.058 * s,
            ),
        ];
    }

    /// Seeds particles from evaluated muscles (soft tissue), hair chains, and outfit hem.
    pub fn seed_from_character(
        &mut self,
        skel: &EvaluatedSkeleton,
        muscles: &[EvaluatedMuscle],
        hair_chains: &[HairStrandChain],
        outfit: Option<&OutfitAsset>,
    ) {
        self.particles.clear();
        self.update_body_colliders(skel);

        // Soft tissue markers (pinned anchor + dynamic surface belly node).
        for m in muscles.iter().take(26) {
            let anchor_idx = self.particles.len();
            self.particles.push(XpbdParticle {
                pos: m.origin_world,
                prev_pos: m.origin_world,
                vel: Vec3::ZERO,
                inv_mass: 0.0,
                parent_index: None,
                rest_len: 0.0,
                damping: 0.15,
                compliance: 0.0,
                radius_margin: 0.005,
                kind: ParticleKind::SoftTissue,
            });
            let belly = m.center_world;
            let rest = (belly - m.origin_world).length().max(0.01);
            self.particles.push(XpbdParticle {
                pos: belly,
                prev_pos: belly,
                vel: Vec3::ZERO,
                inv_mass: 1.0,
                parent_index: Some(anchor_idx),
                rest_len: rest,
                damping: 0.25,
                compliance: 0.002,
                radius_margin: 0.005,
                kind: ParticleKind::SoftTissue,
            });
        }

        // Hair chains (root pinned, trailing segments simulated with capsule collision push-out).
        for chain in hair_chains {
            let mut prev_idx: Option<usize> = None;
            for (k, &pt) in chain.rest_points.iter().enumerate() {
                let idx = self.particles.len();
                let rest = if k == 0 {
                    0.0
                } else {
                    (pt - chain.rest_points[k - 1]).length().max(0.01)
                };
                self.particles.push(XpbdParticle {
                    pos: pt,
                    prev_pos: pt,
                    vel: Vec3::ZERO,
                    inv_mass: if k == 0 { 0.0 } else { 1.0 },
                    parent_index: prev_idx,
                    rest_len: rest,
                    damping: 0.12,
                    compliance: 0.001,
                    radius_margin: chain.radius_m,
                    kind: ParticleKind::HairStrand,
                });
                prev_idx = Some(idx);
            }
        }

        // Outfit hem cloth particles anchored radially around hips.
        if let Some(o) = outfit {
            for &pt in &o.hem_particles_rest {
                let anchor_idx = self.particles.len();
                let anchor = pt + Vec3::new(0.0, 0.08, 0.0);
                self.particles.push(XpbdParticle {
                    pos: anchor,
                    prev_pos: anchor,
                    vel: Vec3::ZERO,
                    inv_mass: 0.0,
                    parent_index: None,
                    rest_len: 0.0,
                    damping: 0.2,
                    compliance: 0.0,
                    radius_margin: 0.008,
                    kind: ParticleKind::ClothHem,
                });
                self.particles.push(XpbdParticle {
                    pos: pt,
                    prev_pos: pt,
                    vel: Vec3::ZERO,
                    inv_mass: 1.0,
                    parent_index: Some(anchor_idx),
                    rest_len: 0.08,
                    damping: 0.22,
                    compliance: 0.003,
                    radius_margin: 0.012,
                    kind: ParticleKind::ClothHem,
                });
            }
        }
    }

    /// Applies an external velocity impulse to all dynamic particles (for stress/motion testing).
    pub fn apply_impulse(&mut self, impulse: Vec3) {
        for p in &mut self.particles {
            if p.inv_mass > 0.0 {
                p.vel = (p.vel + impulse * p.inv_mass).clamp_length_max(self.max_speed_mps);
            }
        }
    }

    /// Checks whether all particles stay finite and outside capsule colliders (hair/cloth).
    #[must_use]
    pub fn check_stability(&self) -> (bool, usize) {
        let mut penetrations = 0usize;
        for p in &self.particles {
            if !p.pos.is_finite() || !p.vel.is_finite() {
                return (false, usize::MAX);
            }
            if matches!(p.kind, ParticleKind::HairStrand | ParticleKind::ClothHem)
                && p.inv_mass > 0.0
            {
                for cap in &self.colliders {
                    if cap.signed_distance(p.pos) < -0.005 {
                        penetrations += 1;
                    }
                }
            }
        }
        (true, penetrations)
    }

    #[must_use]
    pub fn pack_gpu_particles(&self) -> Vec<GpuXpbdParticle> {
        self.particles
            .iter()
            .map(|p| GpuXpbdParticle {
                pos_inv_mass: [p.pos.x, p.pos.y, p.pos.z, p.inv_mass],
                prev_rest_len: [p.prev_pos.x, p.prev_pos.y, p.prev_pos.z, p.rest_len],
                vel_damping: [p.vel.x, p.vel.y, p.vel.z, p.damping],
                constraint: [
                    p.parent_index.map_or(-1.0, |idx| idx as f32),
                    p.compliance,
                    p.radius_margin,
                    p.kind.gpu_code(),
                ],
            })
            .collect()
    }

    #[must_use]
    pub fn pack_gpu_colliders(&self) -> Vec<GpuXpbdCollider> {
        self.colliders
            .iter()
            .map(|c| GpuXpbdCollider {
                a_radius: [c.a.x, c.a.y, c.a.z, c.radius],
                b_pad: [c.b.x, c.b.y, c.b.z, 0.0],
            })
            .collect()
    }

    #[must_use]
    pub fn gpu_params(&self, dt_sec: f32, gravity: Vec3) -> GpuXpbdParams {
        let substeps = self.budget.substeps.max(1);
        GpuXpbdParams {
            gravity_dt: [gravity.x, gravity.y, gravity.z, dt_sec / substeps as f32],
            counts: [
                self.particles.len() as f32,
                self.colliders.len() as f32,
                self.max_speed_mps,
                substeps as f32,
            ],
        }
    }
}

impl SoftBodySolver for XpbdSoftBodySolver {
    fn name(&self) -> &'static str {
        "XPBD"
    }

    fn step(&mut self, dt_sec: f32, gravity: Vec3) -> Result<(), PhysicsError> {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return Err(PhysicsError::StepFailed(format!(
                "invalid dt_sec: {dt_sec}"
            )));
        }
        let substeps = self.budget.substeps.max(1);
        let h = dt_sec.min(0.05) / substeps as f32;
        let max_v = self.max_speed_mps;

        for _ in 0..substeps {
            // Predict positions with damped semi-implicit Euler integration.
            for p in &mut self.particles {
                if p.inv_mass <= 0.0 {
                    p.prev_pos = p.pos;
                    continue;
                }
                p.prev_pos = p.pos;
                let damped_v = p.vel * (1.0 - p.damping * h).clamp(0.0, 1.0);
                let next_v = (damped_v + gravity * h).clamp_length_max(max_v);
                p.vel = next_v;
                p.pos += next_v * h;
            }

            // Distance constraints against parent anchor.
            let n = self.particles.len();
            for i in 0..n {
                if self.particles[i].inv_mass <= 0.0 {
                    continue;
                }
                let Some(parent) = self.particles[i].parent_index else {
                    continue;
                };
                if parent >= n {
                    continue;
                }
                let p_pos = self.particles[parent].pos;
                let cur_pos = self.particles[i].pos;
                let rest = self.particles[i].rest_len;
                let alpha = self.particles[i].compliance / (h * h).max(1e-8);
                let delta = cur_pos - p_pos;
                let len = delta.length();
                if len > 1e-6 {
                    let c = len - rest;
                    let w_i = self.particles[i].inv_mass;
                    let w_sum = w_i + self.particles[parent].inv_mass + alpha;
                    let lambda = -c / w_sum.max(1e-6);
                    let corr = (delta / len) * lambda;
                    self.particles[i].pos += corr * w_i;
                }
            }

            // Capsule collider projection for hair & cloth particles.
            for p in &mut self.particles {
                if p.inv_mass <= 0.0 {
                    continue;
                }
                if matches!(p.kind, ParticleKind::HairStrand | ParticleKind::ClothHem) {
                    for cap in &self.colliders {
                        let (pushed, moved) = cap.push_out(p.pos, p.radius_margin);
                        if moved {
                            p.pos = pushed;
                        }
                    }
                }
                p.vel = ((p.pos - p.prev_pos) / h).clamp_length_max(max_v);
                if !p.pos.is_finite() || !p.vel.is_finite() {
                    return Err(PhysicsError::StepFailed(
                        "NaN/Inf detected in XPBD state".to_owned(),
                    ));
                }
            }
        }

        Ok(())
    }

    fn particle_count(&self) -> usize {
        self.particles.len()
    }
}
