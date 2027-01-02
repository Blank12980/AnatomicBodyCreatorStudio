mod face;
mod locomotion;
mod steps;
use locomotion::Leg;
use steps::Turn;

use studio_anatomy::blender_asset::hair::Coiffure;
use studio_anatomy::{ActionPose, CausalDeformParams, SculptedCharacterAsset};
use studio_math::Vec3;
use studio_physics::hair::HairSolver;
use studio_physics::{AnatomicalSoftBodySolver, SoftTissueInputs, SoftTissuePhysicsConfig};
use studio_schema::{CharacterGender, PhysicsMotionMode};

// Sample the motion and its acceleration on the same clock, independently of
// render rate. Only the last sample of a frame requires CPU skinning and upload.
const HZ: f64 = 240.0;
const STEP: f32 = 1.0 / HZ as f32;

/// The same angle between -180 and 180 degrees.
fn wrapped(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

#[derive(Clone, Copy, Default)]
struct MotionSample {
    pose: ActionPose,
    sway: f32,
    lift: f32,
    twist_deg: f32,
}

impl MotionSample {
    fn at(mode: PhysicsMotionMode, time: f32, leg: &Leg) -> Self {
        match mode {
            PhysicsMotionMode::IdleBreath => Self::default(),
            PhysicsMotionMode::Bounce => Self::jump(time, leg),
            PhysicsMotionMode::Run => Self::run(time, leg),
            PhysicsMotionMode::WalkSway => Self::walk(time, leg),
            PhysicsMotionMode::SpinTurn => Self::around(time, leg),
        }
    }

    fn blend(self, target: Self, t: f32) -> Self {
        let weight = t * t * (3.0 - 2.0 * t);
        Self {
            pose: locomotion::interpolate(self.pose, target.pose, weight),
            sway: self.sway + weight * (target.sway - self.sway),
            lift: self.lift + weight * (target.lift - self.lift),
            twist_deg: self.twist_deg + weight * (target.twist_deg - self.twist_deg),
        }
    }

    /// The end of a turn that leads back to the neutral stand.
    fn settled(self, turn: Turn, time: f32) -> Self {
        let left = turn.seconds() - time;
        self.blend(Self::default(), 1.0 - (left / 0.45).min(1.0))
    }
}

#[derive(Default)]
pub(super) struct LiveMotion {
    solver: AnatomicalSoftBodySolver,
    face: face::FaceSolver,
    pub(super) hair: HairSolver,
    pub(super) mode: PhysicsMotionMode,
    pub(super) paused: bool,
    pub(super) slow: bool,
    /// The figure changes under a slider. Hair does not wait for its measures.
    pub(super) hasty: bool,
    /// What the hair moved on last.
    locks: Option<Coiffure>,
    pending_ticks: f64,
    ticks: u64,
    mode_ticks: u64,
    /// Way back to the front when the figure stands with its back to it.
    home: Option<Turn>,
    previous: MotionSample,
    current: MotionSample,
}

impl LiveMotion {
    pub(super) fn select(&mut self, mode: PhysicsMotionMode) {
        if mode != self.mode {
            self.previous = self.current;
            self.mode = mode;
            self.mode_ticks = 0;
            let from = self.current.pose.heading;
            let still = mode == PhysicsMotionMode::IdleBreath && from.abs() > 8.0;
            self.home = still.then_some(Turn { from, angle: -from });
        }
    }

    pub(super) fn reset_physics(&mut self) {
        self.solver.reset();
        self.face = Default::default();
        self.hair.clear();
    }

    pub(super) fn test_impulse(&mut self) {
        self.hair.impulse();
        self.solver
            .apply_impulse(Vec3::new(0.14, -0.68, 0.18), 0.45);
    }

    pub(super) fn advance(
        &mut self,
        dt: f32,
        asset: &SculptedCharacterAsset,
        p: &mut CausalDeformParams,
        cfg: &SoftTissuePhysicsConfig,
    ) -> bool {
        self.pending_ticks += f64::from(dt.clamp(0.0, 0.25)) * HZ;
        let steps = self.pending_ticks.floor() as u32;
        self.pending_ticks -= f64::from(steps);
        if steps == 0 {
            return false;
        }

        let leg = Leg::new(asset, p);
        let old_face = p.face_motion;
        let animate_face = cfg.enabled && p.portrait.motion > 0.;
        if !animate_face {
            self.face = Default::default();
            p.face_motion = Default::default();
        }
        let old_pose = p.action;
        let old_breath = p.breath_phase;
        let old_offsets = p.soft_offsets;
        let old_motion = Vec3::new(p.motion_sway_x, p.motion_offset_y, p.motion_twist_deg);
        // The same bounds as the mesh, so the motion matches what is drawn.
        let female = asset.gender == CharacterGender::Female;
        let mut form = p.resolved(female).into_owned();
        let mut input = SoftTissueInputs {
            bust_volume: (1.0
                + form.bust_size
                + p.body_fat * 0.24
                + form.bust_fullness * 0.14
                + form.bust_base_width * 0.09
                + form.bust_lower_fullness * 0.12)
                .clamp(0.2, 2.5),
            bust_ptosis: form.bust_ptosis,
            breast_centres: Some(asset.breast_centres(&form)),
            breast_motion: !p.youthful(),
            breast_firmness: form.bust_firmness,
            breast_support: form.bust_support(),
            breast_asymmetry: 0.2 * form.bust_asymmetry,
            glute_volume: (1.0
                + p.glute_volume
                + p.glute_width * 0.3
                + p.body_fat * 0.25
                + p.glute_upper_fullness * 0.12
                - p.glute_fold * 0.035)
                .clamp(0.2, 2.5),
            glute_lift: p.glute_lift,
            is_female: female,
            ..Default::default()
        };
        // The cut and the figure stay the same for all steps of a frame.
        let last = self.locks.take().filter(|_| self.hasty && p.hair_style > 0);
        let locks = asset.known_coiffure(p).or(last);
        let locks = locks.or_else(|| asset.coiffure(p));
        if locks.is_none() {
            self.hair.clear();
        }
        for _ in 0..steps {
            self.ticks += 1;
            self.mode_ticks += 1;
            let tick = match self.mode {
                PhysicsMotionMode::Bounce => self.mode_ticks % 360,
                PhysicsMotionMode::Run => self.mode_ticks % 160,
                PhysicsMotionMode::WalkSway => self.mode_ticks % steps::STRIDE,
                PhysicsMotionMode::SpinTurn => self.mode_ticks % steps::around(),
                PhysicsMotionMode::IdleBreath => self.mode_ticks,
            };
            let time = tick as f32 * STEP;
            let sample = match self.home {
                Some(turn) if time < turn.seconds() => turn.at(time, &leg).settled(turn, time),
                _ => MotionSample::at(self.mode, time, &leg),
            };
            // A figure that still faces another way takes longer to come
            // around.
            let far = match self.home {
                None => wrapped(sample.pose.heading - self.previous.pose.heading).abs(),
                Some(_) => 0.0,
            };
            let blend = 77.0 + 1.2 * far;
            let motion = if (self.mode_ticks as f32) < blend {
                self.previous.blend(sample, self.mode_ticks as f32 / blend)
            } else {
                sample
            };
            let turned = wrapped(motion.pose.heading - self.current.pose.heading);
            let twisted = motion.twist_deg - self.current.twist_deg;
            input.torso_ang_vel_y = (turned + twisted).to_radians() / STEP;
            self.current = motion;

            p.breath_phase = self.ticks as f32 * STEP * 1.45;
            p.action = motion.pose;
            p.motion_offset_y = motion.lift;
            p.motion_sway_x = motion.sway;
            p.motion_twist_deg = motion.twist_deg;
            let pose = asset.torso_pose(p);
            // Arms carry the attachments with them while they swing.
            form.action = p.action;
            input.breast_centres = Some(asset.breast_centres(&form));
            let speed = match self.mode {
                PhysicsMotionMode::Run => 0.45 * 3.0 / 0.66,
                PhysicsMotionMode::WalkSway => MotionSample::walking_speed(&leg),
                _ => 0.0,
            };
            if animate_face {
                p.face_motion = self.face.step(asset.hair_pose(p, pose), cfg);
            }
            if let Some(locks) = &locks {
                self.hair.step(locks, &locks.scene(asset, p), cfg, speed);
            }
            input.chest_anchor = pose.chest_anchor;
            input.chest_rot = pose.chest_rot;
            input.hips_anchor = pose.hips_anchor;
            input.hips_rot = pose.hips_rot;
            p.soft_offsets = self.solver.step(STEP, cfg, &input);
        }
        self.locks = locks;
        // Compare independently against the last displayed pose. Opposing axes
        // must not cancel, and a slow breath must accumulate between redraws.
        let motion = Vec3::new(p.motion_sway_x, p.motion_offset_y, p.motion_twist_deg);
        if self.hair.sample(&mut p.hair_offsets)
            || old_face != p.face_motion
            || old_pose != p.action
            || p.soft_offsets.max_delta(&old_offsets) > 0.00004
            || (motion - old_motion).abs().max_element() > 0.00008
            || (p.breath_phase.sin() - old_breath.sin()).abs() > 0.012
        {
            return true;
        }
        p.motion_sway_x = old_motion.x;
        p.motion_offset_y = old_motion.y;
        p.motion_twist_deg = old_motion.z;
        p.breath_phase = old_breath;
        p.soft_offsets = old_offsets;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use studio_anatomy::SoftTissueFrameOffsets;

    fn mannequin(sex: &str) -> SculptedCharacterAsset {
        let file = format!("../../assets/characters/{sex}_canon.abcs");
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        SculptedCharacterAsset::load_from_path(&path).unwrap()
    }

    fn character() -> SculptedCharacterAsset {
        mannequin("female")
    }

    /// Figures whose arms have the least room, from slim to heavy.
    fn crowded() -> Vec<(&'static str, CausalDeformParams)> {
        let with = |edit: &dyn Fn(&mut CausalDeformParams)| {
            let mut p = CausalDeformParams {
                hair_style: 0,
                outfit_style: 1,
                ..Default::default()
            };
            edit(&mut p);
            p
        };
        let peony = studio_anatomy::blender_asset::couture::Scheme::Peony;
        vec![
            ("mira", CausalDeformParams::mira()),
            ("peony", CausalDeformParams::illustrated(peony)),
            (
                "curves",
                with(&|p| {
                    p.set_bust(studio_schema::BustPreset::Large);
                    (p.glute_volume, p.glute_width, p.hip_roundness) = (1.2, 0.8, 0.8);
                    (p.pelvis_width, p.shoulder_width) = (0.6, -0.4);
                }),
            ),
            (
                "heavy",
                with(&|p| {
                    (p.body_fat, p.belly_size, p.waist_fat) = (1.0, 1.0, 1.0);
                    (p.thigh_fat, p.arm_fat) = (1.0, 0.8);
                    p.shoulder_abduction_deg = -20.0;
                }),
            ),
        ]
    }

    #[test]
    fn arms_stay_outside_the_body_in_every_clip() {
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::MeshDetailLevel;
        let bodies = ["female", "male"].map(mannequin);
        let cfg = SoftTissuePhysicsConfig::default();
        std::thread::scope(|threads| {
            for asset in &bodies {
                for (name, look) in crowded() {
                    let cfg = &cfg;
                    threads.spawn(move || {
                        for mode in PhysicsMotionMode::ALL {
                            let mut p = look.clone();
                            let mut live = LiveMotion::default();
                            live.select(mode);
                            for frame in 0..5 {
                                live.advance(0.23, asset, &mut p, cfg);
                                let ch =
                                    deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
                                let deep = ch.arm_overlap(asset) * 1000.0;
                                let who = asset.gender;
                                assert!(
                                    deep < 0.5,
                                    "{who:?} {name} {mode:?} {frame}: {deep:.1} mm"
                                );
                            }
                        }
                    });
                }
            }
        });
    }

    /// Skin below cloth, cloth below cloth and arms beside the cloth.
    #[test]
    fn clothes_of_the_closet_stay_in_order_in_every_clip() {
        use studio_anatomy::blender_asset::couture::closet::Outfit;
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::MeshDetailLevel;
        let bodies = ["female", "male"].map(mannequin);
        let cfg = SoftTissuePhysicsConfig::default();
        std::thread::scope(|threads| {
            for asset in &bodies {
                for &outfit in Outfit::ALL {
                    let cfg = &cfg;
                    threads.spawn(move || {
                        for mode in PhysicsMotionMode::ALL {
                            let mut p = CausalDeformParams {
                                hair_style: 0,
                                ..Default::default()
                            };
                            p.choose_closet(outfit);
                            let mut live = LiveMotion::default();
                            live.select(mode);
                            for frame in 0..3 {
                                live.advance(0.23, asset, &mut p, cfg);
                                live.advance(0.23, asset, &mut p, cfg);
                                let ch =
                                    deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
                                let [skin, cloth] = ch.cloth_clashes(asset, &p.closet);
                                let clashes = [
                                    ("skin", skin, 0.002),
                                    ("cloth", cloth, 0.006),
                                    ("arm", ch.arm_in_cloth(asset), 0.004),
                                ];
                                for (what, clash, most) in clashes {
                                    let who = asset.gender;
                                    assert!(
                                        clash.deep < most,
                                        "{who:?} {outfit:?} {mode:?} {frame}: {what} {clash:?}"
                                    );
                                }
                            }
                        }
                    });
                }
            }
        });
    }

    #[test]
    fn hair_keeps_moving_while_a_slider_changes_the_figure() {
        let asset = character();
        let cfg = SoftTissuePhysicsConfig::default();
        let mut p = CausalDeformParams {
            hair_style: CausalDeformParams::DESIGNED_HAIR,
            ..Default::default()
        };
        let mut live = LiveMotion::default();
        live.select(PhysicsMotionMode::Bounce);
        live.advance(0.05, &asset, &mut p, &cfg);
        let first = live.locks.clone().unwrap();

        // Nothing is measured or cut on the way of a slider.
        live.hasty = true;
        for k in 1..=6 {
            p.belly_size = 0.1 * k as f32;
            p.hair.length = 0.5 + 0.05 * k as f32;
            let before = p.hair_offsets.clone();
            assert!(live.advance(0.05, &asset, &mut p, &cfg));
            assert!(asset.known_coiffure(&p).is_none());
            assert!(live.locks.as_ref().unwrap().is_same(&first));
            assert!(!before.is_empty() && p.hair_offsets != before);
        }
        // What another thread has finished is taken up, and after the slider
        // everything is made right away.
        let ready = asset.coiffure(&p).unwrap();
        live.advance(0.05, &asset, &mut p, &cfg);
        assert!(live.locks.as_ref().unwrap().is_same(&ready));
        live.hasty = false;
        p.hair.length = 0.2;
        live.advance(0.05, &asset, &mut p, &cfg);
        let last = asset.known_coiffure(&p).unwrap();
        assert!(live.locks.as_ref().unwrap().is_same(&last) && !last.is_same(&ready));
        // A bare head has nothing to wait for either.
        live.hasty = true;
        p.hair_style = 0;
        live.advance(0.05, &asset, &mut p, &cfg);
        assert!(live.locks.is_none() && p.hair_offsets.is_empty());
    }

    #[test]
    fn portrait_motion_is_rate_independent_and_preserves_manual_targets() {
        let asset = character();
        let run = |fps: u32| {
            let mut live = LiveMotion::default();
            let mut p = CausalDeformParams::astra();
            p.eye_yaw_deg = 8.;
            p.eye_pitch_deg = -5.;
            p.hair_style = 0;
            let mut cfg = SoftTissuePhysicsConfig::default();
            let mut frames = vec![];
            for i in 0..(fps * 3) {
                if i == fps / 2 {
                    p.head_yaw_deg = 18.;
                }
                if i == fps {
                    live.select(PhysicsMotionMode::Bounce);
                }
                live.advance(1. / fps as f32, &asset, &mut p, &cfg);
                if (i + 1) % (fps / 30) == 0 {
                    frames.push(p.face_motion);
                }
            }
            assert!(frames[15].gaze_yaw_deg < -3.);
            assert!(frames[29].gaze_yaw_deg.abs() < 1.);
            assert!(frames.iter().any(|p| p.blink > 0.98));
            assert!(frames.iter().any(|p| p.cheek_m.length() > 0.00002));
            assert!(frames.iter().all(|p| p.cheek_m.length() <= 0.00251));
            assert_eq!(
                (p.eye_yaw_deg, p.eye_pitch_deg, p.blink_weight),
                (8., -5., 0.)
            );
            cfg.enabled = false;
            live.advance(1. / 30., &asset, &mut p, &cfg);
            assert_eq!(p.face_motion, Default::default());
            frames
        };
        let reference = run(120);
        for fps in [30, 60] {
            assert_eq!(reference, run(fps));
        }
    }
    #[test]
    fn all_live_modes_follow_the_same_trajectory_at_different_frame_rates() {
        let asset = character();
        let cfg = SoftTissuePhysicsConfig::default();
        let simulate = |fps| {
            let mut live = LiveMotion::default();
            let mut p = CausalDeformParams {
                bust_size: 0.7,
                spine_arch_deg: 7.0,
                hair_style: 3,
                ..Default::default()
            };
            let mut samples = Vec::new();
            for mode in PhysicsMotionMode::ALL {
                live.select(mode);
                for i in 1..=fps * 2 {
                    live.advance(1.0 / fps as f32, &asset, &mut p, &cfg);
                    if i % (fps / 15) == 0 {
                        samples.push((p.soft_offsets, p.hair_offsets.clone()));
                    }
                }
            }
            samples
        };
        let reference = simulate(120);
        for fps in [15, 30, 60] {
            let samples = simulate(fps);
            assert_eq!(samples.len(), reference.len());
            for ((a, locks), (b, other)) in reference.iter().zip(samples) {
                assert!(a.max_delta(&b) < 0.0001, "trajectory diverged at {fps} FPS");
                assert!(!locks.is_empty());
                assert_eq!(locks, &other, "hair diverged at {fps} FPS");
            }
        }
        for (mode, samples) in PhysicsMotionMode::ALL
            .into_iter()
            .zip(reference.chunks_exact(30))
        {
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for (s, _) in &samples[10..] {
                lo = lo.min(s.breast_l.disp_m);
                hi = hi.max(s.breast_l.disp_m);
            }
            let range = hi - lo;
            match mode {
                PhysicsMotionMode::IdleBreath => assert!(range.length() < 0.001),
                PhysicsMotionMode::Bounce => {
                    assert!((0.010..0.065).contains(&range.y));
                    assert!((0.002..0.015).contains(&range.z));
                }
                PhysicsMotionMode::Run => {
                    assert!(range.x > 0.001 && range.y > 0.007, "run {range:?}");
                }
                PhysicsMotionMode::WalkSway => assert!((0.002..0.020).contains(&range.y)),
                PhysicsMotionMode::SpinTurn => assert!(range.x > 0.001 && range.z > 0.0005),
            }
        }
    }

    #[test]
    fn airborne_jump_has_ballistic_root_and_landing_flexes_both_knees() {
        let asset = character();
        let leg = Leg::new(&asset, &CausalDeformParams::default());
        let jump = |t| MotionSample::jump(t, &leg);
        let mid = jump(0.74);
        assert!(mid.lift > 0.20);
        let acceleration =
            (jump(0.84).pose.root_y - 2.0 * mid.pose.root_y + jump(0.64).pose.root_y) / 0.01;
        assert!((acceleration + 9.81).abs() < 0.001);
        for t in [0.36, 1.12] {
            let stance = jump(t);
            assert_eq!(stance.lift, 0.0);
            assert!(stance.pose.root_y < -0.1 && stance.pose.knee.iter().all(|&k| k > 50.0));
            assert!(stance.pose.lean > 15.0);
        }
        let a = MotionSample::run(0.0, &leg).pose;
        let b = MotionSample::run(1.0 / 3.0, &leg).pose;
        assert!(a.shoulder[0] < a.shoulder[1] && a.thigh[0] > a.thigh[1]);
        assert!((a.thigh[0] - b.thigh[1]).abs() < 0.01 && (a.elbow[1] - b.elbow[0]).abs() < 0.01);
    }

    /// Undersides of the heels and of the balls of both feet.
    fn soles(asset: &SculptedCharacterAsset) -> [[Vec<usize>; 2]; 2] {
        let skin = asset.submeshes.iter().find(|s| s.material_id == 7).unwrap();
        let [ankle, ball] = ["Foot.L", "Toes.L"]
            .map(|name| asset.bones.iter().find(|b| b.name == name).unwrap())
            .map(|bone| bone.head_rest);
        [1.0, -1.0].map(|side| {
            [ankle.z - 0.024, ball.z - 0.006].map(|z| {
                let under = |p: Vec3| p.y < 0.012 && p.x * side > 0.0 && (p.z - z).abs() < 0.010;
                let all = skin.vertices.iter().enumerate();
                let found: Vec<_> = all.filter(|(_, v)| under(v.pos)).map(|(i, _)| i).collect();
                assert!(found.len() > 3);
                found
            })
        })
    }

    #[test]
    fn feet_that_carry_weight_stay_where_they_stand() {
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::MeshDetailLevel;
        let load = |name: &str| {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters");
            SculptedCharacterAsset::load_from_path(&root.join(name)).unwrap()
        };
        let assets = [character(), load("male_canon.abcs")];
        let long = CausalDeformParams {
            leg_length: 0.7,
            foot_size: -0.3,
            hip_tilt_deg: 6.0,
            ..Default::default()
        };
        let looks = [CausalDeformParams::default(), long];
        std::thread::scope(|threads| {
            for (asset, look) in assets
                .iter()
                .flat_map(|a| looks.iter().map(move |p| (a, p)))
            {
                for mode in [PhysicsMotionMode::WalkSway, PhysicsMotionMode::SpinTurn] {
                    threads.spawn(move || {
                        let soles = soles(asset);
                        let mut p = look.clone();
                        (p.hair_style, p.outfit_style) = (0, 0);
                        let leg = Leg::new(asset, &p);
                        let walks = mode == PhysicsMotionMode::WalkSway;
                        let belt = f32::from(u8::from(walks)) * MotionSample::walking_speed(&leg);
                        let mut live = LiveMotion::default();
                        live.select(mode);
                        live.advance(0.25, asset, &mut p, &SoftTissuePhysicsConfig::default());
                        live.advance(0.10, asset, &mut p, &SoftTissuePhysicsConfig::default());
                        let dt = 0.05;
                        // Middle of the undersides in one pose.
                        let read = |p: &CausalDeformParams| {
                            let ch = deform_sculpted_character(asset, p, MeshDetailLevel::Draft);
                            let skin = ch.submeshes.iter().find(|s| s.material_id == 7).unwrap();
                            soles.each_ref().map(|foot| {
                                foot.each_ref().map(|all| {
                                    let sum: Vec3 = all.iter().map(|&i| skin.vertices[i].pos).sum();
                                    sum / all.len() as f32
                                })
                            })
                        };
                        let level = read(&CausalDeformParams {
                            hip_tilt_deg: 0.0,
                            ..look.clone()
                        });
                        let mut last: Option<[[Vec3; 2]; 2]> = None;
                        let (mut firm, mut frames) = (0, 0);
                        for frame in 0..32 {
                            live.advance(dt, asset, &mut p, &SoftTissuePhysicsConfig::default());
                            let at = read(&p);
                            let before = last.replace(at);
                            let Some(before) = before else { continue };
                            frames += 1;
                            let mut stands = false;
                            let points = before.iter().flatten().zip(at.iter().flatten());
                            for ((a, b), level) in points.zip(level.iter().flatten()) {
                                if a.y.max(b.y) > level.y + 0.003 {
                                    continue;
                                }
                                stands = true;
                                let slip = (*b - *a + Vec3::Z * (belt * dt)).with_y(0.0).length();
                                let who = asset.gender;
                                assert!(slip < 0.004, "{who:?} {mode:?} {frame}: {slip}");
                            }
                            firm += usize::from(stands);
                        }
                        assert!(firm * 10 > frames * 9, "{mode:?}: {firm} of {frames}");
                    });
                }
            }
        });
    }

    #[test]
    fn the_figure_turns_around_and_steps_back_to_the_front() {
        let asset = character();
        let cfg = SoftTissuePhysicsConfig::default();
        let mut p = CausalDeformParams {
            hair_style: 0,
            ..Default::default()
        };
        let mut live = LiveMotion::default();
        live.select(PhysicsMotionMode::SpinTurn);
        let mut last = 0.0;
        let mut whole = 0.0;
        let mut follow = |live: &mut LiveMotion, p: &mut CausalDeformParams| {
            live.advance(STEP, &asset, p, &cfg);
            let step = wrapped(p.action.heading - last);
            last = p.action.heading;
            assert!(step.abs() < 1.0, "jumped by {step}");
            whole += step;
            whole
        };
        // The back is shown after two seconds, the front after five.
        for tick in 0..steps::around() {
            let way = follow(&mut live, &mut p);
            match tick {
                530 => assert!((way - 180.0).abs() < 0.5, "{way}"),
                1270 => assert!((way - 360.0).abs() < 0.5, "{way}"),
                _ => {}
            }
        }
        for _ in 0..500 {
            follow(&mut live, &mut p);
        }
        // Every other clip finds the way back to the front from there.
        let others = PhysicsMotionMode::ALL.into_iter();
        for mode in others.filter(|&m| m != PhysicsMotionMode::SpinTurn) {
            let mut live = LiveMotion {
                mode: PhysicsMotionMode::SpinTurn,
                current: live.current,
                ..Default::default()
            };
            let mut p = p.clone();
            assert!(p.action.heading.abs() > 170.0);
            live.select(mode);
            let mut last = p.action.heading;
            for _ in 0..600 {
                live.advance(STEP, &asset, &mut p, &cfg);
                assert!(wrapped(p.action.heading - last).abs() < 1.6, "{mode:?}");
                last = p.action.heading;
            }
            assert!(last.abs() < 0.01, "{mode:?}: {last}");
        }
    }

    #[test]
    fn camellia_stance_preserves_boot_clearance_in_both_clips() {
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::MeshDetailLevel;
        let asset = character();
        for mode in [PhysicsMotionMode::Run, PhysicsMotionMode::Bounce] {
            let mut p = CausalDeformParams::camellia();
            let mut live = LiveMotion::default();
            live.select(mode);
            let mut min_height = f32::INFINITY;
            let mut max_height = f32::NEG_INFINITY;
            for frame in 1..=90 {
                live.advance(
                    1. / 60.,
                    &asset,
                    &mut p,
                    &SoftTissuePhysicsConfig::default(),
                );
                if ![8, 20, 33, 44, 51, 62, 80].contains(&frame) {
                    continue;
                }
                let ch = deform_sculpted_character(&asset, &p, MeshDetailLevel::Draft);
                // A separating plane rotates with the pelvis. In world X
                // the leading foot can project over the trailing shoe.
                let across = asset.torso_pose(&p).hips_rot * Vec3::X;
                let mut inside = [f32::INFINITY; 2];
                let mut sole = f32::INFINITY;
                for m in &ch.submeshes {
                    let (i, side) = match m.vertices.first().map(|v| v.part_id) {
                        Some(204) => (0, 1.),
                        Some(206) => (1, -1.),
                        _ => continue,
                    };
                    for v in &m.vertices {
                        assert!(v.pos.is_finite());
                        inside[i] = inside[i].min(v.pos.dot(across) * side);
                        sole = sole.min(v.pos.y);
                    }
                }
                let gap = inside[0] + inside[1];
                assert!(
                    gap.is_finite() && gap > 0.,
                    "{mode:?} at {frame}: gap {gap}"
                );
                min_height = min_height.min(sole);
                max_height = max_height.max(sole);
            }
            if mode == PhysicsMotionMode::Bounce {
                assert!(max_height - min_height > 0.14);
            }
        }
    }

    #[test]
    fn run_contacts_have_continuous_velocity_and_do_not_lock_the_knee() {
        let asset = character();
        let leg = Leg::new(&asset, &CausalDeformParams::default());
        let sample = |t: f32| MotionSample::run(t, &leg).pose;
        let dt = 0.001;
        for t in [0.22, 1.0 / 3.0, 1.0 / 3.0 + 0.22, 2.0 / 3.0] {
            let incoming = (sample(t).root_y - sample(t - dt).root_y) / dt;
            let outgoing = (sample(t + dt).root_y - sample(t).root_y) / dt;
            assert!(
                (incoming - outgoing).abs() < 0.025,
                "contact {t}: {incoming} -> {outgoing}"
            );
        }
        for tick in 0..160 {
            let pose = sample(tick as f32 * STEP);
            assert!(
                pose.knee.iter().all(|k| *k > 3.0 && *k < 132.0),
                "tick {tick}: {pose:?}"
            );
        }
    }

    #[test]
    fn simulated_excursion_increases_with_each_silhouette_in_both_clips() {
        use studio_schema::BustPreset;
        let asset = character();
        for mode in [PhysicsMotionMode::Bounce, PhysicsMotionMode::Run] {
            let mut ranges = Vec::new();
            for preset in BustPreset::ALL {
                let mut p = CausalDeformParams::default();
                p.set_bust(preset);
                let mut live = LiveMotion::default();
                live.select(mode);
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for tick in 0..720 {
                    live.advance(STEP, &asset, &mut p, &SoftTissuePhysicsConfig::default());
                    if tick >= 360 {
                        let y = p.soft_offsets.breast_l.disp_m.y;
                        lo = lo.min(y);
                        hi = hi.max(y);
                    }
                }
                ranges.push(hi - lo);
            }
            assert!((0.0005..0.005).contains(&ranges[0]), "{ranges:?}");
            assert!(
                ranges[1] > 0.008 && ranges[2] > ranges[1] * 1.15 && ranges[2] < 0.065,
                "{ranges:?}"
            );
        }
    }

    #[test]
    fn bra_clears_the_ribs_on_landing_and_during_both_running_steps() {
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::{BustPreset, MeshDetailLevel};

        // Segment vs triangle. Test the actual rendered edges against the
        // adjacent ribcage, where the returning lower pole used to cut in.
        fn crosses([a, b, c]: [Vec3; 3], p: Vec3, q: Vec3) -> bool {
            let n = (b - a).cross(c - a);
            let d = n.dot(p - a);
            let e = n.dot(q - a);
            if d * e >= 0.0 {
                return false;
            }
            let hit = p.lerp(q, d / (d - e));
            [(a, b), (b, c), (c, a)]
                .into_iter()
                .all(|(u, v)| n.dot((v - u).cross(hit - u)) >= 0.0)
        }
        let asset = character();
        let rest = asset.submeshes.iter().find(|s| s.material_id == 7).unwrap();
        let ribs = rest
            .indices
            .chunks_exact(3)
            .filter(|tri| {
                tri.iter().any(|&i| {
                    let p = rest.vertices[i as usize].pos;
                    (1.14..1.18).contains(&p.y) && (0.08..0.11).contains(&p.x.abs()) && p.z > 0.03
                })
            })
            .collect::<Vec<_>>();
        assert!(!ribs.is_empty());
        for (mode, warmup, frames) in [
            (PhysicsMotionMode::Bounce, 540, [31, 71]),
            (PhysicsMotionMode::Run, 440, [16, 36]),
        ] {
            let mut p = CausalDeformParams {
                outfit_style: CausalDeformParams::BLACK_UNDERWEAR,
                ..Default::default()
            };
            p.set_bust(BustPreset::Large);
            let mut live = LiveMotion::default();
            live.select(mode);
            for tick in 1..=warmup + frames[1] {
                live.advance(
                    1.0 / 60.0,
                    &asset,
                    &mut p,
                    &SoftTissuePhysicsConfig::default(),
                );
                if !frames.contains(&(tick - warmup)) {
                    continue;
                }
                let model = deform_sculpted_character(&asset, &p, MeshDetailLevel::Standard);
                let skin = model.submeshes.iter().find(|s| s.material_id == 7).unwrap();
                let bra = model
                    .submeshes
                    .iter()
                    .find(|s| s.material_id == 19)
                    .unwrap();
                for face in &ribs {
                    let tri = [face[0], face[1], face[2]].map(|i| skin.vertices[i as usize].pos);
                    let low = tri[0].min(tri[1]).min(tri[2]);
                    let high = tri[0].max(tri[1]).max(tri[2]);
                    for f in bra.indices.chunks_exact(3) {
                        let [a, b, c] = [f[0], f[1], f[2]].map(|i| bra.vertices[i as usize].pos);
                        if a.max(b).max(c).cmplt(low).any() || a.min(b).min(c).cmpgt(high).any() {
                            continue;
                        }
                        assert!(
                            !crosses(tri, a, b) && !crosses(tri, b, c) && !crosses(tri, c, a),
                            "bra entered ribs on {mode:?} frame {}",
                            tick - warmup
                        );
                    }
                }
            }
        }
    }

    /// Every kind of hair, from cropped to loose and tied.
    fn hairstyles() -> Vec<CausalDeformParams> {
        use studio_anatomy::blender_asset::hair::{Back, Bangs, HairDesign, Sides};
        let looks = [
            (Bangs::Pointed, Sides::Locks, Back::Bob, 0.35, 0.10),
            (Bangs::Curtain, Sides::Locks, Back::Long, 0.60, 0.70),
            (Bangs::Airy, Sides::None, Back::Layers, 0.50, 0.0),
            (Bangs::Swept, Sides::Hime, Back::Ponytail, 0.55, 0.3),
            (Bangs::Blunt, Sides::Locks, Back::TwinTails, 0.8, 0.5),
            (Bangs::Open, Sides::None, Back::Braid, 0.7, 0.0),
        ];
        let design = |(bangs, sides, back, length, temples)| CausalDeformParams {
            hair_style: CausalDeformParams::DESIGNED_HAIR,
            hair: HairDesign {
                bangs,
                sides,
                back,
                length,
                temples,
                ..Default::default()
            },
            outfit_style: 1,
            ..Default::default()
        };
        let peony = studio_anatomy::blender_asset::couture::Scheme::Peony;
        let mut all: Vec<_> = looks.map(design).into();
        all.push(CausalDeformParams::illustrated(peony));
        all
    }

    #[test]
    fn hair_stays_outside_the_body_in_every_clip() {
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::MeshDetailLevel;
        let asset = character();
        let cfg = SoftTissuePhysicsConfig::default();
        std::thread::scope(|threads| {
            for (number, look) in hairstyles().into_iter().enumerate() {
                let (asset, cfg) = (&asset, &cfg);
                threads.spawn(move || {
                    for mode in PhysicsMotionMode::ALL {
                        let mut p = look.clone();
                        let mut live = LiveMotion::default();
                        live.select(mode);
                        for frame in 0..4 {
                            live.advance(0.23, asset, &mut p, cfg);
                            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
                            let (deep, at) = ch.hair_overlap();
                            let (deep, at) = (deep * 1000.0, at - Vec3::Y * ch.eye_world_y);
                            assert!(deep < 1.0, "{number} {mode:?} {frame}: {deep:.1} mm, {at}");
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn hair_swings_in_a_jump_and_stays_on_the_crown() {
        use studio_anatomy::deform_sculpted_character;
        use studio_schema::MeshDetailLevel;
        let asset = character();
        let cfg = SoftTissuePhysicsConfig::default();
        for look in &hairstyles()[..4] {
            let mut p = look.clone();
            let mut live = LiveMotion::default();
            live.select(PhysicsMotionMode::Bounce);
            // The painted locks in the frame of the head.
            let hair = |p: &CausalDeformParams| {
                let ch = deform_sculpted_character(&asset, p, MeshDetailLevel::Draft);
                let eyes = ch.eye_world_y;
                let mesh = ch.submeshes.into_iter().find(|s| s.material_id == 21);
                (mesh.unwrap().vertices, eyes)
            };
            let (base, eyes) = hair(&p);
            let top = (0..base.len())
                .max_by(|&a, &b| base[a].pos.y.total_cmp(&base[b].pos.y))
                .unwrap();
            let mut swing = 0.0_f32;
            for frame in 1..=90 {
                live.advance(1.0 / 60.0, &asset, &mut p, &cfg);
                if frame % 9 != 0 {
                    continue;
                }
                let (now, _) = hair(&p);
                for (a, b) in base.iter().zip(&now) {
                    let d = a.pos.distance(base[top].pos);
                    let change = (b.pos.distance(now[top].pos) - d).abs();
                    if d < 0.055 {
                        assert!(change < 0.004, "crown drift {change}");
                    }
                    if a.pos.y < eyes - 0.05 {
                        swing = swing.max(change);
                    }
                }
            }
            assert!((0.010..0.35).contains(&swing), "swing {swing}");
        }
    }

    #[test]
    fn landing_preserves_skin_triangle_orientation() {
        use studio_anatomy::{deform_sculpted_character, SubmeshLayer};
        use studio_schema::MeshDetailLevel;

        let asset = character();
        for (size, ptosis, gain) in [(0.0, 0.0, 1.0), (0.85, 0.15, 1.0), (1.5, 1.0, 2.0)] {
            let mut p = CausalDeformParams {
                bust_size: size,
                bust_ptosis: ptosis,
                bust_separation: -0.3,
                ..Default::default()
            };
            let cfg = SoftTissuePhysicsConfig {
                jiggle_scale: gain,
                ..Default::default()
            };
            let mut live = LiveMotion::default();
            live.select(PhysicsMotionMode::Bounce);
            let mut lowest = p.clone();
            for _ in 0..120 {
                live.advance(1.0 / 60.0, &asset, &mut p, &cfg);
                if p.soft_offsets.breast_l.disp_m.y < lowest.soft_offsets.breast_l.disp_m.y {
                    lowest = p.clone();
                }
            }
            assert!(lowest.soft_offsets.breast_l.disp_m.y < -0.01);
            let body = |params: &CausalDeformParams| {
                deform_sculpted_character(&asset, params, MeshDetailLevel::Standard)
                    .submeshes
                    .into_iter()
                    .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7)
                    .unwrap()
            };
            let landed = body(&lowest);
            lowest.soft_offsets = SoftTissueFrameOffsets::default();
            let base = body(&lowest);
            let mut tested = 0;
            for tri in base.indices.chunks_exact(3) {
                let [i, j, k] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                let a = base.vertices[i].pos;
                if (a.y - asset.landmarks.breast_l_anchor.y - lowest.motion_offset_y).abs() > 0.17
                    || a.z < 0.0
                    || a.x.abs() > 0.18
                {
                    continue;
                }
                let b = landed.vertices[i].pos;
                let n = (base.vertices[j].pos - a).cross(base.vertices[k].pos - a);
                let m = (landed.vertices[j].pos - b).cross(landed.vertices[k].pos - b);
                if n.length_squared() > 1e-16 {
                    assert!(n.dot(m) > 0.0, "inverted at {a:?} with size {size}");
                    tested += 1;
                }
            }
            assert!(tested > 100);
        }
    }

    #[test]
    fn impulse_recovers_and_switching_off_clears_the_offsets() {
        let asset = character();
        let mut live = LiveMotion::default();
        let mut p = CausalDeformParams::default();
        let mut cfg = SoftTissuePhysicsConfig::default();
        live.advance(0.02, &asset, &mut p, &cfg);
        let rest = p.soft_offsets.breast_l.disp_m;
        live.test_impulse();
        live.advance(0.05, &asset, &mut p, &cfg);
        assert!(p.soft_offsets.breast_l.disp_m.y < rest.y - 0.008);
        for _ in 0..120 {
            live.advance(1.0 / 60.0, &asset, &mut p, &cfg);
        }
        assert!(p.soft_offsets.breast_l.disp_m.distance(rest) < 0.0005);
        cfg.enabled = false;
        live.test_impulse();
        assert!(live.advance(0.02, &asset, &mut p, &cfg));
        assert_eq!(p.soft_offsets, SoftTissueFrameOffsets::default());
        cfg.enabled = true;
        live.advance(0.02, &asset, &mut p, &cfg);
        assert!(p.soft_offsets.breast_l.disp_m.distance(rest) < 0.0005);
    }

    #[test]
    fn youthful_looks_have_no_breast_motion_in_any_mode() {
        let asset = character();
        let cfg = SoftTissuePhysicsConfig::default();
        for mut p in [CausalDeformParams::astra(), CausalDeformParams::camellia()] {
            let mut live = LiveMotion::default();
            for mode in PhysicsMotionMode::ALL {
                live.select(mode);
                live.test_impulse();
                for _ in 0..60 {
                    live.advance(1.0 / 60.0, &asset, &mut p, &cfg);
                    assert_eq!(p.soft_offsets.breast_l, Default::default());
                    assert_eq!(p.soft_offsets.breast_r, Default::default());
                }
            }
        }
        // Taking the look off resumes from rest, without a stored impulse.
        let mut live = LiveMotion::default();
        let mut p = CausalDeformParams::astra();
        live.test_impulse();
        live.advance(0.1, &asset, &mut p, &cfg);
        p = CausalDeformParams::default();
        let mut calm = LiveMotion::default();
        let mut q = p.clone();
        live.advance(STEP, &asset, &mut p, &cfg);
        calm.advance(STEP, &asset, &mut q, &cfg);
        assert!(
            p.soft_offsets
                .breast_l
                .disp_m
                .distance(q.soft_offsets.breast_l.disp_m)
                < 0.0005
        );
    }
}
