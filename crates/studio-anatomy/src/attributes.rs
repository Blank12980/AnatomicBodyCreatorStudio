use studio_math::{color, Vec2, Vec3};
use studio_rig::{EvaluatedSkeleton, HumanoidJoint};
use studio_schema::{HairstylePreset, LimbState, OutfitPreset};

use crate::muscles::EvaluatedSoftTissue;
use crate::skin::make_symmetric_ring12;

/// Anchored hair strand chain used both for rendering and XPBD spring-bone physics (M6).
#[derive(Clone, Debug, PartialEq)]
pub struct HairStrandChain {
    pub name: String,
    pub root_joint: HumanoidJoint,
    pub rest_points: Vec<Vec3>,
    pub radius_m: f32,
}

/// Procedural skinned mesh for attributes (`Hair`, `Outfit`) exported into glTF/VRM.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeMesh {
    pub name: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    pub part_id: u32,
    pub color: [f32; 4],
}

/// Generated Anime MVP hairstyle with crown cap, bangs, side-locks, and physics strand chains.
#[derive(Clone, Debug, PartialEq)]
pub struct HairstyleAsset {
    pub preset: HairstylePreset,
    pub mesh: AttributeMesh,
    pub chains: Vec<HairStrandChain>,
}

/// Generated starter outfit auto-fitted radially over canonical skin rings (`+8 mm` clearance).
#[derive(Clone, Debug, PartialEq)]
pub struct OutfitAsset {
    pub preset: OutfitPreset,
    pub mesh: AttributeMesh,
    pub hem_particles_rest: Vec<Vec3>,
}

fn push_ribbon_strip(
    mesh: &mut AttributeMesh,
    spine: &[Vec3],
    base_half_w: f32,
    tip_half_w: f32,
    side_axis: Vec3,
    joint: HumanoidJoint,
) {
    if spine.len() < 2 {
        return;
    }
    let start = mesh.positions.len() as u32;
    let n = spine.len();
    for (i, &pt) in spine.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let hw = base_half_w + (tip_half_w - base_half_w) * t;
        let tangent = if i + 1 < n {
            (spine[i + 1] - pt).normalize_or_zero()
        } else {
            (pt - spine[i - 1]).normalize_or_zero()
        };
        let norm = side_axis.cross(tangent).normalize_or_zero();
        mesh.positions.push(pt - side_axis * hw);
        mesh.positions.push(pt + side_axis * hw);
        mesh.normals.push(norm);
        mesh.normals.push(norm);
        mesh.uvs.push(Vec2::new(0.0, t));
        mesh.uvs.push(Vec2::new(1.0, t));
        mesh.joints.push([joint as u16, 0, 0, 0]);
        mesh.joints.push([joint as u16, 0, 0, 0]);
        mesh.weights.push([1.0, 0.0, 0.0, 0.0]);
        mesh.weights.push([1.0, 0.0, 0.0, 0.0]);
    }
    for i in 0..(n - 1) {
        let b = start + (i as u32) * 2;
        mesh.indices
            .extend_from_slice(&[b, b + 1, b + 3, b, b + 3, b + 2]);
        // Backface copy for thin hair ribbon visibility from all angles.
        mesh.indices
            .extend_from_slice(&[b, b + 3, b + 1, b, b + 2, b + 3]);
    }
}

fn push_dome_cap(
    mesh: &mut AttributeMesh,
    center: Vec3,
    rx: f32,
    ry: f32,
    rz: f32,
    joint: HumanoidJoint,
) {
    let rings = 6usize;
    let segs = 16usize;
    let start = mesh.positions.len() as u32;
    for ri in 0..=rings {
        let phi = 0.05 + (ri as f32 / rings as f32) * (std::f32::consts::FRAC_PI_2 - 0.06);
        let cp = phi.cos();
        let sp = phi.sin();
        for si in 0..segs {
            let th = (si as f32 / segs as f32) * std::f32::consts::TAU;
            let local = Vec3::new(th.cos() * rx * cp, sp * ry, th.sin() * rz * cp);
            mesh.positions.push(center + local);
            mesh.normals.push(local.normalize_or_zero());
            mesh.uvs
                .push(Vec2::new(si as f32 / segs as f32, ri as f32 / rings as f32));
            mesh.joints.push([joint as u16, 0, 0, 0]);
            mesh.weights.push([1.0, 0.0, 0.0, 0.0]);
        }
    }
    for ri in 0..rings {
        for si in 0..segs {
            let sn = (si + 1) % segs;
            let a = start + (ri * segs + si) as u32;
            let b = start + (ri * segs + sn) as u32;
            let c = start + ((ri + 1) * segs + sn) as u32;
            let d = start + ((ri + 1) * segs + si) as u32;
            // Outward CCW winding matching radially outward dome normals.
            mesh.indices.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }
}

/// Builds a parametric hairstyle fitted to the evaluated skeleton head size.
#[must_use]
pub fn build_hairstyle(skel: &EvaluatedSkeleton, preset: HairstylePreset) -> HairstyleAsset {
    let hh = skel.params.head_height_m();
    let curve = skel.params.curve();
    let head_p = skel.posed_pos(HumanoidJoint::Head);
    let head_c = head_p + Vec3::new(0.0, hh * 0.30, 0.0);
    let rx = hh * 0.43 * curve.head_width_scale;
    let ry = hh * 0.51;
    let rz = hh * 0.47;

    let mut mesh = AttributeMesh {
        name: "Hair".to_owned(),
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        joints: Vec::new(),
        weights: Vec::new(),
        indices: Vec::new(),
        part_id: 10,
        color: [0.06, 0.08, 0.08, 1.0],
    };
    push_dome_cap(
        &mut mesh,
        head_c + Vec3::new(0.0, 0.012, -0.008),
        rx,
        ry,
        rz,
        HumanoidJoint::Head,
    );

    // Front swept bangs seated cleanly onto upper forehead (kept clear of eyes).
    for (i, bx) in [-0.048_f32, -0.016, 0.018, 0.050].iter().enumerate() {
        let x = bx * (hh / 0.235);
        let sway = if i < 2 { -0.008 } else { 0.008 };
        let pts = vec![
            head_c + Vec3::new(x, ry * 0.64, rz * 0.84),
            head_c + Vec3::new(x + sway * 0.5, ry * 0.40, rz * 0.99),
            head_c + Vec3::new(x + sway, ry * 0.16, rz * 1.01),
        ];
        push_ribbon_strip(&mut mesh, &pts, 0.016, 0.005, Vec3::X, HumanoidJoint::Head);
    }

    let mut chains = Vec::new();
    match preset {
        HairstylePreset::LongStraight => {
            // 5 long back hair ribbon chains (draping past upper chest along -Z).
            for (i, bx) in [-0.064_f32, -0.032, 0.0, 0.032, 0.064].iter().enumerate() {
                let x = bx * (hh / 0.235);
                let root = head_c + Vec3::new(x, 0.02, -rz * 0.96);
                let pts = (0..5)
                    .map(|k| {
                        let t = k as f32 / 4.0;
                        root + Vec3::new(
                            x * t * 0.25,
                            -t * 0.34 * (skel.params.height_m / 1.65),
                            -t * 0.045,
                        )
                    })
                    .collect::<Vec<_>>();
                push_ribbon_strip(&mut mesh, &pts, 0.024, 0.012, Vec3::X, HumanoidJoint::Head);
                chains.push(HairStrandChain {
                    name: format!("HairBack_{i}"),
                    root_joint: HumanoidJoint::Head,
                    rest_points: pts,
                    radius_m: 0.016,
                });
            }
            // Side locks
            for (idx, side) in [-1.0_f32, 1.0].iter().enumerate() {
                let pts = vec![
                    head_c + Vec3::new(side * rx * 0.93, 0.02, 0.018),
                    head_c + Vec3::new(side * rx * 0.94, -0.09, 0.026),
                    head_c + Vec3::new(side * rx * 0.88, -0.19, 0.032),
                ];
                push_ribbon_strip(&mut mesh, &pts, 0.018, 0.007, Vec3::Z, HumanoidJoint::Head);
                chains.push(HairStrandChain {
                    name: format!("HairSide_{idx}"),
                    root_joint: HumanoidJoint::Head,
                    rest_points: pts,
                    radius_m: 0.012,
                });
            }
        }
        HairstylePreset::TwinTailBob => {
            // Short bob back strands + bilateral twin-tails.
            for (i, bx) in [-0.052_f32, -0.018, 0.018, 0.052].iter().enumerate() {
                let x = bx * (hh / 0.235);
                let root = head_c + Vec3::new(x, 0.01, -rz * 0.96);
                let pts = vec![
                    root,
                    root + Vec3::new(0.0, -0.08, -0.018),
                    root + Vec3::new(0.0, -0.15, -0.025),
                ];
                push_ribbon_strip(&mut mesh, &pts, 0.024, 0.018, Vec3::X, HumanoidJoint::Head);
                chains.push(HairStrandChain {
                    name: format!("BobBack_{i}"),
                    root_joint: HumanoidJoint::Head,
                    rest_points: pts,
                    radius_m: 0.014,
                });
            }
            for (idx, side) in [-1.0_f32, 1.0].iter().enumerate() {
                let root = head_c + Vec3::new(side * rx * 0.98, ry * 0.36, -0.035);
                let pts = (0..5)
                    .map(|k| {
                        let t = k as f32 / 4.0;
                        root + Vec3::new(side * (0.04 + t * 0.09), -t * 0.32, -t * 0.06)
                    })
                    .collect::<Vec<_>>();
                push_ribbon_strip(&mut mesh, &pts, 0.022, 0.008, Vec3::Z, HumanoidJoint::Head);
                chains.push(HairStrandChain {
                    name: format!("TwinTail_{idx}"),
                    root_joint: HumanoidJoint::Head,
                    rest_points: pts,
                    radius_m: 0.016,
                });
            }
        }
    }

    HairstyleAsset {
        preset,
        mesh,
        chains,
    }
}

fn push_fitted_garment_tube(
    mesh: &mut AttributeMesh,
    rings: &[Vec<Vec3>],
    joint_per_ring: &[([u16; 4], [f32; 4])],
) {
    let segs = 12usize;
    let start = mesh.positions.len() as u32;
    for (ri, ring) in rings.iter().enumerate() {
        let vt = ri as f32 / (rings.len() - 1).max(1) as f32;
        let (jb, wb) = joint_per_ring[ri];
        let c: Vec3 = ring.iter().copied().sum::<Vec3>() / segs as f32;
        for (si, &p) in ring.iter().enumerate() {
            mesh.positions.push(p);
            mesh.normals.push((p - c).normalize_or_zero());
            mesh.uvs.push(Vec2::new(si as f32 / segs as f32, vt));
            mesh.joints.push(jb);
            mesh.weights.push(wb);
        }
    }
    let flip_side = if rings.len() >= 2 {
        let c0: Vec3 = rings[0].iter().copied().sum::<Vec3>() / (segs as f32);
        let c1: Vec3 = rings[1].iter().copied().sum::<Vec3>() / (segs as f32);
        let mid = (c0 + c1) * 0.5;
        let pa = rings[0][0];
        let pb = rings[0][1];
        let pc = rings[1][1];
        let pd = rings[1][0];
        let q_center = (pa + pb + pc + pd) * 0.25;
        (pb - pa).cross(pc - pa).dot(q_center - mid) < 0.0
    } else {
        false
    };
    for ri in 0..(rings.len() - 1) {
        for si in 0..segs {
            let sn = (si + 1) % segs;
            let a = start + (ri * segs + si) as u32;
            let b = start + (ri * segs + sn) as u32;
            let c = start + ((ri + 1) * segs + sn) as u32;
            let d = start + ((ri + 1) * segs + si) as u32;
            if flip_side {
                mesh.indices.extend_from_slice(&[a, d, c, a, c, b]);
            } else {
                mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }
}

/// Builds starter outfit auto-fitted with `+18 mm` radial clearance over canonical torso/pelvis rings.
#[must_use]
pub fn build_outfit(skel: &EvaluatedSkeleton, preset: OutfitPreset) -> Option<OutfitAsset> {
    if preset == OutfitPreset::None {
        return None;
    }
    let p = &skel.params;
    let curve = p.curve();
    let pad = 0.018; // 18 mm outward clearance prevents skin clipping across proportion changes.
    let waist_rx = (p.waist_m / (2.0 * std::f32::consts::PI)) * 1.18 * curve.waist_taper_bias + pad;
    let waist_rz = (p.waist_m / (2.0 * std::f32::consts::PI)) * 0.80 * curve.rib_depth_scale + pad;
    let chest_rx = (p.shoulder_width_m * 0.39) * curve.torso_slender_scale + pad;
    let chest_rz = p.chest_depth_m * 0.50 + pad;
    let hip_rx = p.hip_width_m * 0.50 + pad;
    let hip_rz = chest_rz * 0.96 + pad * 0.5;

    let hips_p = skel.posed_pos(HumanoidJoint::Hips);
    let spine_p = skel.posed_pos(HumanoidJoint::Spine);
    let chest_p = skel.posed_pos(HumanoidJoint::Chest);
    let uchest_p = skel.posed_pos(HumanoidJoint::UpperChest);
    let sh_y = skel
        .posed_pos(HumanoidJoint::LeftUpperArm)
        .y
        .max(uchest_p.y + 0.02);

    let mut mesh = AttributeMesh {
        name: "Outfit".to_owned(),
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        joints: Vec::new(),
        weights: Vec::new(),
        indices: Vec::new(),
        part_id: 20,
        color: [0.055, 0.072, 0.068, 1.0],
    };

    let w1 = |j: HumanoidJoint| ([j as u16, 0, 0, 0], [1.0_f32, 0.0, 0.0, 0.0]);
    let w2 = |j0: HumanoidJoint, j1: HumanoidJoint, t: f32| {
        ([j0 as u16, j1 as u16, 0, 0], [1.0 - t, t, 0.0, 0.0])
    };

    // Fitted studio tunic + shorts hem ring extending cleanly below hips.
    let hem_ring = make_symmetric_ring12(
        Vec3::new(0.0, hips_p.y - 0.13, hips_p.z),
        hip_rx * 1.08,
        hip_rz * 1.08,
    );
    let rings = vec![
        hem_ring.clone(),
        make_symmetric_ring12(hips_p, hip_rx * 1.04, hip_rz * 1.04),
        make_symmetric_ring12(spine_p, waist_rx, waist_rz),
        make_symmetric_ring12(chest_p, chest_rx, chest_rz),
        make_symmetric_ring12(uchest_p, p.shoulder_width_m * 0.43 + pad, chest_rz * 0.92),
        make_symmetric_ring12(
            Vec3::new(0.0, sh_y, uchest_p.z),
            p.shoulder_width_m * 0.47 + pad,
            chest_rz * 0.88,
        ),
    ];
    let bw = vec![
        w1(HumanoidJoint::Hips),
        w1(HumanoidJoint::Hips),
        w2(HumanoidJoint::Hips, HumanoidJoint::Spine, 0.65),
        w2(HumanoidJoint::Spine, HumanoidJoint::Chest, 0.70),
        w2(HumanoidJoint::Chest, HumanoidJoint::UpperChest, 0.75),
        w2(HumanoidJoint::UpperChest, HumanoidJoint::Neck, 0.10),
    ];
    push_fitted_garment_tube(&mut mesh, &rings, &bw);

    Some(OutfitAsset {
        preset,
        mesh,
        hem_particles_rest: hem_ring,
    })
}

/// Builds a causal L3 outfit expanded around L2 soft-tissue pads (`belly`, `bust`, `glutes`)
/// with `+14 mm` ease so soft tissue never pokes through, omitting shorts on absent legs.
#[must_use]
pub fn build_causal_outfit(
    skel: &EvaluatedSkeleton,
    soft_tissues: &[EvaluatedSoftTissue],
    preset: OutfitPreset,
    color_linear: [f32; 4],
) -> Option<OutfitAsset> {
    let mut asset = build_outfit(skel, preset)?;
    asset.mesh.color = color_linear;
    let s = skel.params.height_m / 1.65;

    for i in 0..asset.mesh.positions.len() {
        let mut p = asset.mesh.positions[i];
        let mut delta = Vec3::ZERO;
        for pad in soft_tissues {
            let rx = (pad.radii.x * 1.45).max(0.04);
            let ry = (pad.radii.y * 1.45).max(0.04);
            let dx = (p.x - pad.center_world.x) / rx;
            let dy = (p.y - pad.center_world.y) / ry;
            let falloff = (-(dx * dx + dy * dy)).exp();
            if pad.id.starts_with("BellyAdipose") {
                if p.z > -0.02 * s {
                    let front_w = ((p.z + 0.02 * s) / (0.10 * s)).clamp(0.0, 1.0);
                    delta.z += (pad.forward_push_m * 0.96 + 0.012) * falloff * front_w;
                }
                let lat_w = (p.x.abs() / rx).clamp(0.0, 1.0);
                delta.x += p.x.signum() * (pad.forward_push_m * 0.36 * falloff * lat_w);
            } else if pad.id.starts_with("BreastTissue_") {
                if p.z > 0.0 {
                    let front_w = (p.z / (0.09 * s)).clamp(0.0, 1.0);
                    delta.z += (pad.forward_push_m * 1.0 + 0.012) * falloff * front_w;
                }
            } else if pad.id.starts_with("GluteAdipose_") && p.z < 0.02 * s {
                let back_w = ((0.02 * s - p.z) / (0.09 * s)).clamp(0.0, 1.0);
                delta.z -= (pad.forward_push_m * 0.98 + 0.010) * falloff * back_w;
            }
        }
        p += delta;
        asset.mesh.positions[i] = p;
    }

    // Add brief fitted shorts cylinders for present legs.
    for (slot, ul, ll) in [
        (
            2usize,
            HumanoidJoint::LeftUpperLeg,
            HumanoidJoint::LeftLowerLeg,
        ),
        (
            3usize,
            HumanoidJoint::RightUpperLeg,
            HumanoidJoint::RightLowerLeg,
        ),
    ] {
        if skel.limb_presence[slot] == LimbState::Absent {
            continue;
        }
        let p_ul = skel.posed_pos(ul);
        let p_ll = skel.posed_pos(ll);
        let short_rings = vec![
            make_symmetric_ring12(p_ul + Vec3::new(0.0, 0.02 * s, 0.0), 0.088 * s, 0.090 * s),
            make_symmetric_ring12(p_ul.lerp(p_ll, 0.40), 0.078 * s, 0.080 * s),
        ];
        let bw = [([ul as u16, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]); 2];
        push_fitted_garment_tube(&mut asset.mesh, &short_rings, &bw);
    }

    Some(asset)
}

fn hsv_to_linear_rgb(h_deg: f32, s: f32, v: f32) -> [f32; 4] {
    let [r, g, b] = color::to_linear(color::from_hsv([h_deg, s, v]));
    [r, g, b, 1.0]
}

fn push_eye_disc(
    out: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    indices: &mut Vec<u32>,
    center: Vec3,
    rx: f32,
    ry: f32,
    segs: usize,
    color: [f32; 4],
) {
    let base = out.len() as u32;
    let n = Vec3::Z;
    out.push((center, n, color));
    for i in 0..segs {
        let th = (i as f32 / segs as f32) * std::f32::consts::TAU;
        out.push((
            center + Vec3::new(th.cos() * rx, th.sin() * ry, 0.0),
            n,
            color,
        ));
    }
    for i in 0..segs {
        let a = base;
        let b = base + 1 + i as u32;
        let c = base + 1 + ((i + 1) % segs) as u32;
        indices.extend_from_slice(&[a, b, c, a, c, b]);
    }
}

/// Generates stylized anime eye geometry (sclera + colored iris + pupil) attached to the head,
/// supporting live blinking via vertical scale (`blink_weight` in `0.0..=1.0`).
#[must_use]
pub fn build_anime_eyes_mesh(
    skel: &EvaluatedSkeleton,
    eye_hue_deg: f32,
    blink_weight: f32,
) -> (AttributeMesh, Vec<[f32; 4]>) {
    let hh = skel.params.head_height_m();
    let curve = skel.params.curve();
    let head_p = skel.posed_pos(HumanoidJoint::Head);
    let head_rot = skel.posed_world[HumanoidJoint::Head.index()];
    let head_c = head_p + Vec3::new(0.0, hh * 0.30, 0.0);
    let h_rx = hh * 0.38 * curve.head_width_scale * skel.params.head_width_scale;
    let h_ry = hh * 0.48;
    let h_rz = hh * 0.42;
    let eye_sy = (1.0 - 0.88 * blink_weight.clamp(0.0, 1.0)).max(0.08);

    let iris_col = hsv_to_linear_rgb(eye_hue_deg, 0.72, 0.78);
    let sclera_col = [0.94, 0.92, 0.92, 1.0];
    let pupil_col = [0.02, 0.02, 0.03, 1.0];

    let mut raw: Vec<(Vec3, Vec3, [f32; 4])> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let forward = head_rot.transform_vector3(Vec3::Z).normalize_or_zero();
    let right = head_rot.transform_vector3(Vec3::X).normalize_or_zero();
    let up = head_rot.transform_vector3(Vec3::Y).normalize_or_zero();

    for side in [-1.0_f32, 1.0_f32] {
        let base_p =
            head_c + right * (side * h_rx * 0.38) + up * (h_ry * 0.04) + forward * (h_rz * 1.01);
        push_eye_disc(
            &mut raw,
            &mut indices,
            base_p,
            hh * 0.082,
            hh * 0.068 * eye_sy,
            12,
            sclera_col,
        );
        push_eye_disc(
            &mut raw,
            &mut indices,
            base_p + forward * 0.0025,
            hh * 0.052,
            hh * 0.058 * eye_sy,
            12,
            iris_col,
        );
        push_eye_disc(
            &mut raw,
            &mut indices,
            base_p + forward * 0.0045,
            hh * 0.024,
            hh * 0.028 * eye_sy,
            10,
            pupil_col,
        );
        push_eye_disc(
            &mut raw,
            &mut indices,
            base_p + right * (-side * hh * 0.018) + up * (hh * 0.022 * eye_sy) + forward * 0.006,
            hh * 0.014,
            hh * 0.014 * eye_sy,
            8,
            sclera_col,
        );
    }

    let mut positions = Vec::with_capacity(raw.len());
    let mut normals = Vec::with_capacity(raw.len());
    let mut uvs = Vec::with_capacity(raw.len());
    let mut colors = Vec::with_capacity(raw.len());
    let mut joints = Vec::with_capacity(raw.len());
    let mut weights = Vec::with_capacity(raw.len());
    for (p, n, col) in raw {
        positions.push(p);
        normals.push(if forward.length_squared() > 0.1 {
            forward
        } else {
            n
        });
        uvs.push(Vec2::new(0.5, 0.5));
        colors.push(col);
        joints.push([HumanoidJoint::Head as u16, 0, 0, 0]);
        weights.push([1.0, 0.0, 0.0, 0.0]);
    }
    (
        AttributeMesh {
            name: "AnimeEyes".to_owned(),
            positions,
            normals,
            uvs,
            joints,
            weights,
            indices,
            part_id: 2,
            color: iris_col,
        },
        colors,
    )
}
