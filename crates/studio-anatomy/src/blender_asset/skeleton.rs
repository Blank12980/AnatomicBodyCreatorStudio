//! Joints of one pose. Proportions and posture come from the sliders, the
//! live part from motion and gestures, and at the end the arms make way for
//! the body.
use super::{
    eye_shift, guard, hair, hand, reach::ArmBones, stance, ActionPose, BoneRole,
    CausalDeformParams, ExpressionBlendParams, Mat4, Quat, SculptedBone, SculptedCharacterAsset,
    TorsoRotations, Vec3,
};

/// Lengths and widths chosen by the sliders, as factors of the canon.
#[derive(Clone, Copy)]
pub(super) struct Proportions {
    pub h_scale: f32,
    pub sh_scale: f32,
    pub rib_scale: f32,
    pub waist_scale: f32,
    pub torso_scale: f32,
    pub neck_scale: f32,
    pub upper_arm_s: f32,
    pub forearm_s: f32,
    pub hand_s: f32,
    pub head_u: f32,
    pub head_wx: f32,
    pub head_hy: f32,
    pub jaw_wx: f32,
    pub chin_s: f32,
    pub taper: f32,
}

impl Proportions {
    pub fn new(params: &CausalDeformParams) -> Self {
        let h_scale = (1.0 + params.height_delta).clamp(0.75, 1.35);
        let sh_scale = (1.0 + params.shoulder_width * 0.36).clamp(0.65, 1.45);
        let rib_scale = (1.0 + params.ribcage_width * 0.34).clamp(0.70, 1.40);
        let waist_scale = (1.0 + params.waist_width * 0.38).clamp(0.62, 1.45);
        let torso_scale = (1.0 + params.torso_length * 0.28).clamp(0.78, 1.28);
        // The file has the neck of a fashion drawing, a natural one is shorter.
        let neck_scale = (0.87 + params.neck_length * 0.38).clamp(0.64, 1.30);
        let arm_base = (1.0 + params.arm_length * 0.30).clamp(0.72, 1.35);
        let upper_arm_s = (arm_base * (1.0 - params.forearm_ratio * 0.20)).clamp(0.68, 1.42);
        let forearm_s = (arm_base * (1.0 + params.forearm_ratio * 0.22)).clamp(0.68, 1.42);
        let hand_s = (1.0 + params.hand_size * 0.36).clamp(0.72, 1.40);
        let taper = params.limb_taper.clamp(0., 1.);
        let head_u = (1.0 + params.head_size * 0.28).clamp(0.72, 1.38);
        let head_wx = (head_u * (1.0 + params.head_width * 0.24)).clamp(0.68, 1.45);
        let head_hy = (head_u * (1.0 + params.head_elongation * 0.22)).clamp(0.68, 1.45);
        let jaw_wx = (1.0 + params.jaw_width * 0.28).clamp(0.70, 1.40);
        let chin_s = (1.0 + params.chin_length * 0.28).clamp(0.72, 1.38);
        Self {
            h_scale,
            sh_scale,
            rib_scale,
            waist_scale,
            torso_scale,
            neck_scale,
            upper_arm_s,
            forearm_s,
            hand_s,
            head_u,
            head_wx,
            head_hy,
            jaw_wx,
            chin_s,
            taper,
        }
    }
}

/// Fingers with their bones in the palm, which grow with the hand.
pub(super) fn is_finger(name: &str) -> bool {
    ["Thumb", "Index", "Middle", "Ring", "Little"]
        .iter()
        .any(|finger| name.contains(finger))
}

/// Every joint of one pose, in the order of the asset's bones.
pub(super) struct Skeleton {
    /// Joints without the live motion: the first layer alone.
    pub still: Vec<Vec3>,
    pub joints: Vec<Vec3>,
    /// Rotations from the bind pose.
    pub turns: Vec<Quat>,
    /// Volume of each bone, which its children do not inherit.
    volumes: Vec<Mat4>,
    scale: f32,
}

impl SculptedCharacterAsset {
    /// Legs that follow their feet. `rest` and `root` are the joint of the
    /// pelvis before and after the live motion.
    fn lead_legs(
        &self,
        params: &CausalDeformParams,
        rest: Vec3,
        root: Vec3,
        pelvis: Quat,
    ) -> [stance::LegTurns; 2] {
        let legs = self.standing_legs(params);
        let pose = &params.action;
        let feet = [0, 1].map(|i| legs[i].step(pose, i));
        let hips = legs.map(|leg| root + pelvis * (leg.hip - rest));
        // A pelvis that is held too high comes down until both feet arrive.
        let sink = |i: usize| legs[i].shortage(&feet[i], hips[i] + Vec3::Y * pose.root_y);
        let sunk = sink(0).max(sink(1)) - pose.root_y;
        [0, 1].map(|i| legs[i].solve(&feet[i], hips[i], pelvis, sunk))
    }
}

impl Skeleton {
    /// `room` keeps the arms out of a body that has been measured already.
    pub fn solve(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        expr: &ExpressionBlendParams,
        room: Option<&guard::Room>,
    ) -> Self {
        let nb = asset.bones.len();
        let Proportions {
            h_scale,
            sh_scale,
            rib_scale,
            waist_scale,
            torso_scale,
            neck_scale,
            upper_arm_s,
            forearm_s,
            hand_s,
            head_u,
            head_wx,
            head_hy,
            jaw_wx,
            chin_s,
            taper,
        } = Proportions::new(params);
        let head_uz = head_u;
        let stance::LegShape {
            pelv_scale,
            thigh_s,
            shin_s,
            foot_s,
            stance,
            ..
        } = asset.leg_shape(params);
        let neck_r = 1. - 0.12 * taper;
        let arm_r = 1. - 0.20 * taper;
        let thigh_r = 1. - 0.075 * taper;
        let shin_r = 1. - 0.125 * taper;

        // Posture rotations in character axes (+X right/pitch, +Y up/yaw, +Z forward/roll)
        let elbow_rad = params.elbow_flex_deg.clamp(0.0, 145.0).to_radians();
        let raised = params.shoulder_abduction_deg.clamp(-20.0, 110.0);
        // The collar bone and the shoulder blade go up with a raised arm, or
        // its shoulder would sink in beside the neck.
        let shrug = shrug_deg(raised).to_radians();
        // They lie on the ribs and go in and out with them.
        let girdle_depth = 1.0 + params.ribcage_width * 0.18;
        let sh_abd_rad = raised.to_radians() - shrug;
        let torso = TorsoRotations::new(params);
        let jaw_rad = (expr.jaw_open * 16.0).to_radians();
        let eye_yaw_rad = expr.eye_yaw_deg.to_radians();
        let eye_pitch_rad = expr.eye_pitch_deg.to_radians();

        let pose = params.action;
        // Adduct the A-pose before the sagittal swing. Transport the elbow hinge.
        let arm_swing = |i: usize, side: f32| {
            Quat::from_rotation_x(-pose.shoulder[i].to_radians())
                * Quat::from_rotation_z(-side * pose.arm_in.to_radians())
        };
        let elbow = |i: usize, side: f32| {
            let align = Quat::from_rotation_z(side * pose.arm_in.to_radians());
            align * Quat::from_rotation_x(-pose.elbow[i].to_radians()) * align.inverse()
        };
        // 1. Strict non-inheriting L1 bone hierarchy (character-axis rotations + isolated local scales)
        let mut joint_pos_l1 = vec![Vec3::ZERO; nb];
        let mut delta_rot_l1 = vec![Quat::IDENTITY; nb];
        let mut joint_pos = vec![Vec3::ZERO; nb];
        let mut delta_rot = vec![Quat::IDENTITY; nb];
        let mut volumes = vec![Mat4::IDENTITY; nb];
        let arm_bones = [
            [BoneRole::UpperArmL, BoneRole::LowerArmL, BoneRole::HandL],
            [BoneRole::UpperArmR, BoneRole::LowerArmR, BoneRole::HandR],
        ]
        .map(|roles| {
            let head = |r| {
                asset
                    .bones
                    .iter()
                    .find(|b| b.role == r)
                    .map(|b| b.head_rest)
            };
            let [shoulder, elbow, wrist] = roles.map(head);
            Some(ArmBones {
                upper: (elbow? - shoulder?) * upper_arm_s * h_scale,
                lower: (wrist? - elbow?) * forearm_s * h_scale,
            })
        });
        // The hands close as far as the motion or the sliders ask for.
        let grip = params.finger_curl.map(|manual| pose.grip.max(manual));
        let fingers = hand::curl(&asset.bones, grip);
        let mut arm_turns = [None; 2];
        let mut leg_turns = [stance::LegTurns::default(); 2];

        for (bi, b) in asset.bones.iter().enumerate() {
            let p_idx = b.parent;
            let p_role = if p_idx >= 0 {
                asset.bones[p_idx as usize].role
            } else {
                BoneRole::Other
            };
            let mut extra_rot_l1 = Quat::IDENTITY;
            let mut extra_rot_live = Quat::IDENTITY;
            let mut extra_pos_live = Vec3::ZERO;
            let mut scale_mat = Mat4::IDENTITY; // applied ONLY to bone bi vertices (never inherited!)

            let char_scale_around_head =
                |sx: f32, sy: f32, sz: f32| -> Mat4 { Mat4::from_scale(Vec3::new(sx, sy, sz)) };
            let bone_axis_scale = |sx: f32, sy: f32, sz: f32| -> Mat4 {
                let r = Mat4::from_quat(b.rest_world_rot);
                r * Mat4::from_scale(Vec3::new(sx, sy, sz)) * r.inverse()
            };

            match b.role {
                BoneRole::Hips => {
                    extra_rot_l1 = torso.hips;
                    extra_rot_live = torso.hips_live;
                    extra_pos_live = Vec3::new(params.motion_sway_x, 0.0, pose.root_z);
                    scale_mat =
                        char_scale_around_head(pelv_scale, 1.0, 1.0 + params.pelvis_width * 0.22);
                }
                BoneRole::Spine => {
                    extra_rot_l1 = torso.spine;
                    extra_rot_live = torso.spine_live;
                    scale_mat = char_scale_around_head(
                        waist_scale,
                        torso_scale,
                        1.0 + params.waist_width * 0.20,
                    );
                }
                BoneRole::UpperSpine => {
                    extra_rot_l1 = torso.upper_spine;
                    let wx = waist_scale * 0.55 + rib_scale * 0.45;
                    scale_mat =
                        char_scale_around_head(wx, torso_scale, 1.0 + params.waist_width * 0.14);
                }
                BoneRole::Chest => {
                    extra_rot_l1 = torso.chest;
                    extra_rot_live = torso.chest_live;
                    scale_mat = char_scale_around_head(
                        rib_scale,
                        torso_scale,
                        1.0 + params.ribcage_width * 0.22,
                    );
                }
                BoneRole::UpperChest => {
                    extra_rot_l1 = torso.upper_chest;
                    extra_rot_live = torso.upper_chest_live;
                    let ux = rib_scale * 0.50 + sh_scale * 0.50;
                    scale_mat =
                        char_scale_around_head(ux, torso_scale, 1.0 + params.ribcage_width * 0.16);
                }
                BoneRole::Neck => {
                    extra_rot_live = torso.neck_live;
                    scale_mat = char_scale_around_head(
                        (1.0 + params.ribcage_width * 0.12) * neck_r,
                        neck_scale,
                        (1.0 + params.ribcage_width * 0.10) * neck_r,
                    );
                }
                BoneRole::Head => {
                    (extra_rot_l1, extra_rot_live) = hair::head_rotation(
                        params,
                        expr.head_tilt_pitch_deg,
                        expr.head_tilt_roll_deg,
                    );
                    scale_mat = char_scale_around_head(head_wx, head_hy, head_uz);
                }
                BoneRole::Jaw => {
                    // Live jaw rotation excluded from L1 hash!
                    extra_rot_live = Quat::from_rotation_x(jaw_rad);
                    // Both lip rims share the same depth scale. Scaling the lower
                    // rim independently separates the lips on larger heads.
                    scale_mat = char_scale_around_head(head_wx * jaw_wx, head_hy * chin_s, head_uz);
                }
                BoneRole::EyeL | BoneRole::EyeR => {
                    let side = if b.role == BoneRole::EyeL {
                        1.0_f32
                    } else {
                        -1.0_f32
                    };
                    let socket = eye_shift(side, &params.face);
                    if p_idx >= 0 {
                        extra_pos_live = delta_rot[p_idx as usize]
                            * (socket * Vec3::new(head_wx, head_hy, head_uz) * h_scale);
                    }
                    extra_rot_live =
                        Quat::from_rotation_y(eye_yaw_rad) * Quat::from_rotation_x(-eye_pitch_rad);
                    scale_mat = char_scale_around_head(head_u, head_u, head_u);
                }
                BoneRole::ClavicleL
                | BoneRole::ClavicleR
                | BoneRole::ScapulaL
                | BoneRole::ScapulaR => {
                    let is_left = matches!(b.role, BoneRole::ClavicleL | BoneRole::ScapulaL);
                    extra_rot_l1 = Quat::from_rotation_z(if is_left { shrug } else { -shrug });
                    let deep = Mat4::from_scale(Vec3::new(1.0, 1.0, girdle_depth));
                    scale_mat = deep * bone_axis_scale(1.0, 1.0, sh_scale);
                }
                BoneRole::UpperArmL => {
                    extra_rot_l1 = Quat::from_rotation_z(sh_abd_rad);
                    extra_rot_live = arm_swing(0, 1.0);
                    scale_mat = bone_axis_scale(arm_r, arm_r, upper_arm_s);
                }
                BoneRole::UpperArmR => {
                    extra_rot_l1 = Quat::from_rotation_z(-sh_abd_rad);
                    extra_rot_live = arm_swing(1, -1.0);
                    scale_mat = bone_axis_scale(arm_r, arm_r, upper_arm_s);
                }
                BoneRole::UpperArmTwistL | BoneRole::UpperArmTwistR => {
                    scale_mat = bone_axis_scale(arm_r, arm_r, upper_arm_s);
                }
                BoneRole::LowerArmL => {
                    // Bend left elbow cleanly forward & up (around -X in Y-up +Z-forward rig)
                    extra_rot_l1 = Quat::from_rotation_x(-elbow_rad);
                    extra_rot_live = elbow(0, 1.0);
                    scale_mat = bone_axis_scale(arm_r, arm_r, forearm_s);
                }
                BoneRole::LowerArmR => {
                    extra_rot_l1 = Quat::from_rotation_x(-elbow_rad * 0.15);
                    extra_rot_live = elbow(1, -1.0);
                    scale_mat = bone_axis_scale(arm_r, arm_r, forearm_s);
                }
                BoneRole::ForearmTwistL | BoneRole::ForearmTwistR => {
                    scale_mat = bone_axis_scale(arm_r, arm_r, forearm_s);
                }
                BoneRole::HandL | BoneRole::HandR => {
                    scale_mat = char_scale_around_head(hand_s, hand_s, hand_s);
                }
                BoneRole::UpperLegL
                | BoneRole::UpperLegR
                | BoneRole::UpperLegTwistL
                | BoneRole::UpperLegTwistR => {
                    if matches!(b.role, BoneRole::UpperLegL | BoneRole::UpperLegR) {
                        let i = usize::from(b.role == BoneRole::UpperLegR);
                        extra_rot_l1 = stance[i].thigh;
                    }
                    scale_mat = bone_axis_scale(thigh_r, thigh_r, thigh_s);
                }
                BoneRole::LowerLegL | BoneRole::LowerLegR => {
                    let i = usize::from(b.role == BoneRole::LowerLegR);
                    extra_rot_l1 = stance[i].thigh.inverse() * stance[i].shin;
                    scale_mat = bone_axis_scale(shin_r, shin_r, shin_s);
                }
                BoneRole::FootL | BoneRole::FootR | BoneRole::ToesL | BoneRole::ToesR => {
                    if matches!(b.role, BoneRole::FootL | BoneRole::FootR) {
                        let i = usize::from(b.role == BoneRole::FootR);
                        extra_rot_l1 = stance[i].shin.inverse();
                    } else {
                        let foot = &pose.feet[usize::from(b.role == BoneRole::ToesR)];
                        let bend = foot.toes_deg * foot.weight.min(1.0);
                        extra_rot_live = Quat::from_rotation_x(-bend.to_radians());
                    }
                    scale_mat = char_scale_around_head(foot_s, foot_s, foot_s);
                }
                // ABCS skin, clothing and fat already receive the weighted field below.
                // These bones only inherit the torso pose, otherwise skinning adds it twice.
                BoneRole::BreastL | BoneRole::BreastR | BoneRole::GluteL | BoneRole::GluteR => {}
                _ => {
                    if let Some(&(_, turn)) = fingers.iter().find(|(i, _)| *i == bi) {
                        extra_rot_live = turn;
                    }
                    // Fingers follow hand_s, heels follow foot_s
                    if matches!(p_role, BoneRole::HandL | BoneRole::HandR) || is_finger(&b.name) {
                        scale_mat = char_scale_around_head(hand_s, hand_s, hand_s);
                    } else if b.name.starts_with("Heel") {
                        scale_mat = char_scale_around_head(foot_s, foot_s, foot_s);
                    }
                }
            }

            if p_idx < 0 {
                let p_l1 = Vec3::new(
                    b.head_rest.x,
                    b.head_rest.y * (thigh_s * 0.52 + shin_s * 0.48),
                    b.head_rest.z,
                ) * h_scale;
                joint_pos_l1[bi] = p_l1;
                delta_rot_l1[bi] = extra_rot_l1;
                joint_pos[bi] = p_l1 + extra_pos_live;
                delta_rot[bi] = extra_rot_l1 * extra_rot_live;
                leg_turns = asset.lead_legs(params, p_l1, joint_pos[bi], delta_rot[bi]);
            } else {
                let pi = p_idx as usize;
                let rest_delta = b.head_rest - asset.bones[pi].head_rest;
                let mut desired = rest_delta;

                match b.role {
                    BoneRole::Spine
                    | BoneRole::UpperSpine
                    | BoneRole::Chest
                    | BoneRole::UpperChest
                    | BoneRole::Neck => {
                        desired.y *= torso_scale;
                    }
                    BoneRole::Head => {
                        desired.y *= neck_scale;
                    }
                    BoneRole::Jaw | BoneRole::EyeL | BoneRole::EyeR => {
                        desired.x *= head_wx;
                        desired.y *= head_hy;
                        desired.z *= head_uz;
                    }
                    BoneRole::ClavicleL
                    | BoneRole::ClavicleR
                    | BoneRole::ScapulaL
                    | BoneRole::ScapulaR => {
                        desired.x *= rib_scale;
                        desired.y *= torso_scale;
                        desired.z *= girdle_depth;
                    }
                    BoneRole::BreastL | BoneRole::BreastR => {
                        desired.x *= rib_scale;
                        desired.y *= torso_scale;
                        desired.z *= 1.0 + params.ribcage_width * 0.14;
                    }
                    BoneRole::UpperArmL | BoneRole::UpperArmR => {
                        desired *= sh_scale;
                        desired.z *= girdle_depth;
                    }
                    BoneRole::LowerArmL
                    | BoneRole::LowerArmR
                    | BoneRole::UpperArmTwistL
                    | BoneRole::UpperArmTwistR => {
                        desired *= upper_arm_s;
                    }
                    BoneRole::HandL
                    | BoneRole::HandR
                    | BoneRole::ForearmTwistL
                    | BoneRole::ForearmTwistR => {
                        desired *= forearm_s;
                    }
                    BoneRole::UpperLegL | BoneRole::UpperLegR => {
                        desired.x *= pelv_scale;
                    }
                    BoneRole::GluteL | BoneRole::GluteR => {
                        desired.x *= pelv_scale;
                    }
                    BoneRole::LowerLegL
                    | BoneRole::LowerLegR
                    | BoneRole::UpperLegTwistL
                    | BoneRole::UpperLegTwistR => {
                        desired *= thigh_s;
                    }
                    BoneRole::FootL | BoneRole::FootR => {
                        desired *= shin_s;
                    }
                    BoneRole::ToesL | BoneRole::ToesR => {
                        desired *= foot_s;
                    }
                    _ => {
                        if is_finger(&b.name) {
                            desired *= hand_s;
                        } else if b.name.starts_with("Heel") {
                            desired *= foot_s;
                        }
                    }
                }
                desired *= h_scale;

                let p_l1 = joint_pos_l1[pi] + delta_rot_l1[pi] * desired;
                let r_l1 = (delta_rot_l1[pi] * extra_rot_l1).normalize();
                joint_pos_l1[bi] = p_l1;
                delta_rot_l1[bi] = r_l1;

                let p_live = joint_pos[pi] + delta_rot[pi] * desired + extra_pos_live;
                let mut r_live = (delta_rot[pi] * extra_rot_l1 * extra_rot_live).normalize();
                let arm = |i: usize| arm_turns[i].map(|t| (params.reach[i].weight, t));
                let led = match b.role {
                    BoneRole::UpperArmL | BoneRole::UpperArmR => {
                        let i = usize::from(b.role == BoneRole::UpperArmR);
                        arm_turns[i] = arm_bones[i]
                            .filter(|_| params.reach[i].weight > 0.0)
                            .map(|bones| params.reach[i].solve(bones, delta_rot[pi]));
                        arm_turns[i].map(|t| (params.reach[i].weight, t.upper))
                    }
                    BoneRole::LowerArmL => arm(0).map(|(w, t)| (w, t.lower)),
                    BoneRole::LowerArmR => arm(1).map(|(w, t)| (w, t.lower)),
                    BoneRole::ForearmTwistL => arm(0).map(|(w, t)| (w, t.twist)),
                    BoneRole::ForearmTwistR => arm(1).map(|(w, t)| (w, t.twist)),
                    BoneRole::HandL => arm(0).map(|(w, t)| (w, t.hand)),
                    BoneRole::HandR => arm(1).map(|(w, t)| (w, t.hand)),
                    // The legs always follow the feet.
                    BoneRole::UpperLegL => Some((1.0, leg_turns[0].hip)),
                    BoneRole::UpperLegR => Some((1.0, leg_turns[1].hip)),
                    BoneRole::UpperLegTwistL => Some((1.0, leg_turns[0].thigh)),
                    BoneRole::UpperLegTwistR => Some((1.0, leg_turns[1].thigh)),
                    BoneRole::LowerLegL => Some((1.0, leg_turns[0].shin)),
                    BoneRole::LowerLegR => Some((1.0, leg_turns[1].shin)),
                    BoneRole::FootL => Some((1.0, leg_turns[0].foot)),
                    BoneRole::FootR => Some((1.0, leg_turns[1].foot)),
                    _ => None,
                };
                if let Some((weight, turn)) = led {
                    r_live = r_live.slerp(turn, weight.min(1.0));
                }
                joint_pos[bi] = p_live;
                delta_rot[bi] = r_live;
            }

            volumes[bi] = scale_mat;
        }

        let mut skeleton = Self {
            still: joint_pos_l1,
            joints: joint_pos,
            turns: delta_rot,
            volumes,
            scale: h_scale,
        };
        if let Some(room) = room {
            room.clear_arms(&mut skeleton);
        }
        skeleton
    }

    /// The figure as it moves through the world: turned to its heading and
    /// with the rise and fall of the pelvis.
    pub fn in_world(mut self, pose: &ActionPose) -> Self {
        let turn = pose.turn();
        for at in &mut self.joints {
            *at = turn * *at + Vec3::Y * pose.root_y;
        }
        for rotation in &mut self.turns {
            *rotation = turn * *rotation;
        }
        self
    }

    /// Size of a bone that is scaled along the axes of the character.
    pub fn scales(&self, bone: usize) -> Vec3 {
        let m = &self.volumes[bone];
        Vec3::new(m.x_axis.x, m.y_axis.y, m.z_axis.z) * self.scale
    }

    /// Size of a bone along itself, for points given in the bind pose.
    pub fn size(&self, bone: usize) -> f32 {
        self.scale * self.volumes[bone].determinant().abs().cbrt()
    }

    /// Skin matrices, still without the height of the soles.
    pub fn mats(&self, asset: &SculptedCharacterAsset) -> Vec<Mat4> {
        (0..asset.bones.len()).map(|b| self.mat(asset, b)).collect()
    }

    fn mat(&self, asset: &SculptedCharacterAsset, bone: usize) -> Mat4 {
        Mat4::from_translation(self.joints[bone])
            * Mat4::from_quat(self.turns[bone])
            * self.volumes[bone]
            * Mat4::from_scale(Vec3::splat(self.scale))
            * Mat4::from_translation(-asset.bones[bone].head_rest)
    }

    /// Bones that a limb has lost stay with the one before the cut, so what is
    /// left of the limb moves in one piece.
    pub fn shorten(&mut self, asset: &SculptedCharacterAsset, params: &CausalDeformParams) {
        for (_, end) in asset.ends(params.limb_presence) {
            let lead = self.mat(asset, end.lead);
            for &bone in &end.gone {
                self.joints[bone] = lead.transform_point3(asset.bones[bone].head_rest);
                self.turns[bone] = self.turns[end.lead];
                self.volumes[bone] = self.volumes[end.lead];
            }
        }
    }
}

/// Share of a raised arm that the shoulder itself takes over. It joins in
/// smoothly before the arm is level.
fn shrug_deg(raised: f32) -> f32 {
    let over = (raised - 28.0).max(0.0);
    0.38 * over * over / (over + 30.0)
}

/// A bone and everything below it.
pub(super) fn below(bones: &[SculptedBone], root: usize) -> Vec<usize> {
    let mut inside = vec![false; bones.len()];
    inside[root] = true;
    // Parents may follow their children in the file.
    loop {
        let mut grown = false;
        for i in 0..bones.len() {
            let parent = usize::try_from(bones[i].parent).ok();
            if !inside[i] && parent.is_some_and(|p| inside.get(p) == Some(&true)) {
                inside[i] = true;
                grown = true;
            }
        }
        if !grown {
            break;
        }
    }
    (0..inside.len()).filter(|&i| inside[i]).collect()
}
