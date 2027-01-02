use serde::{Deserialize, Serialize};
use studio_math::{Mat4, Quat, Vec3};
use studio_schema::LimbState;

use crate::joints::{HumanoidJoint, JointId};
use crate::param_graph::ParamGraph;

/// Kinematic pose controls applied on top of the parametric skeleton bind pose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseControls {
    pub name: String,
    /// Shoulder abduction/elevation (`0°` = relaxed A-pose, `90°` = T-pose, `170°` = overhead).
    pub left_shoulder_abduction_deg: f32,
    pub right_shoulder_abduction_deg: f32,
    /// Forward elbow flexion (`0°` = straight, `142°` = anatomical limit).
    pub left_elbow_flex_deg: f32,
    pub right_elbow_flex_deg: f32,
    /// Forearm pronation/supination twist (`-90°..+90°`).
    pub left_forearm_twist_deg: f32,
    pub right_forearm_twist_deg: f32,
    /// Knee flexion (`0°` = straight, `145°` = anatomical limit).
    pub left_knee_flex_deg: f32,
    pub right_knee_flex_deg: f32,
    /// Hip pitch flexion (`-30°..125°`).
    pub left_hip_flex_deg: f32,
    pub right_hip_flex_deg: f32,
    /// Spine forward pitch / yaw twist.
    pub spine_pitch_deg: f32,
    pub spine_yaw_deg: f32,
    /// Head yaw/pitch.
    pub head_yaw_deg: f32,
    pub head_pitch_deg: f32,
    /// When `true`, strictly clamp all angles inside joint ROM cones.
    pub rom_clamping: bool,
}

impl Default for PoseControls {
    fn default() -> Self {
        Self {
            name: "A-Pose".to_owned(),
            left_shoulder_abduction_deg: 16.0,
            right_shoulder_abduction_deg: 16.0,
            left_elbow_flex_deg: 12.0,
            right_elbow_flex_deg: 18.0,
            left_forearm_twist_deg: 0.0,
            right_forearm_twist_deg: 0.0,
            left_knee_flex_deg: 0.0,
            right_knee_flex_deg: 0.0,
            left_hip_flex_deg: 0.0,
            right_hip_flex_deg: 0.0,
            spine_pitch_deg: 0.0,
            spine_yaw_deg: 0.0,
            head_yaw_deg: 0.0,
            head_pitch_deg: 0.0,
            rom_clamping: true,
        }
    }
}

impl PoseControls {
    #[must_use]
    pub fn from_preset_name(name: &str) -> Self {
        let mut p = Self {
            name: name.to_owned(),
            ..Self::default()
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "t-pose" | "tpose" => {
                p.left_shoulder_abduction_deg = 90.0;
                p.right_shoulder_abduction_deg = 90.0;
                p.left_elbow_flex_deg = 0.0;
                p.right_elbow_flex_deg = 0.0;
            }
            "shoulder-abduction-120" => {
                p.left_shoulder_abduction_deg = 120.0;
                p.right_shoulder_abduction_deg = 120.0;
                p.left_elbow_flex_deg = 18.0;
                p.right_elbow_flex_deg = 18.0;
            }
            "elbow-flex-110" => {
                p.left_shoulder_abduction_deg = 18.0;
                p.right_shoulder_abduction_deg = 22.0;
                p.left_elbow_flex_deg = 24.0;
                p.right_elbow_flex_deg = 110.0;
                p.right_forearm_twist_deg = 38.0;
            }
            "action-test" => {
                p.left_shoulder_abduction_deg = 42.0;
                p.right_shoulder_abduction_deg = 115.0;
                p.left_elbow_flex_deg = 55.0;
                p.right_elbow_flex_deg = 95.0;
                p.right_forearm_twist_deg = 62.0;
                p.left_hip_flex_deg = 18.0;
                p.left_knee_flex_deg = 26.0;
                p.head_yaw_deg = 12.0;
            }
            _ => {
                p.name = "A-Pose".to_owned();
            }
        }
        p
    }
}

/// Records when a pose angle exceeded an anatomical ROM cone and was clamped.
#[derive(Clone, Debug, PartialEq)]
pub struct RomViolation {
    pub joint: HumanoidJoint,
    pub axis: &'static str,
    pub requested_deg: f32,
    pub clamped_deg: f32,
}

/// Complete evaluated skeleton state (bind + posed transforms, couplings, ROM diagnostics).
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluatedSkeleton {
    pub params: ParamGraph,
    pub local_bind_positions: [Vec3; HumanoidJoint::COUNT],
    pub bind_world: [Mat4; HumanoidJoint::COUNT],
    pub inverse_bind: [Mat4; HumanoidJoint::COUNT],
    pub posed_local_rotations: [Quat; HumanoidJoint::COUNT],
    pub posed_world: [Mat4; HumanoidJoint::COUNT],
    pub bind_positions: [Vec3; HumanoidJoint::COUNT],
    pub posed_positions: [Vec3; HumanoidJoint::COUNT],
    pub rom_violations: Vec<RomViolation>,
    /// Computed scapulohumeral coupling angles for diagnostics (`left`, `right`).
    pub clavicle_elevation_deg: [f32; 2],
    pub scapula_rotation_deg: [f32; 2],
    /// Smooth radial/ulnar forearm twist distribution (`[elbow_share, twist_share]`).
    pub left_forearm_twist_split_deg: [f32; 2],
    pub right_forearm_twist_split_deg: [f32; 2],
    /// L1 limb presence propagated to L2 muscles and L3 skin/outfit `[LeftArm, RightArm, LeftLeg, RightLeg]`.
    pub limb_presence: [LimbState; 4],
}

impl EvaluatedSkeleton {
    /// Returns `false` for bones omitted due to L1 limb amputation (`Absent` hides entire limb;
    /// `Stump` hides distal forearm/hand/fingers or lower leg/foot/toes).
    #[must_use]
    pub fn is_joint_present(&self, joint: HumanoidJoint) -> bool {
        use HumanoidJoint as J;
        let (slot, distal) = match joint {
            J::LeftUpperArm | J::LeftUpperArmTwist => (0, false),
            J::LeftLowerArm
            | J::LeftForearmTwist
            | J::LeftHand
            | J::LeftThumbProximal
            | J::LeftIndexProximal
            | J::LeftMiddleProximal
            | J::LeftIndexDistal
            | J::LeftMiddleDistal => (0, true),
            J::RightUpperArm | J::RightUpperArmTwist => (1, false),
            J::RightLowerArm
            | J::RightForearmTwist
            | J::RightHand
            | J::RightThumbProximal
            | J::RightIndexProximal
            | J::RightMiddleProximal
            | J::RightIndexDistal
            | J::RightMiddleDistal => (1, true),
            J::LeftUpperLeg => (2, false),
            J::LeftLowerLeg | J::LeftFoot | J::LeftToes => (2, true),
            J::RightUpperLeg => (3, false),
            J::RightLowerLeg | J::RightFoot | J::RightToes => (3, true),
            _ => return true,
        };
        match self.limb_presence[slot] {
            LimbState::Full => true,
            LimbState::Stump => !distal,
            LimbState::Absent => false,
        }
    }
    #[must_use]
    pub fn bind_pos(&self, joint: HumanoidJoint) -> Vec3 {
        self.bind_positions[joint.index()]
    }

    #[must_use]
    pub fn posed_pos(&self, joint: HumanoidJoint) -> Vec3 {
        self.posed_positions[joint.index()]
    }

    #[must_use]
    pub fn skin_matrix(&self, joint: HumanoidJoint) -> Mat4 {
        self.posed_world[joint.index()] * self.inverse_bind[joint.index()]
    }

    #[must_use]
    pub fn joint_id_by_name(name: &str) -> Option<JointId> {
        HumanoidJoint::ALL
            .iter()
            .find(|j| j.name() == name)
            .map(|j| j.id())
    }
}

fn clamp_angle(
    joint: HumanoidJoint,
    axis: &'static str,
    requested: f32,
    min_deg: f32,
    max_deg: f32,
    enabled: bool,
    violations: &mut Vec<RomViolation>,
) -> f32 {
    if !enabled {
        return requested;
    }
    let clamped = requested.clamp(min_deg, max_deg);
    if (clamped - requested).abs() > 0.01 {
        violations.push(RomViolation {
            joint,
            axis,
            requested_deg: requested,
            clamped_deg: clamped,
        });
    }
    clamped
}

/// Evaluates the full 41-joint parametric skeleton with scapulohumeral rhythm,
/// radial/ulnar forearm twist split, and ROM cone clamping.
#[must_use]
pub fn evaluate_skeleton(raw_params: &ParamGraph, pose: &PoseControls) -> EvaluatedSkeleton {
    let mut params = raw_params.clone();
    params.clamp_in_place();
    let curve = params.curve();

    let h = params.height_m;
    let hh = params.head_height_m();
    let leg_h = h * params.leg_length_ratio;
    let hip_half = (params.hip_width_m * 0.5).max(0.08);
    let sh_half = (params.shoulder_width_m * 0.5).max(0.12);
    let arm_scale = params.arm_length_ratio;
    let s_curve = params.spine_curve * 0.018;

    let foot_h = (h * 0.042).max(0.055);
    let knee_y = foot_h + (leg_h - foot_h) * (0.48 * curve.shin_length_bias).clamp(0.44, 0.56);
    let hips_y = leg_h;
    let upper_body_h = (h - hh - hips_y).max(0.32);

    let upper_arm_len = (h * 0.176) * arm_scale;
    let forearm_len = (h * 0.148) * arm_scale;
    let hand_len = (h * 0.068) * arm_scale;

    let mut local_bind = [Vec3::ZERO; HumanoidJoint::COUNT];
    local_bind[HumanoidJoint::Hips.index()] = Vec3::new(0.0, hips_y, -0.008 * params.spine_curve);
    local_bind[HumanoidJoint::Spine.index()] = Vec3::new(0.0, upper_body_h * 0.22, s_curve * 0.9);
    local_bind[HumanoidJoint::Chest.index()] = Vec3::new(0.0, upper_body_h * 0.28, -s_curve * 1.1);
    local_bind[HumanoidJoint::UpperChest.index()] =
        Vec3::new(0.0, upper_body_h * 0.28, -s_curve * 0.6);
    local_bind[HumanoidJoint::Neck.index()] = Vec3::new(0.0, upper_body_h * 0.22, s_curve * 0.7);
    local_bind[HumanoidJoint::Head.index()] = Vec3::new(0.0, hh * 0.30, 0.010);
    local_bind[HumanoidJoint::Jaw.index()] = Vec3::new(0.0, hh * 0.05, hh * 0.16);
    local_bind[HumanoidJoint::LeftEye.index()] = Vec3::new(hh * 0.15, hh * 0.24, hh * 0.34);
    local_bind[HumanoidJoint::RightEye.index()] = Vec3::new(-hh * 0.15, hh * 0.24, hh * 0.34);

    // Bilateral shoulder girdle & arms (rest = arms hanging slightly abducted in T-pose friendly bind axes: +X / -X!)
    // Rest bind pose is clean T-pose (arms horizontal along ±X) for rock-solid VRM/Blender compatibility.
    let clav_y = upper_body_h * 0.16;
    for (side, clav, scap, ua, uat, la, ft, hand, th, ix, md, ixd, mdd) in [
        (
            1.0_f32,
            HumanoidJoint::LeftClavicle,
            HumanoidJoint::LeftScapula,
            HumanoidJoint::LeftUpperArm,
            HumanoidJoint::LeftUpperArmTwist,
            HumanoidJoint::LeftLowerArm,
            HumanoidJoint::LeftForearmTwist,
            HumanoidJoint::LeftHand,
            HumanoidJoint::LeftThumbProximal,
            HumanoidJoint::LeftIndexProximal,
            HumanoidJoint::LeftMiddleProximal,
            HumanoidJoint::LeftIndexDistal,
            HumanoidJoint::LeftMiddleDistal,
        ),
        (
            -1.0_f32,
            HumanoidJoint::RightClavicle,
            HumanoidJoint::RightScapula,
            HumanoidJoint::RightUpperArm,
            HumanoidJoint::RightUpperArmTwist,
            HumanoidJoint::RightLowerArm,
            HumanoidJoint::RightForearmTwist,
            HumanoidJoint::RightHand,
            HumanoidJoint::RightThumbProximal,
            HumanoidJoint::RightIndexProximal,
            HumanoidJoint::RightMiddleProximal,
            HumanoidJoint::RightIndexDistal,
            HumanoidJoint::RightMiddleDistal,
        ),
    ] {
        local_bind[clav.index()] = Vec3::new(side * 0.032, clav_y, -0.012);
        local_bind[scap.index()] = Vec3::new(side * (sh_half * 0.44), 0.0, -0.018);
        local_bind[ua.index()] = Vec3::new(side * (sh_half * 0.56 - 0.032), -0.012, 0.016);
        local_bind[uat.index()] = Vec3::new(side * (upper_arm_len * 0.48), 0.0, 0.0);
        local_bind[la.index()] = Vec3::new(side * (upper_arm_len * 0.52), 0.0, 0.0);
        local_bind[ft.index()] = Vec3::new(side * (forearm_len * 0.52), 0.0, 0.0);
        local_bind[hand.index()] = Vec3::new(side * (forearm_len * 0.48), 0.0, 0.0);
        local_bind[th.index()] = Vec3::new(side * (hand_len * 0.25), -0.012, 0.025);
        local_bind[ix.index()] = Vec3::new(side * (hand_len * 0.58), -0.002, 0.016);
        local_bind[md.index()] = Vec3::new(side * (hand_len * 0.62), 0.0, 0.0);
        local_bind[ixd.index()] = Vec3::new(side * (hand_len * 0.36), 0.0, 0.0);
        local_bind[mdd.index()] = Vec3::new(side * (hand_len * 0.40), 0.0, 0.0);
    }

    // Bilateral legs (straight down along -Y, feet forward along +Z)
    for (side, ul, ll, ft, toe) in [
        (
            1.0_f32,
            HumanoidJoint::LeftUpperLeg,
            HumanoidJoint::LeftLowerLeg,
            HumanoidJoint::LeftFoot,
            HumanoidJoint::LeftToes,
        ),
        (
            -1.0_f32,
            HumanoidJoint::RightUpperLeg,
            HumanoidJoint::RightLowerLeg,
            HumanoidJoint::RightFoot,
            HumanoidJoint::RightToes,
        ),
    ] {
        local_bind[ul.index()] = Vec3::new(side * hip_half * 0.56, -0.032, 0.008);
        local_bind[ll.index()] = Vec3::new(0.0, -(hips_y - 0.032 - knee_y), 0.014);
        local_bind[ft.index()] = Vec3::new(0.0, -(knee_y - foot_h), -0.020);
        local_bind[toe.index()] =
            Vec3::new(0.0, -(foot_h - 0.016), h * 0.088 * params.foot_size_scale);
    }

    // Compute world bind matrices (topological order guaranteed because parent index < child index).
    let mut bind_world = [Mat4::IDENTITY; HumanoidJoint::COUNT];
    let mut inverse_bind = [Mat4::IDENTITY; HumanoidJoint::COUNT];
    let mut bind_positions = [Vec3::ZERO; HumanoidJoint::COUNT];
    for joint in HumanoidJoint::ALL {
        let idx = joint.index();
        let local_m = Mat4::from_translation(local_bind[idx]);
        bind_world[idx] = match joint.parent() {
            Some(p) => bind_world[p.index()] * local_m,
            None => local_m,
        };
        inverse_bind[idx] = bind_world[idx].inverse();
        bind_positions[idx] = bind_world[idx].w_axis.truncate();
    }

    // Apply pose with scapulohumeral coupling, radial/ulnar forearm twist, and ROM clamping.
    let mut violations = Vec::new();
    let mut local_rot = [Quat::IDENTITY; HumanoidJoint::COUNT];

    let spine_rom = HumanoidJoint::Spine.rom_limit();
    let sp_pitch = clamp_angle(
        HumanoidJoint::Spine,
        "swing_x",
        pose.spine_pitch_deg,
        spine_rom.swing_x_min_deg,
        spine_rom.swing_x_max_deg,
        pose.rom_clamping,
        &mut violations,
    );
    let sp_yaw = clamp_angle(
        HumanoidJoint::Spine,
        "twist",
        pose.spine_yaw_deg,
        spine_rom.twist_min_deg,
        spine_rom.twist_max_deg,
        pose.rom_clamping,
        &mut violations,
    );
    local_rot[HumanoidJoint::Spine.index()] = Quat::from_rotation_y((sp_yaw * 0.4).to_radians())
        * Quat::from_rotation_x((sp_pitch * 0.4).to_radians());
    local_rot[HumanoidJoint::Chest.index()] = Quat::from_rotation_y((sp_yaw * 0.35).to_radians())
        * Quat::from_rotation_x((sp_pitch * 0.35).to_radians());
    local_rot[HumanoidJoint::UpperChest.index()] =
        Quat::from_rotation_y((sp_yaw * 0.25).to_radians())
            * Quat::from_rotation_x((sp_pitch * 0.25).to_radians());

    let head_rom = HumanoidJoint::Head.rom_limit();
    let hy = clamp_angle(
        HumanoidJoint::Head,
        "twist",
        pose.head_yaw_deg,
        head_rom.twist_min_deg,
        head_rom.twist_max_deg,
        pose.rom_clamping,
        &mut violations,
    );
    let hp = clamp_angle(
        HumanoidJoint::Head,
        "swing_x",
        pose.head_pitch_deg,
        head_rom.swing_x_min_deg,
        head_rom.swing_x_max_deg,
        pose.rom_clamping,
        &mut violations,
    );
    local_rot[HumanoidJoint::Neck.index()] = Quat::from_rotation_y((hy * 0.35).to_radians())
        * Quat::from_rotation_x((hp * 0.35).to_radians());
    local_rot[HumanoidJoint::Head.index()] = Quat::from_rotation_y((hy * 0.65).to_radians())
        * Quat::from_rotation_x((hp * 0.65).to_radians());

    // Bilateral arms: bind pose = T-pose (90° abduction). Relative rotation from horizontal T-pose:
    // abduction_deg = 0° (relaxed down) => -90° around Z on Left (+X -> -Y)
    // abduction_deg = 90° (T-pose) => 0°
    // abduction_deg = 170° (raised high) => +80°
    let mut clav_elev = [0.0_f32; 2];
    let mut scap_rot = [0.0_f32; 2];
    let mut twist_splits = [[0.0_f32; 2]; 2];

    for (i, side, abd_req, elb_req, tw_req, clav, scap, ua, uat, la, ft) in [
        (
            0usize,
            1.0_f32,
            pose.left_shoulder_abduction_deg,
            pose.left_elbow_flex_deg,
            pose.left_forearm_twist_deg,
            HumanoidJoint::LeftClavicle,
            HumanoidJoint::LeftScapula,
            HumanoidJoint::LeftUpperArm,
            HumanoidJoint::LeftUpperArmTwist,
            HumanoidJoint::LeftLowerArm,
            HumanoidJoint::LeftForearmTwist,
        ),
        (
            1usize,
            -1.0_f32,
            pose.right_shoulder_abduction_deg,
            pose.right_elbow_flex_deg,
            pose.right_forearm_twist_deg,
            HumanoidJoint::RightClavicle,
            HumanoidJoint::RightScapula,
            HumanoidJoint::RightUpperArm,
            HumanoidJoint::RightUpperArmTwist,
            HumanoidJoint::RightLowerArm,
            HumanoidJoint::RightForearmTwist,
        ),
    ] {
        let ua_rom = ua.rom_limit();
        let abd = clamp_angle(
            ua,
            "swing_z",
            abd_req,
            0.0,
            ua_rom.swing_z_max_deg,
            pose.rom_clamping,
            &mut violations,
        );
        let la_rom = la.rom_limit();
        let elb = clamp_angle(
            la,
            "swing_x",
            elb_req,
            la_rom.swing_x_min_deg,
            la_rom.swing_x_max_deg,
            pose.rom_clamping,
            &mut violations,
        );
        let tw = clamp_angle(
            ft,
            "twist",
            tw_req,
            la_rom.twist_min_deg,
            la_rom.twist_max_deg,
            pose.rom_clamping,
            &mut violations,
        );

        // Scapulohumeral rhythm (~2:1 humerus : shoulder girdle above 30° abduction).
        let active_elev = (abd - 20.0).max(0.0);
        let clav_deg = (active_elev * 0.16).min(24.0);
        let scap_deg = (active_elev * 0.18).min(28.0);
        clav_elev[i] = clav_deg;
        scap_rot[i] = scap_deg;

        // Relative shoulder rotation so total arm elevation equals `abd - 90°` relative to horizontal.
        let total_rel = abd - 90.0;
        let glenohumeral_deg = total_rel - clav_deg - scap_deg;

        // Rotation around Z moves +X up when angle > 0, and -X up when angle < 0.
        local_rot[clav.index()] = Quat::from_rotation_z((side * clav_deg).to_radians());
        local_rot[scap.index()] = Quat::from_rotation_z((side * scap_deg).to_radians());
        local_rot[ua.index()] = Quat::from_rotation_z((side * glenohumeral_deg).to_radians());
        local_rot[uat.index()] = Quat::from_rotation_x((tw * 0.10).to_radians());

        // Elbow bends forearm forward (+Z): for +X axis, rotation around -Y brings +X toward +Z!
        let elbow_yaw = -side * elb.to_radians();
        let twist_elbow_share = tw * 0.45;
        let twist_distal_share = tw * 0.55;
        twist_splits[i] = [twist_elbow_share, tw];
        local_rot[la.index()] = Quat::from_rotation_y(elbow_yaw)
            * Quat::from_rotation_x((side * twist_elbow_share).to_radians());
        local_rot[ft.index()] = Quat::from_rotation_x((side * twist_distal_share).to_radians());
    }

    // Bilateral legs
    for (hf_req, kf_req, ul, ll) in [
        (
            pose.left_hip_flex_deg,
            pose.left_knee_flex_deg,
            HumanoidJoint::LeftUpperLeg,
            HumanoidJoint::LeftLowerLeg,
        ),
        (
            pose.right_hip_flex_deg,
            pose.right_knee_flex_deg,
            HumanoidJoint::RightUpperLeg,
            HumanoidJoint::RightLowerLeg,
        ),
    ] {
        let ul_rom = ul.rom_limit();
        let hf = clamp_angle(
            ul,
            "swing_x",
            hf_req,
            ul_rom.swing_x_min_deg,
            ul_rom.swing_x_max_deg,
            pose.rom_clamping,
            &mut violations,
        );
        let ll_rom = ll.rom_limit();
        let kf = clamp_angle(
            ll,
            "swing_x",
            kf_req,
            ll_rom.swing_x_min_deg,
            ll_rom.swing_x_max_deg,
            pose.rom_clamping,
            &mut violations,
        );
        // Negative X rotation raises -Y leg forward (+Z); positive X rotation bends lower leg backward (-Z).
        local_rot[ul.index()] = Quat::from_rotation_x(-hf.to_radians());
        local_rot[ll.index()] = Quat::from_rotation_x(kf.to_radians());
    }

    let mut posed_world = [Mat4::IDENTITY; HumanoidJoint::COUNT];
    let mut posed_positions = [Vec3::ZERO; HumanoidJoint::COUNT];
    for joint in HumanoidJoint::ALL {
        let idx = joint.index();
        let local_m = Mat4::from_rotation_translation(local_rot[idx], local_bind[idx]);
        posed_world[idx] = match joint.parent() {
            Some(p) => posed_world[p.index()] * local_m,
            None => local_m,
        };
        posed_positions[idx] = posed_world[idx].w_axis.truncate();
    }

    let limb_presence = params.limb_presence;
    EvaluatedSkeleton {
        params,
        local_bind_positions: local_bind,
        bind_world,
        inverse_bind,
        posed_local_rotations: local_rot,
        posed_world,
        bind_positions,
        posed_positions,
        rom_violations: violations,
        clavicle_elevation_deg: clav_elev,
        scapula_rotation_deg: scap_rot,
        left_forearm_twist_split_deg: twist_splits[0],
        right_forearm_twist_split_deg: twist_splits[1],
        limb_presence,
    }
}
