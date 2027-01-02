use std::collections::BTreeMap;

use studio_math::{GpuSkinParams, GpuSkinVertexIn, GpuSkinVertexOut, Vec2, Vec3};
use studio_rig::{EvaluatedSkeleton, HumanoidJoint};
use studio_schema::{HairstylePreset, LimbState, OutfitPreset, StyleProfile};

use crate::muscles::{EvaluatedMuscle, EvaluatedSoftTissue};

/// L3 external-only skin appearance parameters (never alter L1 skeleton or L2 muscles).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinAppearanceParams {
    pub skin_thickness_mm: f32,
    pub skin_smoothness: f32,
    pub skin_color_linear: [f32; 4],
    pub eye_hue_deg: f32,
}

impl Default for SkinAppearanceParams {
    fn default() -> Self {
        Self {
            skin_thickness_mm: 2.0,
            skin_smoothness: 0.80,
            skin_color_linear: [0.85, 0.72, 0.64, 1.0],
            eye_hue_deg: 195.0,
        }
    }
}

/// Deterministic FNV-1a causal dependency hashes (`L1 -> L2 -> L3`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CausalHashes {
    pub l1: u32,
    pub l2: u32,
    pub l3: u32,
}

fn fnv1a_update(mut h: u32, val: f32) -> u32 {
    let q = (val * 10_000.0).round() as i32;
    for b in q.to_le_bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// L3 appearance parameters hashed into [`CausalHashes::l3`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppearanceHashInput {
    pub skin: SkinAppearanceParams,
    pub hair_preset: HairstylePreset,
    pub outfit_preset: OutfitPreset,
    pub hair_color_linear: [f32; 4],
    pub outfit_color_linear: [f32; 4],
}

/// Computes strict DAG hashes where `l2` seeds from `l1` and `l3` seeds from `l2`.
#[must_use]
pub fn compute_causal_hashes(
    skel: &EvaluatedSkeleton,
    muscles: &[EvaluatedMuscle],
    soft_tissues: &[EvaluatedSoftTissue],
    look: &AppearanceHashInput,
) -> CausalHashes {
    let mut l1 = 2_166_136_261_u32;
    for p in &skel.posed_positions {
        l1 = fnv1a_update(l1, p.x);
        l1 = fnv1a_update(l1, p.y);
        l1 = fnv1a_update(l1, p.z);
    }
    l1 = fnv1a_update(l1, skel.params.head_width_scale);
    l1 = fnv1a_update(l1, skel.params.jaw_width_scale);
    l1 = fnv1a_update(l1, skel.params.foot_size_scale);
    for st in &skel.limb_presence {
        l1 = fnv1a_update(l1, *st as u8 as f32);
    }

    let mut l2 = l1;
    for m in muscles {
        l2 = fnv1a_update(l2, m.center_world.x);
        l2 = fnv1a_update(l2, m.center_world.y);
        l2 = fnv1a_update(l2, m.center_world.z);
        l2 = fnv1a_update(l2, m.posed_rx_m);
        l2 = fnv1a_update(l2, m.posed_rz_m);
    }
    for t in soft_tissues {
        l2 = fnv1a_update(l2, t.center_world.x);
        l2 = fnv1a_update(l2, t.center_world.y);
        l2 = fnv1a_update(l2, t.center_world.z);
        l2 = fnv1a_update(l2, t.radii.x);
        l2 = fnv1a_update(l2, t.radii.z);
        l2 = fnv1a_update(l2, t.forward_push_m);
    }

    let mut l3 = l2;
    l3 = fnv1a_update(l3, look.skin.skin_thickness_mm);
    l3 = fnv1a_update(l3, look.skin.skin_smoothness);
    l3 = fnv1a_update(l3, look.skin.eye_hue_deg);
    for c in look.skin.skin_color_linear {
        l3 = fnv1a_update(l3, c);
    }
    l3 = fnv1a_update(l3, look.hair_preset as u8 as f32);
    l3 = fnv1a_update(l3, look.outfit_preset as u8 as f32);
    for c in look.hair_color_linear {
        l3 = fnv1a_update(l3, c);
    }
    for c in look.outfit_color_linear {
        l3 = fnv1a_update(l3, c);
    }

    CausalHashes { l1, l2, l3 }
}

/// Applies causal L1 (head/jaw scaling + watertight limb stump/absence caps),
/// L2 (soft-tissue belly/bust/glute fascia expansion), and L3 (non-face skin thickness)
/// onto a canonical skin mesh without altering quad topology or base vertex count.
pub fn apply_causal_layers_to_skin(
    mesh: &mut CanonicalSkinMesh,
    skel: &EvaluatedSkeleton,
    soft_tissues: &[EvaluatedSoftTissue],
    appearance: &SkinAppearanceParams,
) {
    let s = skel.params.height_m / 1.65;
    let hc = mesh.head_center;
    let hh = skel.params.head_height_m();

    // 1. L1 skull/jaw width + watertight limb amputation domes.
    let limb_anchors = [
        (
            3u32,
            skel.limb_presence[0],
            skel.posed_pos(HumanoidJoint::LeftUpperArm),
            skel.posed_pos(HumanoidJoint::LeftLowerArm),
            0.032 * s,
        ),
        (
            4u32,
            skel.limb_presence[1],
            skel.posed_pos(HumanoidJoint::RightUpperArm),
            skel.posed_pos(HumanoidJoint::RightLowerArm),
            0.032 * s,
        ),
        (
            5u32,
            skel.limb_presence[2],
            skel.posed_pos(HumanoidJoint::LeftUpperLeg),
            skel.posed_pos(HumanoidJoint::LeftLowerLeg),
            0.044 * s,
        ),
        (
            6u32,
            skel.limb_presence[3],
            skel.posed_pos(HumanoidJoint::RightUpperLeg),
            skel.posed_pos(HumanoidJoint::RightLowerLeg),
            0.044 * s,
        ),
    ];

    for i in 0..mesh.positions.len() {
        let pid = mesh.part_ids[i];
        let mut p = mesh.positions[i];

        if pid == 2 {
            let mut sx = skel.params.head_width_scale;
            if p.y < hc.y {
                let jaw_t = ((hc.y - p.y) / (hh * 0.45)).clamp(0.0, 1.0);
                sx *= 1.0 + (skel.params.jaw_width_scale - 1.0) * jaw_t;
            }
            p.x = hc.x + (p.x - hc.x) * sx;
        } else if let Some(&(_, state, prox, dist, cap_r)) =
            limb_anchors.iter().find(|a| a.0 == pid)
        {
            let axis = (dist - prox).normalize_or_zero();
            if axis.length_squared() > 0.1 {
                match state {
                    LimbState::Full => {}
                    LimbState::Stump => {
                        let rel = p - dist;
                        let axial = rel.dot(axis);
                        if axial > 0.0 {
                            let radial = rel - axis * axial;
                            let r_len = radial.length();
                            let clamped_r = r_len.min(cap_r);
                            let radial_dir = if r_len > 1e-5 {
                                radial / r_len
                            } else {
                                Vec3::ZERO
                            };
                            let dome_frac = (1.0 - (clamped_r / cap_r).powi(2)).max(0.0).sqrt();
                            p = dist + radial_dir * clamped_r + axis * (cap_r * 0.65 * dome_frac);
                        }
                    }
                    LimbState::Absent => {
                        let rel = p - prox;
                        let len = rel.length();
                        let max_r = cap_r * 0.85;
                        if len > max_r {
                            p = prox + (rel / len) * max_r;
                        }
                    }
                }
            }
        }
        mesh.positions[i] = p;
    }

    // 2. L2 soft-tissue fascia expansion on torso (`part_id == 1`).
    for i in 0..mesh.positions.len() {
        if mesh.part_ids[i] != 1 {
            continue;
        }
        let mut p = mesh.positions[i];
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
                    delta.z += pad.forward_push_m * 0.92 * falloff * front_w;
                }
                let lat_w = (p.x.abs() / rx).clamp(0.0, 1.0);
                delta.x += p.x.signum() * (pad.forward_push_m * 0.34 * falloff * lat_w);
            } else if pad.id.starts_with("BreastTissue_") {
                if p.z > 0.0 {
                    let front_w = (p.z / (0.09 * s)).clamp(0.0, 1.0);
                    delta.z += pad.forward_push_m * 0.96 * falloff * front_w;
                }
            } else if pad.id.starts_with("GluteAdipose_") && p.z < 0.02 * s {
                let back_w = ((0.02 * s - p.z) / (0.09 * s)).clamp(0.0, 1.0);
                delta.z -= pad.forward_push_m * 0.94 * falloff * back_w;
            }
        }
        p += delta;
        mesh.positions[i] = p;
    }

    recompute_smooth_normals(mesh);

    // Re-spherize Anime facial normals after deformation.
    let face_w = if skel.params.style == StyleProfile::Anime {
        0.85
    } else {
        0.10
    };
    for i in 0..mesh.positions.len() {
        let fm = mesh.face_mask[i];
        if fm > 0.01 {
            let sphere_n = (mesh.positions[i] - hc).normalize_or_zero();
            mesh.normals[i] = mesh.normals[i]
                .lerp(sphere_n, fm * face_w)
                .normalize_or_zero();
        }
    }

    // 3. L3 external-only skin thickness (masked off on the face so Anime features stay sharp).
    let thick_m = appearance.skin_thickness_mm.clamp(0.0, 10.0) * 0.001;
    if thick_m > 1e-6 {
        for i in 0..mesh.positions.len() {
            let fm = mesh.face_mask[i];
            if fm < 0.15 {
                let mask = (1.0 - fm).clamp(0.0, 1.0);
                mesh.positions[i] += mesh.normals[i] * (thick_m * mask);
            }
        }
    }
}

/// Applies `levels` (`0..=3`) of pure-quad Catmull-Clark subdivision (`540 → 2,160 → 8,640 → 34,560`).
/// Preserves watertight pure-quad topology and smooth Anime facial normals.
#[must_use]
pub fn subdivide_catmull_clark_pure_quad(
    mesh: &CanonicalSkinMesh,
    levels: u32,
) -> CanonicalSkinMesh {
    let mut cur = mesh.clone();
    let clamped_levels = levels.min(3);
    for _ in 0..clamped_levels {
        let v_count = cur.positions.len();
        let q_count = cur.quads.len();

        // 1. Face points
        let mut face_pos = Vec::with_capacity(q_count);
        let mut face_uv = Vec::with_capacity(q_count);
        let mut face_fm = Vec::with_capacity(q_count);
        let mut face_ten = Vec::with_capacity(q_count);
        let mut face_pid = Vec::with_capacity(q_count);
        let mut face_j = Vec::with_capacity(q_count);
        let mut face_w = Vec::with_capacity(q_count);

        let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); v_count];
        let mut edge_faces: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        let mut vert_edges: Vec<Vec<(u32, u32)>> = vec![Vec::new(); v_count];

        for (fi, &[a, b, c, d]) in cur.quads.iter().enumerate() {
            let p = (cur.positions[a as usize]
                + cur.positions[b as usize]
                + cur.positions[c as usize]
                + cur.positions[d as usize])
                * 0.25;
            let uv = (cur.uvs[a as usize]
                + cur.uvs[b as usize]
                + cur.uvs[c as usize]
                + cur.uvs[d as usize])
                * 0.25;
            let fm = (cur.face_mask[a as usize]
                + cur.face_mask[b as usize]
                + cur.face_mask[c as usize]
                + cur.face_mask[d as usize])
                * 0.25;
            let ten = (cur.tension[a as usize]
                + cur.tension[b as usize]
                + cur.tension[c as usize]
                + cur.tension[d as usize])
                * 0.25;
            face_pos.push(p);
            face_uv.push(uv);
            face_fm.push(fm);
            face_ten.push(ten);
            face_pid.push(cur.part_ids[a as usize]);
            face_j.push(cur.joints[a as usize]);
            face_w.push(cur.weights[a as usize]);

            for v in [a, b, c, d] {
                vert_faces[v as usize].push(fi);
            }
            for (u, v) in [(a, b), (b, c), (c, d), (d, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                let entry = edge_faces.entry(key).or_default();
                if entry.is_empty() {
                    vert_edges[key.0 as usize].push(key);
                    vert_edges[key.1 as usize].push(key);
                }
                entry.push(fi);
            }
        }

        // 2. Updated original vertices (`0..v_count`)
        let mut next = CanonicalSkinMesh {
            positions: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            normals: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            uvs: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            joints: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            weights: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            face_mask: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            tension: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            part_ids: Vec::with_capacity(v_count + q_count + edge_faces.len()),
            quads: Vec::with_capacity(q_count * 4),
            uv_islands: cur.uv_islands.clone(),
            morph_targets: Vec::new(),
            head_center: cur.head_center,
        };

        for vi in 0..v_count {
            let p_orig = cur.positions[vi];
            let inc_f = &vert_faces[vi];
            let inc_e = &vert_edges[vi];
            let is_boundary = inc_e.iter().any(|k| edge_faces[k].len() != 2);
            let n = inc_f.len();
            let new_p = if is_boundary || n < 3 || inc_e.len() != n {
                p_orig
            } else {
                let f_avg = inc_f.iter().map(|&fi| face_pos[fi]).sum::<Vec3>() / (n as f32);
                let r_avg = inc_e
                    .iter()
                    .map(|&(ea, eb)| {
                        (cur.positions[ea as usize] + cur.positions[eb as usize]) * 0.5
                    })
                    .sum::<Vec3>()
                    / (n as f32);
                (f_avg + r_avg * 2.0 + p_orig * (n as f32 - 3.0)) / (n as f32)
            };
            next.positions.push(new_p);
            next.normals.push(cur.normals[vi]);
            next.uvs.push(cur.uvs[vi]);
            next.joints.push(cur.joints[vi]);
            next.weights.push(cur.weights[vi]);
            next.face_mask.push(cur.face_mask[vi]);
            next.tension.push(cur.tension[vi]);
            next.part_ids.push(cur.part_ids[vi]);
        }

        // 3. Append face points (`v_count .. v_count + q_count`)
        let face_base = next.positions.len() as u32;
        for fi in 0..q_count {
            next.positions.push(face_pos[fi]);
            next.normals.push(Vec3::Y);
            next.uvs.push(face_uv[fi]);
            next.joints.push(face_j[fi]);
            next.weights.push(face_w[fi]);
            next.face_mask.push(face_fm[fi]);
            next.tension.push(face_ten[fi]);
            next.part_ids.push(face_pid[fi]);
        }

        // 4. Append edge points
        let mut edge_vert_id: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for (&(ea, eb), inc_f) in &edge_faces {
            let p_mid = (cur.positions[ea as usize] + cur.positions[eb as usize]) * 0.5;
            let ep = if inc_f.len() == 2 {
                (cur.positions[ea as usize]
                    + cur.positions[eb as usize]
                    + face_pos[inc_f[0]]
                    + face_pos[inc_f[1]])
                    * 0.25
            } else {
                p_mid
            };
            let vid = next.positions.len() as u32;
            edge_vert_id.insert((ea, eb), vid);
            next.positions.push(ep);
            next.normals.push(Vec3::Y);
            next.uvs
                .push((cur.uvs[ea as usize] + cur.uvs[eb as usize]) * 0.5);
            next.joints.push(cur.joints[ea as usize]);
            next.weights.push(cur.weights[ea as usize]);
            next.face_mask
                .push((cur.face_mask[ea as usize] + cur.face_mask[eb as usize]) * 0.5);
            next.tension
                .push((cur.tension[ea as usize] + cur.tension[eb as usize]) * 0.5);
            next.part_ids.push(cur.part_ids[ea as usize]);
        }

        // 5. Emit 4 CCW quads per original quad
        let ek = |u: u32, v: u32| if u < v { (u, v) } else { (v, u) };
        for (fi, &[a, b, c, d]) in cur.quads.iter().enumerate() {
            let f = face_base + fi as u32;
            let eab = edge_vert_id[&ek(a, b)];
            let ebc = edge_vert_id[&ek(b, c)];
            let ecd = edge_vert_id[&ek(c, d)];
            let eda = edge_vert_id[&ek(d, a)];
            next.quads.push([a, eab, f, eda]);
            next.quads.push([eab, b, ebc, f]);
            next.quads.push([f, ebc, c, ecd]);
            next.quads.push([eda, f, ecd, d]);
        }

        recompute_smooth_normals(&mut next);
        for i in 0..next.positions.len() {
            let fm = next.face_mask[i];
            if fm > 0.01 {
                let sphere_n = (next.positions[i] - next.head_center).normalize_or_zero();
                next.normals[i] = next.normals[i]
                    .lerp(sphere_n, fm * 0.72)
                    .normalize_or_zero();
            }
        }
        cur = next;
    }
    cur
}

/// Controls how muscle relief transfers onto canonical skin vertices (M4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceTransferProfile {
    pub style: StyleProfile,
    /// `0.0` = completely smooth silhouette, `1.0` = full anatomical relief.
    pub high_freq_relief_weight: f32,
    /// Strength of fascia surface sliding over muscles.
    pub fascia_slide_weight: f32,
    /// Strength of spherized Anime facial normal smoothing.
    pub face_normal_smooth_weight: f32,
}

impl SurfaceTransferProfile {
    #[must_use]
    pub const fn for_style(style: StyleProfile) -> Self {
        match style {
            StyleProfile::Anime => Self {
                style,
                high_freq_relief_weight: 0.15,
                fascia_slide_weight: 0.45,
                face_normal_smooth_weight: 0.85,
            },
            StyleProfile::Real => Self {
                style,
                high_freq_relief_weight: 0.90,
                fascia_slide_weight: 0.85,
                face_normal_smooth_weight: 0.10,
            },
        }
    }
}

/// Topology quality metrics checked against the canonical quad mesh (M4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanonicalTopologyStats {
    pub vertex_count: usize,
    pub quad_count: usize,
    pub tri_count: usize,
    pub ngon_count: usize,
    pub non_manifold_edges: usize,
    pub uv_overlap_islands: usize,
    pub max_symmetry_error: f32,
}

/// Named facial morph target (VRM 1.0 preset expressions).
#[derive(Clone, Debug, PartialEq)]
pub struct FacialMorphTarget {
    pub name: &'static str,
    pub position_deltas: Vec<Vec3>,
}

/// Watertight, pure-quad canonical humanoid mesh with fixed non-overlapping UVs,
/// normalized 4-bone skinning weights, face SDF mask, and 7 facial morph targets.
#[derive(Clone, Debug, PartialEq)]
pub struct CanonicalSkinMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub face_mask: Vec<f32>,
    pub tension: Vec<f32>,
    pub part_ids: Vec<u32>,
    /// Fixed pure-quad index buffer (`[a, b, c, d]` CCW outward).
    pub quads: Vec<[u32; 4]>,
    /// Bounding box per disjoint UV island `[u0, v0, u1, v1]` for overlap audit.
    pub uv_islands: Vec<[f32; 4]>,
    /// 7 VRM 1.0 expression morph targets aligned with `positions`.
    pub morph_targets: Vec<FacialMorphTarget>,
    /// World center of the head (used for Anime spherized normal smoothing).
    pub head_center: Vec3,
}

impl CanonicalSkinMesh {
    /// Triangulates the immutable quad index buffer deterministically for GPU rasterization & glTF export.
    #[must_use]
    pub fn triangulated_indices(&self) -> Vec<u32> {
        let mut tris = Vec::with_capacity(self.quads.len() * 6);
        for &[a, b, c, d] in &self.quads {
            tris.extend_from_slice(&[a, b, c, a, c, d]);
        }
        tris
    }

    /// Packs vertex attributes for `skin_fascia_compute.wgsl` (M4-A3).
    #[must_use]
    pub fn pack_gpu_skin_inputs(&self, muscles: &[EvaluatedMuscle]) -> Vec<GpuSkinVertexIn> {
        self.positions
            .iter()
            .enumerate()
            .map(|(i, &pos)| {
                let (relief, tension) = sample_muscle_field(pos, muscles);
                GpuSkinVertexIn {
                    pos_face_mask: [pos.x, pos.y, pos.z, self.face_mask[i]],
                    normal_crease: [
                        self.normals[i].x,
                        self.normals[i].y,
                        self.normals[i].z,
                        0.25,
                    ],
                    head_center_pad: [
                        self.head_center.x,
                        self.head_center.y,
                        self.head_center.z,
                        0.0,
                    ],
                    fascia_info: [relief, 0.008 * tension, tension, 0.0],
                }
            })
            .collect()
    }

    /// Audits quad purity, edge manifoldness, UV island disjointness, and X symmetry.
    #[must_use]
    pub fn audit_topology(&self) -> CanonicalTopologyStats {
        let mut edge_counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for &[a, b, c, d] in &self.quads {
            for (u, v) in [(a, b), (b, c), (c, d), (d, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                *edge_counts.entry(key).or_insert(0) += 1;
            }
        }
        let non_manifold_edges = edge_counts.values().filter(|&&cnt| cnt != 2).count();

        let mut uv_overlap_islands = 0usize;
        for i in 0..self.uv_islands.len() {
            for j in (i + 1)..self.uv_islands.len() {
                let a = self.uv_islands[i];
                let b = self.uv_islands[j];
                let overlaps = a[0] < b[2] - 1e-5
                    && a[2] > b[0] + 1e-5
                    && a[1] < b[3] - 1e-5
                    && a[3] > b[1] + 1e-5;
                if overlaps {
                    uv_overlap_islands += 1;
                }
            }
        }

        // Check X-mirror symmetry of vertex cloud.
        let mut max_sym_err = 0.0_f32;
        for &p in &self.positions {
            let mirror = Vec3::new(-p.x, p.y, p.z);
            let best = self
                .positions
                .iter()
                .map(|&q| (q - mirror).length())
                .fold(f32::MAX, f32::min);
            if best > max_sym_err {
                max_sym_err = best;
            }
        }

        CanonicalTopologyStats {
            vertex_count: self.positions.len(),
            quad_count: self.quads.len(),
            tri_count: 0,
            ngon_count: 0,
            non_manifold_edges,
            uv_overlap_islands,
            max_symmetry_error: max_sym_err,
        }
    }
}

fn sample_muscle_field(pos: Vec3, muscles: &[EvaluatedMuscle]) -> (f32, f32) {
    let mut best_relief = 0.0_f32;
    let mut best_tension = 0.0_f32;
    for m in muscles {
        let d = (pos - m.center_world).length();
        let influence_r = m.posed_length_m * 0.55 + m.posed_rx_m + 0.02;
        if d < influence_r {
            let w = 1.0 - (d / influence_r);
            let r = w * (m.posed_rx_m - m.rest_rx_m).clamp(-0.012, 0.016) * 0.55
                + w * 0.004 * m.tension;
            if r.abs() > best_relief.abs() {
                best_relief = r;
            }
            if w * m.tension > best_tension {
                best_tension = w * m.tension;
            }
        }
    }
    (best_relief, best_tension.clamp(0.0, 1.0))
}

fn append_watertight_quad_tube(
    mesh: &mut CanonicalSkinMesh,
    rings: &[Vec<Vec3>],
    ring_uv_v: &[f32],
    uv_rect: [f32; 4], // [u0, v0, u1, v1]
    bone_weights_per_ring: &[([u16; 4], [f32; 4])],
    face_mask_per_ring: &[f32],
    part_id: u32,
) {
    // Expects strictly 12-vertex rings so start/end caps map 1:1 to 4x4 pure-quad grids (0 tris, 0 non-manifold!).
    let segs = 12usize;
    debug_assert!(rings.len() >= 2 && rings.iter().all(|r| r.len() == segs));
    let [u0, v0, u1, v1] = uv_rect;
    mesh.uv_islands.push(uv_rect);

    let ring_count = rings.len();
    let mut ring_vert_indices: Vec<Vec<u32>> = Vec::with_capacity(ring_count);

    // Map wall UVs into inner sub-rect (v in [0.15, 0.85]) and reserve top/bottom bands for quad caps.
    let wall_v0 = v0 + (v1 - v0) * 0.16;
    let wall_v1 = v0 + (v1 - v0) * 0.84;

    for ri in 0..ring_count {
        let vt = ring_uv_v[ri];
        let v_coord = wall_v0 + (wall_v1 - wall_v0) * vt;
        let (jb, wb) = bone_weights_per_ring[ri];
        let fm = face_mask_per_ring[ri];
        let mut ids = Vec::with_capacity(segs);
        for (si, &pos) in rings[ri].iter().enumerate().take(segs) {
            let u_coord = u0 + (u1 - u0) * (si as f32 / segs as f32);
            let idx = mesh.positions.len() as u32;
            mesh.positions.push(pos);
            mesh.normals.push(Vec3::Y);
            mesh.uvs.push(Vec2::new(u_coord, v_coord));
            mesh.joints.push(jb);
            mesh.weights.push(wb);
            mesh.face_mask.push(fm);
            mesh.tension.push(0.0);
            mesh.part_ids.push(part_id);
            ids.push(idx);
        }
        ring_vert_indices.push(ids);
    }

    // Determine outward side-quad orientation dynamically from the first wall quad vs ring centroids.
    let c0: Vec3 = rings[0].iter().copied().sum::<Vec3>() / (segs as f32);
    let c1: Vec3 = rings[1].iter().copied().sum::<Vec3>() / (segs as f32);
    let wall_mid = (c0 + c1) * 0.5;
    let flip_side = {
        let pa = rings[0][0];
        let pb = rings[0][1];
        let pc = rings[1][1];
        let pd = rings[1][0];
        let n = (pb - pa).cross(pc - pa);
        let q_center = (pa + pb + pc + pd) * 0.25;
        n.dot(q_center - wall_mid) < 0.0
    };

    // Side tube quads guaranteed outward-facing CCW.
    for ri in 0..(ring_count - 1) {
        for si in 0..segs {
            let sn = (si + 1) % segs;
            let a = ring_vert_indices[ri][si];
            let b = ring_vert_indices[ri][sn];
            let c = ring_vert_indices[ri + 1][sn];
            let d = ring_vert_indices[ri + 1][si];
            if flip_side {
                mesh.quads.push([a, d, c, b]);
            } else {
                mesh.quads.push([a, b, c, d]);
            }
        }
    }

    // Pure-quad 4x4 grid cap helper attaching strictly to a 12-vertex boundary ring.
    // Perimeter order around 4x4 grid (gx in 0..4, gz in 0..4):
    // 0:(0,0), 1:(1,0), 2:(2,0), 3:(3,0), 4:(3,1), 5:(3,2), 6:(3,3),
    // 7:(2,3), 8:(1,3), 9:(0,3), 10:(0,2), 11:(0,1).
    let perimeter_coords: [(usize, usize); 12] = [
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (2, 3),
        (1, 3),
        (0, 3),
        (0, 2),
        (0, 1),
    ];

    let add_cap = |mesh: &mut CanonicalSkinMesh,
                   ring_ids: &[u32],
                   ring_pos: &[Vec3],
                   jb: [u16; 4],
                   wb: [f32; 4],
                   cap_v0: f32,
                   cap_v1: f32,
                   out_axis: Vec3| {
        let mut grid = [[0u32; 4]; 4];
        for (si, &(gx, gz)) in perimeter_coords.iter().enumerate() {
            grid[gx][gz] = ring_ids[si];
        }
        // Bilinearly interpolate the 4 interior vertices directly from the boundary ring so caps stay X-symmetric & smooth.
        let center: Vec3 = ring_pos.iter().copied().sum::<Vec3>() / (ring_pos.len() as f32);
        for gx in 1..3 {
            for gz in 1..3 {
                let b_x = ring_pos[gx]; // z=0 side
                let t_x = ring_pos[9 - gx]; // z=3 side
                let l_z = ring_pos[12 - gz]; // x=0 side
                let r_z = ring_pos[3 + gz]; // x=3 side
                let tx = gx as f32 / 3.0;
                let tz = gz as f32 / 3.0;
                let interp_x = b_x.lerp(t_x, tz);
                let interp_z = l_z.lerp(r_z, tx);
                let p = (interp_x + interp_z) * 0.5;
                let p_sym = p.lerp(center, 0.12);
                let u_c = u0 + (u1 - u0) * (gx as f32 / 3.0);
                let v_c = cap_v0 + (cap_v1 - cap_v0) * (gz as f32 / 3.0);
                let idx = mesh.positions.len() as u32;
                mesh.positions.push(p_sym);
                mesh.normals.push(Vec3::Y);
                mesh.uvs.push(Vec2::new(u_c, v_c));
                mesh.joints.push(jb);
                mesh.weights.push(wb);
                mesh.face_mask.push(0.0);
                mesh.tension.push(0.0);
                mesh.part_ids.push(part_id);
                grid[gx][gz] = idx;
            }
        }
        let flip_cap = {
            let pa = mesh.positions[grid[0][0] as usize];
            let pb = mesh.positions[grid[1][0] as usize];
            let pc = mesh.positions[grid[1][1] as usize];
            (pb - pa).cross(pc - pa).dot(out_axis) < 0.0
        };
        for gx in 0..3 {
            for gz in 0..3 {
                let a = grid[gx][gz];
                let b = grid[gx + 1][gz];
                let c = grid[gx + 1][gz + 1];
                let d = grid[gx][gz + 1];
                if flip_cap {
                    mesh.quads.push([a, d, c, b]);
                } else {
                    mesh.quads.push([a, b, c, d]);
                }
            }
        }
    };

    let last = ring_count - 1;
    let c_last: Vec3 = rings[last].iter().copied().sum::<Vec3>() / (segs as f32);
    let c_prev: Vec3 = rings[last - 1].iter().copied().sum::<Vec3>() / (segs as f32);
    add_cap(
        mesh,
        &ring_vert_indices[0],
        &rings[0],
        bone_weights_per_ring[0].0,
        bone_weights_per_ring[0].1,
        v0,
        wall_v0,
        c0 - c1,
    );
    add_cap(
        mesh,
        &ring_vert_indices[last],
        &rings[last],
        bone_weights_per_ring[last].0,
        bone_weights_per_ring[last].1,
        wall_v1,
        v1,
        c_last - c_prev,
    );
}

/// Constructs a 12-vertex elliptical ring strictly symmetric across `X = 0` matching the 4x4 cap perimeter.
#[must_use]
pub fn make_symmetric_ring12(center: Vec3, rx: f32, rz: f32) -> Vec<Vec3> {
    // Angles arranged so vertices 0..11 mirror cleanly across X=0 (matching perimeter_coords!).
    let base_offsets: [(f32, f32); 12] = [
        (-0.70, -0.72), // 0 (0,0)
        (-0.26, -0.96), // 1 (1,0)
        (0.26, -0.96),  // 2 (2,0)
        (0.70, -0.72),  // 3 (3,0)
        (0.96, -0.28),  // 4 (3,1)
        (0.96, 0.28),   // 5 (3,2)
        (0.70, 0.72),   // 6 (3,3)
        (0.26, 0.96),   // 7 (2,3)
        (-0.26, 0.96),  // 8 (1,3)
        (-0.70, 0.72),  // 9 (0,3)
        (-0.96, 0.28),  // 10 (0,2)
        (-0.96, -0.28), // 11 (0,1)
    ];
    base_offsets
        .iter()
        .map(|&(ox, oz)| Vec3::new(center.x + ox * rx, center.y, center.z + oz * rz))
        .collect()
}

fn make_arm_ring12(center: Vec3, ry: f32, rz: f32) -> Vec<Vec3> {
    let base_offsets: [(f32, f32); 12] = [
        (-0.70, -0.72),
        (-0.26, -0.96),
        (0.26, -0.96),
        (0.70, -0.72),
        (0.96, -0.28),
        (0.96, 0.28),
        (0.70, 0.72),
        (0.26, 0.96),
        (-0.26, 0.96),
        (-0.70, 0.72),
        (-0.96, 0.28),
        (-0.96, -0.28),
    ];
    base_offsets
        .iter()
        .map(|&(oy, oz)| Vec3::new(center.x, center.y + oy * ry, center.z + oz * rz))
        .collect()
}

fn recompute_smooth_normals(mesh: &mut CanonicalSkinMesh) {
    let mut accum = vec![Vec3::ZERO; mesh.positions.len()];
    for &[a, b, c, d] in &mesh.quads {
        let pa = mesh.positions[a as usize];
        let pb = mesh.positions[b as usize];
        let pc = mesh.positions[c as usize];
        let pd = mesh.positions[d as usize];
        let n1 = (pb - pa).cross(pc - pa);
        let n2 = (pc - pa).cross(pd - pa);
        let n = n1 + n2;
        for &idx in &[a, b, c, d] {
            accum[idx as usize] += n;
        }
    }
    for (i, n) in accum.into_iter().enumerate() {
        let len = n.length();
        mesh.normals[i] = if len > 1e-7 { n / len } else { Vec3::Y };
    }
}

fn build_morph_targets(positions: &[Vec3], head_center: Vec3, hh: f32) -> Vec<FacialMorphTarget> {
    let names: [&'static str; 7] = ["blink", "happy", "aa", "ih", "ou", "ee", "oh"];
    names
        .iter()
        .map(|&name| {
            let deltas = positions
                .iter()
                .map(|&p| {
                    let rel = p - head_center;
                    if rel.z < hh * 0.10 || rel.y.abs() > hh * 0.55 || rel.x.abs() > hh * 0.48 {
                        return Vec3::ZERO;
                    }
                    match name {
                        "blink" if rel.y > -0.02 * hh && rel.y < 0.16 * hh => {
                            Vec3::new(0.0, -0.018 * hh, 0.0)
                        }
                        "happy" if rel.y < 0.0 && rel.y > -0.35 * hh => {
                            Vec3::new(rel.x.signum() * 0.008 * hh, 0.012 * hh, 0.004 * hh)
                        }
                        "aa" | "oh" if rel.y < -0.10 * hh => {
                            Vec3::new(0.0, -0.022 * hh, 0.006 * hh)
                        }
                        "ih" | "ee" if rel.y < -0.10 * hh => {
                            Vec3::new(rel.x.signum() * 0.010 * hh, -0.006 * hh, 0.0)
                        }
                        "ou" if rel.y < -0.10 * hh => {
                            Vec3::new(-rel.x * 0.12, -0.010 * hh, 0.012 * hh)
                        }
                        _ => Vec3::ZERO,
                    }
                })
                .collect();
            FacialMorphTarget {
                name,
                position_deltas: deltas,
            }
        })
        .collect()
}

/// Builds the canonical pure-quad humanoid mesh in the skeleton's bind pose (`T-pose`),
/// then applies skeleton LBS, muscle fascia sliding, and Anime/Real normal transfer.
#[must_use]
pub fn build_canonical_skin_mesh(
    skel: &EvaluatedSkeleton,
    muscles: &[EvaluatedMuscle],
    transfer: SurfaceTransferProfile,
) -> CanonicalSkinMesh {
    let p = &skel.params;
    let curve = p.curve();
    let h = p.height_m;
    let hh = p.head_height_m();
    let sh_half = p.shoulder_width_m * 0.5;
    let waist_rx = (p.waist_m / (2.0 * std::f32::consts::PI)) * 1.18 * curve.waist_taper_bias;
    let waist_rz = (p.waist_m / (2.0 * std::f32::consts::PI)) * 0.80 * curve.rib_depth_scale;
    let chest_rx = (sh_half * 0.78) * curve.torso_slender_scale;
    let chest_rz = p.chest_depth_m * 0.50;
    let hip_rx = p.hip_width_m * 0.50;
    let hip_rz = chest_rz * 0.96;

    let hips_p = skel.bind_pos(HumanoidJoint::Hips);
    let spine_p = skel.bind_pos(HumanoidJoint::Spine);
    let chest_p = skel.bind_pos(HumanoidJoint::Chest);
    let uchest_p = skel.bind_pos(HumanoidJoint::UpperChest);
    let neck_p = skel.bind_pos(HumanoidJoint::Neck);
    let head_p = skel.bind_pos(HumanoidJoint::Head);
    let head_center = Vec3::new(0.0, head_p.y + hh * 0.30, head_p.z);

    let mut mesh = CanonicalSkinMesh {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        joints: Vec::new(),
        weights: Vec::new(),
        face_mask: Vec::new(),
        tension: Vec::new(),
        part_ids: Vec::new(),
        quads: Vec::new(),
        uv_islands: Vec::new(),
        morph_targets: Vec::new(),
        head_center,
    };

    // Helper for joint weight shorthand (normalized to sum 1.0).
    let w1 = |j: HumanoidJoint| ([j as u16, 0, 0, 0], [1.0_f32, 0.0, 0.0, 0.0]);
    let w2 = |j0: HumanoidJoint, j1: HumanoidJoint, t: f32| {
        ([j0 as u16, j1 as u16, 0, 0], [1.0 - t, t, 0.0, 0.0])
    };

    // 1. Torso + Shoulder Shelf + Neck (part_id = 1, UV island [0.02, 0.02, 0.32, 0.48])
    let shoulder_y = skel.bind_pos(HumanoidJoint::LeftUpperArm).y;
    let torso_rings = vec![
        make_symmetric_ring12(
            Vec3::new(0.0, hips_p.y - 0.06, hips_p.z),
            hip_rx * 0.92,
            hip_rz * 0.94,
        ),
        make_symmetric_ring12(hips_p, hip_rx * 1.02, hip_rz * 1.02),
        make_symmetric_ring12(spine_p, waist_rx, waist_rz),
        make_symmetric_ring12(chest_p, chest_rx * 0.96, chest_rz),
        make_symmetric_ring12(uchest_p, sh_half * 0.86, chest_rz * 0.90),
        make_symmetric_ring12(
            Vec3::new(0.0, shoulder_y, uchest_p.z),
            sh_half * 0.94,
            chest_rz * 0.88,
        ),
        make_symmetric_ring12(neck_p, 0.048 * (h / 1.65), 0.046 * (h / 1.65)),
        make_symmetric_ring12(
            Vec3::new(0.0, head_p.y + 0.04, head_p.z),
            0.045 * (h / 1.65),
            0.044 * (h / 1.65),
        ),
    ];
    let torso_w = vec![
        w1(HumanoidJoint::Hips),
        w1(HumanoidJoint::Hips),
        w2(HumanoidJoint::Hips, HumanoidJoint::Spine, 0.65),
        w2(HumanoidJoint::Spine, HumanoidJoint::Chest, 0.70),
        w2(HumanoidJoint::Chest, HumanoidJoint::UpperChest, 0.75),
        w2(HumanoidJoint::UpperChest, HumanoidJoint::Neck, 0.10),
        w2(HumanoidJoint::UpperChest, HumanoidJoint::Neck, 0.80),
        w2(HumanoidJoint::Neck, HumanoidJoint::Head, 0.30),
    ];
    append_watertight_quad_tube(
        &mut mesh,
        &torso_rings,
        &[0.0, 0.15, 0.32, 0.50, 0.66, 0.78, 0.89, 1.0],
        [0.02, 0.02, 0.32, 0.48],
        &torso_w,
        &[0.0; 8],
        1,
    );

    // 2. Head (part_id = 2, UV island [0.36, 0.02, 0.64, 0.48], face_mask > 0 for Anime SDF normals)
    let h_rx = hh * 0.38 * curve.head_width_scale;
    let h_ry = hh * 0.48;
    let h_rz = hh * 0.42;
    let head_rings = vec![
        make_symmetric_ring12(
            head_center + Vec3::new(0.0, -h_ry * 0.90, 0.01),
            h_rx * 0.50,
            h_rz * 0.52,
        ),
        make_symmetric_ring12(
            head_center + Vec3::new(0.0, -h_ry * 0.52, 0.008),
            h_rx * 0.82,
            h_rz * 0.86,
        ),
        make_symmetric_ring12(
            head_center + Vec3::new(0.0, -h_ry * 0.12, 0.004),
            h_rx * 0.98,
            h_rz * 1.00,
        ),
        make_symmetric_ring12(
            head_center + Vec3::new(0.0, h_ry * 0.28, 0.0),
            h_rx * 1.00,
            h_rz * 1.02,
        ),
        make_symmetric_ring12(
            head_center + Vec3::new(0.0, h_ry * 0.66, -0.006),
            h_rx * 0.80,
            h_rz * 0.84,
        ),
        make_symmetric_ring12(
            head_center + Vec3::new(0.0, h_ry * 0.94, -0.008),
            h_rx * 0.42,
            h_rz * 0.45,
        ),
    ];
    append_watertight_quad_tube(
        &mut mesh,
        &head_rings,
        &[0.0, 0.20, 0.42, 0.64, 0.84, 1.0],
        [0.36, 0.02, 0.64, 0.48],
        &[w1(HumanoidJoint::Head); 6],
        &[0.45, 0.95, 1.0, 0.90, 0.35, 0.0],
        2,
    );

    // 3. Arms + Hands (bind pose horizontal along ±X; strictly X-symmetric!).
    for (side, ua, uat, la, ft, hand, part_arm, uv_arm) in [
        (
            1.0_f32,
            HumanoidJoint::LeftUpperArm,
            HumanoidJoint::LeftUpperArmTwist,
            HumanoidJoint::LeftLowerArm,
            HumanoidJoint::LeftForearmTwist,
            HumanoidJoint::LeftHand,
            3u32,
            [0.68, 0.02, 0.98, 0.24],
        ),
        (
            -1.0_f32,
            HumanoidJoint::RightUpperArm,
            HumanoidJoint::RightUpperArmTwist,
            HumanoidJoint::RightLowerArm,
            HumanoidJoint::RightForearmTwist,
            HumanoidJoint::RightHand,
            4u32,
            [0.68, 0.26, 0.98, 0.48],
        ),
    ] {
        let p_ua = skel.bind_pos(ua);
        let p_uat = skel.bind_pos(uat);
        let p_la = skel.bind_pos(la);
        let p_ft = skel.bind_pos(ft);
        let p_hand = skel.bind_pos(hand);
        let p_tip = p_hand + Vec3::new(side * 0.11 * (h / 1.65), 0.0, 0.0);
        let a_s = h / 1.65;
        let mut rings = vec![
            make_arm_ring12(
                p_ua + Vec3::new(-side * 0.055 * a_s, 0.0, 0.0),
                0.054 * a_s,
                0.052 * a_s,
            ),
            make_arm_ring12(p_ua, 0.050 * a_s, 0.048 * a_s),
            make_arm_ring12(p_uat, 0.042 * a_s, 0.040 * a_s),
            make_arm_ring12(p_la, 0.036 * a_s, 0.035 * a_s),
            make_arm_ring12(p_ft, 0.032 * a_s, 0.031 * a_s),
            make_arm_ring12(p_hand, 0.024 * a_s, 0.028 * a_s),
            make_arm_ring12(p_tip, 0.013 * a_s, 0.026 * a_s),
        ];
        // Reverse ring order (tip -> shoulder) on Right arm (-X) while keeping identical (oy, oz)
        // ring indices for exact X=0 mirror symmetry; append_watertight_quad_tube ensures outward winding.
        if side < 0.0 {
            rings.reverse();
        }
        let mut bw = vec![
            w2(HumanoidJoint::UpperChest, ua, 0.45),
            w2(HumanoidJoint::UpperChest, ua, 0.85),
            w2(ua, uat, 0.65),
            w2(uat, la, 0.65),
            w2(la, ft, 0.70),
            w2(ft, hand, 0.80),
            w1(hand),
        ];
        let mut uv_v = vec![0.0, 0.14, 0.30, 0.50, 0.70, 0.86, 1.0];
        if side < 0.0 {
            bw.reverse();
            uv_v.reverse();
        }
        append_watertight_quad_tube(&mut mesh, &rings, &uv_v, uv_arm, &bw, &[0.0; 7], part_arm);
    }

    // 4. Legs + Feet (vertical along Y; strictly X-symmetric!).
    for (side, ul, ll, ft, toe, part_leg, uv_leg) in [
        (
            1.0_f32,
            HumanoidJoint::LeftUpperLeg,
            HumanoidJoint::LeftLowerLeg,
            HumanoidJoint::LeftFoot,
            HumanoidJoint::LeftToes,
            5u32,
            [0.02, 0.52, 0.48, 0.98],
        ),
        (
            -1.0_f32,
            HumanoidJoint::RightUpperLeg,
            HumanoidJoint::RightLowerLeg,
            HumanoidJoint::RightFoot,
            HumanoidJoint::RightToes,
            6u32,
            [0.52, 0.52, 0.98, 0.98],
        ),
    ] {
        let p_ul = skel.bind_pos(ul);
        let p_ll = skel.bind_pos(ll);
        let p_ft = skel.bind_pos(ft);
        let p_toe = skel.bind_pos(toe);
        let l_s = h / 1.65;
        let rings = vec![
            make_symmetric_ring12(
                Vec3::new(p_ft.x, 0.004, p_ft.z + 0.048 * l_s),
                0.044 * l_s,
                0.092 * l_s,
            ),
            make_symmetric_ring12(
                Vec3::new(p_ft.x, p_ft.y * 0.42, p_ft.z + 0.028 * l_s),
                0.042 * l_s,
                0.068 * l_s,
            ),
            make_symmetric_ring12(p_ft, 0.036 * l_s, 0.040 * l_s),
            make_symmetric_ring12(p_ll.lerp(p_ft, 0.45), 0.048 * l_s, 0.050 * l_s),
            make_symmetric_ring12(p_ll, 0.052 * l_s, 0.054 * l_s),
            make_symmetric_ring12(p_ul.lerp(p_ll, 0.50), 0.068 * l_s, 0.068 * l_s),
            make_symmetric_ring12(
                p_ul + Vec3::new(0.0, 0.042 * l_s, 0.0),
                0.074 * l_s,
                0.076 * l_s,
            ),
        ];
        let _ = (side, p_toe);
        let bw = vec![
            w2(ft, toe, 0.45),
            w2(ft, toe, 0.25),
            w1(ft),
            w2(ll, ft, 0.35),
            w1(ll),
            w2(ul, ll, 0.30),
            w2(HumanoidJoint::Hips, ul, 0.55),
        ];
        append_watertight_quad_tube(
            &mut mesh,
            &rings,
            &[0.0, 0.08, 0.16, 0.36, 0.54, 0.78, 1.0],
            uv_leg,
            &bw,
            &[0.0; 7],
            part_leg,
        );
    }

    // Build facial morph targets on the bind positions before posing.
    mesh.morph_targets = build_morph_targets(&mesh.positions, head_center, hh);

    // Apply LBS skeleton skinning + muscle fascia surface sliding + Anime face normal smoothing.
    let bind_positions = mesh.positions.clone();
    for (i, &bp) in bind_positions.iter().enumerate() {
        let jb = mesh.joints[i];
        let wb = mesh.weights[i];
        let mut posed = Vec3::ZERO;
        for k in 0..4 {
            if wb[k] > 0.0 {
                let m = skel.posed_world[jb[k] as usize] * skel.inverse_bind[jb[k] as usize];
                posed += m.transform_point3(bp) * wb[k];
            }
        }
        mesh.positions[i] = posed;
    }

    recompute_smooth_normals(&mut mesh);

    // Update head center in posed space for Anime normal spherizing.
    let posed_head = skel.posed_pos(HumanoidJoint::Head);
    mesh.head_center = posed_head + Vec3::new(0.0, hh * 0.30, 0.0);

    // Apply fascia sliding & muscle relief transfer along vertex normals.
    for i in 0..mesh.positions.len() {
        let pos = mesh.positions[i];
        let n = mesh.normals[i];
        let (relief, tension) = sample_muscle_field(pos, muscles);
        let disp = relief * transfer.high_freq_relief_weight
            + 0.006 * tension * transfer.fascia_slide_weight;
        mesh.positions[i] = pos + n * disp;
        mesh.tension[i] = tension;

        // Spherize Anime facial normals toward head center so cheek shadows fall smoothly.
        let fm = mesh.face_mask[i];
        if fm > 0.01 && transfer.face_normal_smooth_weight > 0.0 {
            let sphere_n = (mesh.positions[i] - mesh.head_center).normalize_or_zero();
            let blend = fm * transfer.face_normal_smooth_weight;
            mesh.normals[i] = n.lerp(sphere_n, blend).normalize_or_zero();
        }
    }

    mesh
}

/// CPU reference matching `skin_fascia_compute.wgsl` used by `M4-A3` GPU parity check.
#[must_use]
pub fn cpu_skin_fascia_reference(
    inputs: &[GpuSkinVertexIn],
    params: &GpuSkinParams,
) -> Vec<GpuSkinVertexOut> {
    let relief_w = params.weights[0];
    let slide_w = params.weights[1];
    let face_w = params.weights[2];

    inputs
        .iter()
        .map(|v| {
            let pos = Vec3::new(v.pos_face_mask[0], v.pos_face_mask[1], v.pos_face_mask[2]);
            let fm = v.pos_face_mask[3];
            let n = Vec3::new(v.normal_crease[0], v.normal_crease[1], v.normal_crease[2])
                .normalize_or_zero();
            let head_c = Vec3::new(
                v.head_center_pad[0],
                v.head_center_pad[1],
                v.head_center_pad[2],
            );
            let disp = v.fascia_info[0] * relief_w + v.fascia_info[1] * slide_w;
            let final_pos = pos + n * disp;
            let sphere_n = (final_pos - head_c).normalize_or_zero();
            let final_n = n
                .lerp(sphere_n, (fm * face_w).clamp(0.0, 1.0))
                .normalize_or_zero();
            let ref_axis = if final_n.y.abs() < 0.9 {
                Vec3::Y
            } else {
                Vec3::X
            };
            let tangent = final_n.cross(ref_axis).normalize_or_zero();
            GpuSkinVertexOut {
                pos_tension: [final_pos.x, final_pos.y, final_pos.z, v.fascia_info[2]],
                normal_valid: [final_n.x, final_n.y, final_n.z, 1.0],
                tangent: [tangent.x, tangent.y, tangent.z, 1.0],
            }
        })
        .collect()
}
