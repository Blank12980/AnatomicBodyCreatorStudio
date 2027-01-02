use studio_math::{GpuMuscleInput, GpuMuscleOutput, Vec3};
use studio_rig::{EvaluatedSkeleton, HumanoidJoint};
use studio_schema::CharacterGender;

/// Causal L2 soft-tissue parameters (`belly`, `bust`, `glutes`, `body_fat`).
/// Depends strictly on L1 skeleton anchors; never modifies L1 bones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoftTissueParams {
    pub belly_size: f32,
    pub bust_size: f32,
    pub glute_volume: f32,
    pub body_fat: f32,
}

/// Evaluated anatomical soft-tissue pad anchored to L1 skeleton joints.
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluatedSoftTissue {
    pub id: String,
    pub center_world: Vec3,
    pub axis: Vec3,
    pub radii: Vec3,
    pub forward_push_m: f32,
    pub part_id: u32,
}

/// Maps a muscle identifier to its parent limb slot (`0=L Arm, 1=R Arm, 2=L Leg, 3=R Leg`)
/// and whether it belongs to the distal segment (`forearm` / `calf`).
#[must_use]
pub fn muscle_limb_slot(id: &str) -> Option<(usize, bool)> {
    let is_l = id.ends_with("_L");
    let is_r = id.ends_with("_R");
    if !is_l && !is_r {
        return None;
    }
    if id.starts_with("Brachioradialis_") {
        return Some((if is_l { 0 } else { 1 }, true));
    }
    if id.starts_with("BicepsBrachii_") || id.starts_with("TricepsBrachii_") {
        return Some((if is_l { 0 } else { 1 }, false));
    }
    if id.starts_with("Gastrocnemius_") {
        return Some((if is_l { 2 } else { 3 }, true));
    }
    if id.starts_with("QuadricepsFemoris_") {
        return Some((if is_l { 2 } else { 3 }, false));
    }
    None
}

/// Evaluates the 5 causal L2 soft-tissue pads (`BellyAdipose`, `BreastTissue_L/R`, `GluteAdipose_L/R`)
/// anchored to L1 skeleton joints.
#[must_use]
pub fn evaluate_soft_tissues(
    skel: &EvaluatedSkeleton,
    params: &SoftTissueParams,
) -> Vec<EvaluatedSoftTissue> {
    let s = skel.params.height_m / 1.65;
    let is_male = skel.params.gender == CharacterGender::Male;
    let belly = params.belly_size.clamp(-0.25, 1.5);
    let bust = params.bust_size.clamp(-0.50, 1.5);
    let glute = params.glute_volume.clamp(-0.40, 1.2);
    let fat = params.body_fat.clamp(-0.25, 1.2);

    let hips = skel.posed_pos(HumanoidJoint::Hips);
    let spine = skel.posed_pos(HumanoidJoint::Spine);
    let chest = skel.posed_pos(HumanoidJoint::Chest);
    let chest_up = (skel.posed_pos(HumanoidJoint::UpperChest) - hips).normalize_or_zero();
    let up = if chest_up.length_squared() > 0.1 {
        chest_up
    } else {
        Vec3::Y
    };

    let belly_fwd = (0.008 + 0.105 * belly.max(0.0) + 0.036 * fat.max(0.0)).max(0.004) * s;
    let belly_rx = (0.095 + 0.048 * belly.max(0.0) + 0.025 * fat.max(0.0)) * s;
    let belly_ry = (0.085 + 0.032 * belly.max(0.0) + 0.018 * fat.max(0.0)) * s;

    let base_bust = if is_male { 0.012 } else { 0.036 };
    let bust_fwd = (base_bust + 0.068 * bust + 0.016 * fat).max(0.008) * s;
    let bust_r =
        ((if is_male { 0.042 } else { 0.048 }) + 0.028 * bust + 0.010 * fat).max(0.024) * s;

    let base_glute = if is_male { 0.026 } else { 0.036 };
    let glute_push = (base_glute + 0.052 * glute + 0.018 * fat).max(0.016) * s;
    let glute_r = (0.068 + 0.022 * glute + 0.012 * fat).max(0.038) * s;

    let belly_c = hips.lerp(spine, 0.58) + Vec3::new(0.0, 0.0, 0.062 * s + belly_fwd * 0.34);
    let mut out = Vec::with_capacity(5);
    out.push(EvaluatedSoftTissue {
        id: "BellyAdipose".to_owned(),
        center_world: belly_c,
        axis: up,
        radii: Vec3::new(
            belly_rx,
            belly_ry,
            (0.026 * s + belly_fwd * 0.68).max(0.016 * s),
        ),
        forward_push_m: belly_fwd,
        part_id: 120,
    });
    for (tag, side) in [("L", 1.0_f32), ("R", -1.0_f32)] {
        out.push(EvaluatedSoftTissue {
            id: format!("BreastTissue_{tag}"),
            center_world: chest
                + Vec3::new(side * 0.064 * s, 0.022 * s, 0.068 * s + bust_fwd * 0.38),
            axis: up,
            radii: Vec3::new(bust_r, bust_r * 0.90, bust_fwd * 0.85),
            forward_push_m: bust_fwd,
            part_id: if side > 0.0 { 121 } else { 122 },
        });
        out.push(EvaluatedSoftTissue {
            id: format!("GluteAdipose_{tag}"),
            center_world: hips
                + Vec3::new(
                    side * 0.066 * s,
                    -0.010 * s,
                    -(0.052 * s + glute_push * 0.35),
                ),
            axis: up,
            radii: Vec3::new(glute_r, glute_r * 0.95, glute_push * 0.82),
            forward_push_m: glute_push,
            part_id: if side > 0.0 { 123 } else { 124 },
        });
    }
    out
}

/// Specification of a single analytical volume-preserving muscle group (M3).
#[derive(Clone, Debug, PartialEq)]
pub struct MuscleGroupSpec {
    pub id: String,
    pub origin_joint: HumanoidJoint,
    pub insertion_joint: HumanoidJoint,
    pub origin_local_offset: Vec3,
    pub insertion_local_offset: Vec3,
    pub rest_rx_m: f32,
    pub rest_rz_m: f32,
    pub rest_volume_m3: f32,
    pub deep_layer: bool,
}

/// Live evaluated muscle ellipsoid preserving volume (`V = const`).
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluatedMuscle {
    pub id: String,
    pub deep_layer: bool,
    pub origin_world: Vec3,
    pub insertion_world: Vec3,
    pub center_world: Vec3,
    pub axis: Vec3,
    pub rest_length_m: f32,
    pub posed_length_m: f32,
    pub rest_rx_m: f32,
    pub rest_rz_m: f32,
    pub posed_rx_m: f32,
    pub posed_rz_m: f32,
    pub rest_volume_m3: f32,
    pub posed_volume_m3: f32,
    pub volume_delta_ratio: f32,
    pub tension: f32,
}

impl EvaluatedMuscle {
    /// Packs an evaluated muscle into a GPU input matching `muscle_compute.wgsl`.
    /// `self.rest_rx_m`/`self.rest_rz_m` already include `mass_scale`, so we unscale them before
    /// forwarding `mass_scale` to the shader to avoid double scaling.
    #[must_use]
    pub fn to_gpu_input(&self, mass_scale: f32) -> GpuMuscleInput {
        let scale = mass_scale.clamp(0.6, 1.5);
        GpuMuscleInput {
            origin_rest_len: [
                self.origin_world.x,
                self.origin_world.y,
                self.origin_world.z,
                self.rest_length_m,
            ],
            insertion_rest_rx: [
                self.insertion_world.x,
                self.insertion_world.y,
                self.insertion_world.z,
                self.rest_rx_m / scale,
            ],
            rest_rz_vol_scale: [
                self.rest_rz_m / scale,
                self.rest_volume_m3 / (scale * scale),
                scale,
                if self.deep_layer { 1.0 } else { 0.0 },
            ],
            meta: [0.0; 4],
        }
    }

    #[must_use]
    pub fn to_gpu_output(&self) -> GpuMuscleOutput {
        GpuMuscleOutput {
            center_len: [
                self.center_world.x,
                self.center_world.y,
                self.center_world.z,
                self.posed_length_m,
            ],
            radii_vol_err: [
                self.posed_rx_m,
                self.posed_rz_m,
                self.posed_volume_m3,
                self.volume_delta_ratio,
            ],
            axis_tension: [self.axis.x, self.axis.y, self.axis.z, self.tension],
            meta: [0.0; 4],
        }
    }
}

/// Ellipsoid volume formula matching `muscle_compute.wgsl` (`V = (4/3) * pi * rx * rz * (L/2)`).
#[must_use]
pub fn ellipsoid_volume(rx: f32, rz: f32, length_m: f32) -> f32 {
    (4.0 / 3.0) * std::f32::consts::PI * rx * rz * (length_m * 0.5)
}

fn build_spec(
    skel: &EvaluatedSkeleton,
    id: &str,
    origin: (HumanoidJoint, Vec3),
    insertion: (HumanoidJoint, Vec3),
    radii: (f32, f32),
    deep_layer: bool,
) -> MuscleGroupSpec {
    let (origin_joint, origin_local_offset) = origin;
    let (insertion_joint, insertion_local_offset) = insertion;
    let (rest_rx_m, rest_rz_m) = radii;
    let o_w = skel.bind_world[origin_joint.index()].transform_point3(origin_local_offset);
    let i_w = skel.bind_world[insertion_joint.index()].transform_point3(insertion_local_offset);
    let l0 = (i_w - o_w).length().max(0.02);
    MuscleGroupSpec {
        id: id.to_owned(),
        origin_joint,
        insertion_joint,
        origin_local_offset,
        insertion_local_offset,
        rest_rx_m,
        rest_rz_m,
        rest_volume_m3: ellipsoid_volume(rest_rx_m, rest_rz_m, l0),
        deep_layer,
    }
}

/// Generates all 26 core form-defining humanoid muscle groups attached in bone-local coordinates.
#[must_use]
pub fn build_muscle_specs(bind_skel: &EvaluatedSkeleton) -> Vec<MuscleGroupSpec> {
    let s = bind_skel.params.height_m / 1.65;
    let mut specs = Vec::with_capacity(26);

    // 2 axial central muscle groups (deep + superficial)
    specs.push(build_spec(
        bind_skel,
        "RectusAbdominis",
        (HumanoidJoint::Hips, Vec3::new(0.0, 0.04 * s, 0.072 * s)),
        (HumanoidJoint::Chest, Vec3::new(0.0, 0.02 * s, 0.082 * s)),
        (0.048 * s, 0.022 * s),
        false,
    ));
    specs.push(build_spec(
        bind_skel,
        "ErectorSpinae",
        (HumanoidJoint::Hips, Vec3::new(0.0, 0.03 * s, -0.055 * s)),
        (
            HumanoidJoint::UpperChest,
            Vec3::new(0.0, 0.01 * s, -0.068 * s),
        ),
        (0.052 * s, 0.028 * s),
        true,
    ));

    // 12 bilateral pairs = 24 muscles (total 26 groups).
    for (side, tag, clav, scap, ua, uat, la, ft, ul, ll, foot) in [
        (
            1.0_f32,
            "L",
            HumanoidJoint::LeftClavicle,
            HumanoidJoint::LeftScapula,
            HumanoidJoint::LeftUpperArm,
            HumanoidJoint::LeftUpperArmTwist,
            HumanoidJoint::LeftLowerArm,
            HumanoidJoint::LeftForearmTwist,
            HumanoidJoint::LeftUpperLeg,
            HumanoidJoint::LeftLowerLeg,
            HumanoidJoint::LeftFoot,
        ),
        (
            -1.0_f32,
            "R",
            HumanoidJoint::RightClavicle,
            HumanoidJoint::RightScapula,
            HumanoidJoint::RightUpperArm,
            HumanoidJoint::RightUpperArmTwist,
            HumanoidJoint::RightLowerArm,
            HumanoidJoint::RightForearmTwist,
            HumanoidJoint::RightUpperLeg,
            HumanoidJoint::RightLowerLeg,
            HumanoidJoint::RightFoot,
        ),
    ] {
        // PectoralisMajor
        specs.push(build_spec(
            bind_skel,
            &format!("PectoralisMajor_{tag}"),
            (
                HumanoidJoint::Chest,
                Vec3::new(side * 0.035 * s, 0.06 * s, 0.085 * s),
            ),
            (ua, Vec3::new(side * 0.03 * s, -0.01 * s, 0.032 * s)),
            (0.054 * s, 0.026 * s),
            false,
        ));
        // DeltoidAnterior
        specs.push(build_spec(
            bind_skel,
            &format!("DeltoidAnterior_{tag}"),
            (clav, Vec3::new(side * 0.05 * s, 0.01 * s, 0.025 * s)),
            (uat, Vec3::new(side * 0.02 * s, 0.0, 0.015 * s)),
            (0.034 * s, 0.030 * s),
            false,
        ));
        // DeltoidLateral
        specs.push(build_spec(
            bind_skel,
            &format!("DeltoidLateral_{tag}"),
            (scap, Vec3::new(side * 0.055 * s, 0.018 * s, 0.0)),
            (uat, Vec3::new(side * 0.03 * s, 0.005 * s, -0.005 * s)),
            (0.038 * s, 0.034 * s),
            false,
        ));
        // TrapeziusUpper
        specs.push(build_spec(
            bind_skel,
            &format!("TrapeziusUpper_{tag}"),
            (
                HumanoidJoint::Neck,
                Vec3::new(side * 0.022 * s, 0.04 * s, -0.042 * s),
            ),
            (clav, Vec3::new(side * 0.075 * s, 0.01 * s, -0.015 * s)),
            (0.032 * s, 0.022 * s),
            false,
        ));
        // LatissimusDorsi
        specs.push(build_spec(
            bind_skel,
            &format!("LatissimusDorsi_{tag}"),
            (
                HumanoidJoint::Spine,
                Vec3::new(side * 0.042 * s, 0.02 * s, -0.068 * s),
            ),
            (ua, Vec3::new(side * 0.045 * s, -0.025 * s, -0.015 * s)),
            (0.046 * s, 0.020 * s),
            true,
        ));
        // BicepsBrachii (sensitive to elbow flexion!)
        specs.push(build_spec(
            bind_skel,
            &format!("BicepsBrachii_{tag}"),
            (ua, Vec3::new(side * 0.015 * s, 0.012 * s, 0.030 * s)),
            (la, Vec3::new(side * 0.038 * s, 0.005 * s, 0.026 * s)),
            (0.028 * s, 0.030 * s),
            false,
        ));
        // TricepsBrachii (deep antagonist on back of arm)
        specs.push(build_spec(
            bind_skel,
            &format!("TricepsBrachii_{tag}"),
            (ua, Vec3::new(side * 0.025 * s, -0.01 * s, -0.028 * s)),
            (la, Vec3::new(-side * 0.02 * s, -0.005 * s, -0.028 * s)),
            (0.027 * s, 0.026 * s),
            true,
        ));
        // Brachioradialis (forearm flexor)
        specs.push(build_spec(
            bind_skel,
            &format!("Brachioradialis_{tag}"),
            (uat, Vec3::new(side * 0.04 * s, 0.01 * s, 0.018 * s)),
            (ft, Vec3::new(side * 0.055 * s, 0.005 * s, 0.014 * s)),
            (0.021 * s, 0.020 * s),
            false,
        ));
        // ExternalOblique
        specs.push(build_spec(
            bind_skel,
            &format!("ExternalOblique_{tag}"),
            (
                HumanoidJoint::Hips,
                Vec3::new(side * 0.095 * s, 0.02 * s, 0.025 * s),
            ),
            (
                HumanoidJoint::Chest,
                Vec3::new(side * 0.105 * s, -0.01 * s, 0.02 * s),
            ),
            (0.032 * s, 0.026 * s),
            true,
        ));
        // GluteusMaximus
        specs.push(build_spec(
            bind_skel,
            &format!("GluteusMaximus_{tag}"),
            (
                HumanoidJoint::Hips,
                Vec3::new(side * 0.068 * s, 0.02 * s, -0.062 * s),
            ),
            (ul, Vec3::new(side * 0.022 * s, -0.095 * s, -0.045 * s)),
            (0.062 * s, 0.050 * s),
            false,
        ));
        // QuadricepsFemoris
        specs.push(build_spec(
            bind_skel,
            &format!("QuadricepsFemoris_{tag}"),
            (ul, Vec3::new(0.0, -0.02 * s, 0.038 * s)),
            (ll, Vec3::new(0.0, 0.02 * s, 0.042 * s)),
            (0.052 * s, 0.046 * s),
            false,
        ));
        // Gastrocnemius (calf)
        specs.push(build_spec(
            bind_skel,
            &format!("Gastrocnemius_{tag}"),
            (ll, Vec3::new(0.0, -0.018 * s, -0.035 * s)),
            (foot, Vec3::new(0.0, 0.055 * s, -0.032 * s)),
            (0.036 * s, 0.038 * s),
            false,
        ));
    }

    specs
}

/// Evaluates all muscles with exact analytical volume conservation (`|ΔV/V| < 1e-5`).
#[must_use]
pub fn evaluate_muscles(
    specs: &[MuscleGroupSpec],
    skel: &EvaluatedSkeleton,
    mass_scale: f32,
) -> Vec<EvaluatedMuscle> {
    let scale = mass_scale.clamp(0.6, 1.5);
    specs
        .iter()
        .map(|spec| {
            let o_b = skel.bind_world[spec.origin_joint.index()]
                .transform_point3(spec.origin_local_offset);
            let i_b = skel.bind_world[spec.insertion_joint.index()]
                .transform_point3(spec.insertion_local_offset);
            let rest_len = (i_b - o_b).length().max(0.02);

            let o_w = skel.posed_world[spec.origin_joint.index()]
                .transform_point3(spec.origin_local_offset);
            let i_w = skel.posed_world[spec.insertion_joint.index()]
                .transform_point3(spec.insertion_local_offset);
            let delta = i_w - o_w;
            let raw_len = delta.length().max(0.005);
            let axis = delta / raw_len;
            let posed_len = raw_len.clamp(rest_len * 0.45, rest_len * 1.65);

            // Preserve volume exactly relative to scaled rest volume (`k = sqrt(L0 / L)`).
            let k = (rest_len / posed_len).sqrt();
            let rest_rx = spec.rest_rx_m * scale;
            let rest_rz = spec.rest_rz_m * scale;
            let rest_vol = ellipsoid_volume(rest_rx, rest_rz, rest_len);
            let posed_rx = rest_rx * k;
            let posed_rz = rest_rz * k;
            let posed_vol = ellipsoid_volume(posed_rx, posed_rz, posed_len);
            let vol_err = ((posed_vol - rest_vol) / rest_vol.max(1e-8)).abs();

            // Contraction / stretch tension metric (`0..1`) driving heatmap color.
            let strain = ((rest_len - posed_len) / rest_len).abs();
            let tension = (strain * 2.8).clamp(0.0, 1.0);

            EvaluatedMuscle {
                id: spec.id.clone(),
                deep_layer: spec.deep_layer,
                origin_world: o_w,
                insertion_world: i_w,
                center_world: (o_w + i_w) * 0.5,
                axis,
                rest_length_m: rest_len,
                posed_length_m: posed_len,
                rest_rx_m: rest_rx,
                rest_rz_m: rest_rz,
                posed_rx_m: posed_rx,
                posed_rz_m: posed_rz,
                rest_volume_m3: rest_vol,
                posed_volume_m3: posed_vol,
                volume_delta_ratio: vol_err,
                tension,
            }
        })
        .collect()
}
