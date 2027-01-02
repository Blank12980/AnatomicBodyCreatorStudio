use std::collections::{HashSet, VecDeque};

use studio_math::Vec3;
use studio_schema::{
    FaceAnatomyParams, FaceArchetypePreset, FaceDetailParams, FacialExpressionPreset,
    FrecklePattern, MolePreset,
};

use crate::blender_asset::{
    CausalDeformParams, CharacterLandmarks, SculptedBone, SculptedSubmesh, SubmeshLayer,
};

/// Connected-component classification for `Expression ink` (`mat_id == 10` / `15`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InkPartKind {
    #[default]
    Other,
    BrowL,
    BrowR,
    UpperLashL,
    UpperLashR,
    LowerLashL,
    LowerLashR,
    Mouth,
}

/// Rest-space facial anatomical landmarks extracted directly from the loaded sculpted asset
/// in engine coordinates (`+X` character-left, `+Y` up, `+Z` forward).
#[derive(Clone, Copy, Debug)]
pub struct FaceLandmarks {
    pub nasion: Vec3,
    pub nose_tip: Vec3,
    pub nostril_x: f32,
    pub nostril_y: f32,
    pub nostril_z: f32,
    pub nose_base_y: f32,
    pub eye_l: Vec3,
    pub eye_r: Vec3,
    pub eye_radius: f32,
    pub brow_y: f32,
    pub brow_inner_x: f32,
    pub brow_outer_x: f32,
    pub mouth_y: f32,
    pub mouth_half_w: f32,
    pub mouth_z: f32,
    pub upper_lip_y: f32,
    pub lower_lip_y: f32,
    pub chin_tip: Vec3,
    pub ear_center_l: Vec3,
    pub ear_tip_l: Vec3,
    pub forehead_y: f32,
}

/// Dynamic UV landmark anchors sampled from exterior front-face `Body_Canonical` vertices
/// (`uv.x ∈ [0.76, 0.98]`, `uv.y ∈ [0.35, 0.62]`) so shader features align across both genders.
#[derive(Clone, Copy, Debug)]
pub struct FaceUvAnchors {
    pub uv_sym_v: f32,
    pub uv_nose_tip_u: f32,
    pub uv_eye_u: f32,
    pub uv_eye_dv: f32,
    pub uv_mouth_u: f32,
    pub uv_chin_u: f32,
    pub uv_forehead_u: f32,
}

impl Default for FaceUvAnchors {
    fn default() -> Self {
        Self {
            uv_sym_v: 0.4832,
            uv_nose_tip_u: 0.8746,
            uv_eye_u: 0.8345,
            uv_eye_dv: 0.0322,
            uv_mouth_u: 0.908,
            uv_chin_u: 0.935,
            uv_forehead_u: 0.806,
        }
    }
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn gauss1(d: f32, r: f32) -> f32 {
    let n = d / r.max(1e-4);
    (-(n * n)).exp()
}

#[inline]
fn gauss2(dx: f32, dy: f32, rx: f32, ry: f32) -> f32 {
    let nx = dx / rx.max(1e-4);
    let ny = dy / ry.max(1e-4);
    (-(nx * nx + ny * ny)).exp()
}

/// Computes the emotion-driven cheek blush contribution used cleanly by the pixel shader.
#[must_use]
pub fn evaluate_expression_blush(preset: FacialExpressionPreset, intensity: f32) -> f32 {
    let k = intensity.clamp(0.0, 1.0);
    let base = match preset {
        FacialExpressionPreset::Happy => 0.32,
        FacialExpressionPreset::Shy => 0.85,
        FacialExpressionPreset::Wink => 0.42,
        _ => 0.0,
    };
    (base * k).clamp(0.0, 1.0)
}

/// Extracts exact `FaceLandmarks` and `FaceUvAnchors` from the loaded sculpted asset meshes.
#[must_use]
pub fn extract_face_landmarks_and_uvs(
    bones: &[SculptedBone],
    submeshes: &[SculptedSubmesh],
    base_lm: &CharacterLandmarks,
) -> (FaceLandmarks, FaceUvAnchors) {
    let eye_l_bone = base_lm.eye_l;
    let eye_r_bone = base_lm.eye_r;
    let brow_y = base_lm.brow_y;
    let mouth_y = base_lm.mouth_y;
    let mouth_half_w = base_lm.mouth_half_w;
    let mouth_z = base_lm.mouth_z;
    let eye_y = eye_l_bone.y;

    // Eyeball sphere radius from L3Eyes vertices (fallback 0.0241 F / 0.0228 M)
    let mut eye_radius = 0.0_f32;
    for sm in submeshes {
        if sm.layer == SubmeshLayer::L3Eyes && sm.material_id == 9 {
            for v in &sm.vertices {
                let c = if v.pos.x >= 0.0 {
                    eye_l_bone
                } else {
                    eye_r_bone
                };
                let r = (v.pos - c).length();
                if r > 0.015 && r < 0.032 {
                    eye_radius = eye_radius.max(r);
                }
            }
        }
    }
    if eye_radius < 0.015 {
        eye_radius = 0.0241;
    }

    // Brow inner/outer X bounds from Expression ink mat_id == 10 above upper lash threshold
    let mut brow_inner_x = f32::MAX;
    let mut brow_outer_x = 0.0_f32;
    for sm in submeshes {
        if sm.layer == SubmeshLayer::L3FaceDetail && sm.material_id == 10 {
            let thresh = eye_y + 0.013;
            for v in &sm.vertices {
                if v.pos.y > thresh {
                    let ax = v.pos.x.abs();
                    brow_inner_x = brow_inner_x.min(ax);
                    brow_outer_x = brow_outer_x.max(ax);
                }
            }
        }
    }
    if brow_inner_x >= brow_outer_x {
        brow_inner_x = 0.014;
        brow_outer_x = 0.057;
    }

    let head_base_y = bones
        .iter()
        .find(|b| b.name == "Head")
        .map_or(1.480, |b| b.head_rest.y);

    let mut nose_tip = Vec3::new(0.0, eye_y - 0.034, 0.098);
    let mut best_nt_z = f32::MIN;
    let mut nasion = Vec3::new(0.0, eye_y + 0.008, 0.092);
    let mut best_ns_z = f32::MIN;
    let mut chin_tip = Vec3::new(0.0, head_base_y - 0.019, 0.088);
    let mut best_ch_y = f32::MAX;
    let mut ear_sum = Vec3::ZERO;
    let mut ear_count = 0usize;
    let mut ear_tip_l = Vec3::new(0.088, eye_y + 0.003, -0.014);
    let mut best_ear_score = f32::MIN;

    let body_sm = submeshes
        .iter()
        .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7);

    if let Some(body) = body_sm {
        for v in &body.vertices {
            let p = v.pos;
            if p.y < head_base_y - 0.045 {
                continue;
            }
            let ax = p.x.abs();
            if ax < 0.010
                && p.y > eye_y - 0.048
                && p.y < eye_y + 0.004
                && p.z > 0.06
                && p.z > best_nt_z
            {
                best_nt_z = p.z;
                nose_tip = p;
            }
            if ax < 0.008
                && p.y > eye_y - 0.006
                && p.y < eye_y + 0.014
                && p.z > 0.06
                && p.z > best_ns_z
            {
                best_ns_z = p.z;
                nasion = p;
            }
            if ax < 0.012
                && p.y > head_base_y - 0.040
                && p.y < eye_y - 0.075
                && p.z > 0.05
                && p.y < best_ch_y
            {
                best_ch_y = p.y;
                chin_tip = p;
            }
            if p.x > 0.0845
                && p.y > eye_y - 0.044
                && p.y < eye_y + 0.0085
                && p.z > -0.031
                && p.z < 0.006
            {
                ear_sum += p;
                ear_count += 1;
                let score = p.y * 1.4 - p.z * 0.5 + p.x * 0.8;
                if score > best_ear_score {
                    best_ear_score = score;
                    ear_tip_l = p;
                }
            }
        }
    }

    let ear_center_l = if ear_count > 0 {
        ear_sum / (ear_count as f32)
    } else {
        Vec3::new(0.087, eye_y - 0.014, -0.016)
    };

    let lm = FaceLandmarks {
        nasion,
        nose_tip,
        nostril_x: 0.0135,
        nostril_y: nose_tip.y - 0.001,
        nostril_z: nose_tip.z - 0.006,
        nose_base_y: nose_tip.y - 0.009,
        eye_l: eye_l_bone,
        eye_r: eye_r_bone,
        eye_radius,
        brow_y,
        brow_inner_x,
        brow_outer_x,
        mouth_y,
        mouth_half_w,
        mouth_z,
        upper_lip_y: mouth_y + 0.0052,
        lower_lip_y: mouth_y - 0.0051,
        chin_tip,
        ear_center_l,
        ear_tip_l,
        forehead_y: eye_y + 0.044,
    };

    // Sample dynamic UV anchors strictly from front-face exterior Body_Canonical vertices
    let mut uvs = FaceUvAnchors::default();
    if let Some(body) = body_sm {
        let sample_uv = |target: Vec3, fallback: (f32, f32)| -> (f32, f32) {
            let mut best_d = f32::MAX;
            let mut best_uv = fallback;
            for v in &body.vertices {
                if v.uv.x < 0.76 || v.uv.x > 0.98 || v.uv.y < 0.35 || v.uv.y > 0.62 {
                    continue;
                }
                let d = (v.pos - target).length_squared();
                if d < best_d {
                    best_d = d;
                    best_uv = (v.uv.x, v.uv.y);
                }
            }
            best_uv
        };
        let (nt_u, nt_v) = sample_uv(lm.nose_tip, (uvs.uv_nose_tip_u, uvs.uv_sym_v));
        let (eye_u, eye_v) = sample_uv(
            Vec3::new(lm.eye_l.x, lm.eye_l.y, lm.nose_tip.z - 0.010),
            (uvs.uv_eye_u, uvs.uv_sym_v + uvs.uv_eye_dv),
        );
        let (m_u, _) = sample_uv(
            Vec3::new(0.0, lm.mouth_y, lm.mouth_z),
            (uvs.uv_mouth_u, uvs.uv_sym_v),
        );
        let (ch_u, _) = sample_uv(lm.chin_tip, (uvs.uv_chin_u, uvs.uv_sym_v));
        let (fh_u, _) = sample_uv(
            Vec3::new(0.0, lm.forehead_y, lm.nose_tip.z - 0.006),
            (uvs.uv_forehead_u, uvs.uv_sym_v),
        );
        uvs = FaceUvAnchors {
            uv_sym_v: nt_v,
            uv_nose_tip_u: nt_u,
            uv_eye_u: eye_u,
            uv_eye_dv: (eye_v - nt_v).abs().max(0.018),
            uv_mouth_u: m_u,
            uv_chin_u: ch_u,
            uv_forehead_u: fh_u,
        };
    }

    (lm, uvs)
}

/// Classifies connected components of `Expression ink` (`mat_id == 10` / `15`) into exact
/// semantic parts (`BrowL/R`, `UpperLashL/R`, `LowerLashL/R`, `Mouth`) and computes per-vertex
/// vertical offset from each eyebrow's spine for smooth `brow_thickness` scaling.
#[must_use]
pub fn classify_expression_ink(submesh: &SculptedSubmesh) -> (Vec<InkPartKind>, Vec<f32>) {
    let vc = submesh.vertices.len();
    if submesh.layer != SubmeshLayer::L3FaceDetail || vc == 0 {
        return (Vec::new(), Vec::new());
    }
    if submesh.material_id == 15 {
        return (vec![InkPartKind::Mouth; vc], vec![0.0; vc]);
    }
    if submesh.material_id != 10 {
        return (Vec::new(), Vec::new());
    }

    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); vc];
    for tri in submesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a < vc && b < vc && c < vc {
            adj[a].insert(b);
            adj[a].insert(c);
            adj[b].insert(a);
            adj[b].insert(c);
            adj[c].insert(a);
            adj[c].insert(b);
        }
    }

    let mut seen = vec![false; vc];
    let mut comps: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    for start in 0..vc {
        if seen[start] {
            continue;
        }
        let mut stack = vec![start];
        let mut comp = Vec::new();
        while let Some(u) = stack.pop() {
            if seen[u] {
                continue;
            }
            seen[u] = true;
            comp.push(u);
            for &nx in &adj[u] {
                if !seen[nx] {
                    stack.push(nx);
                }
            }
        }
        let n = comp.len() as f32;
        let mx = comp.iter().map(|&i| submesh.vertices[i].pos.x).sum::<f32>() / n;
        let my = comp.iter().map(|&i| submesh.vertices[i].pos.y).sum::<f32>() / n;
        comps.push((comp, mx, my));
    }

    let mut kinds = vec![InkPartKind::Other; vc];
    let mut brow_dy = vec![0.0_f32; vc];

    let mut left: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    let mut right: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    for c in comps {
        if c.1 >= 0.0 {
            left.push(c);
        } else {
            right.push(c);
        }
    }
    left.sort_by(|a, b| b.2.total_cmp(&a.2));
    right.sort_by(|a, b| b.2.total_cmp(&a.2));

    let assign_side = |grp: &[(Vec<usize>, f32, f32)],
                       brow_k: InkPartKind,
                       up_k: InkPartKind,
                       lo_k: InkPartKind,
                       kinds: &mut [InkPartKind],
                       brow_dy: &mut [f32]| {
        if let Some((brow, _, _)) = grp.first() {
            // Pair top/bottom vertices along X in sorted order so each cross-section scales symmetrically
            let mut sorted = brow.clone();
            sorted.sort_by(|&a, &b| {
                submesh.vertices[a]
                    .pos
                    .x
                    .abs()
                    .total_cmp(&submesh.vertices[b].pos.x.abs())
            });
            for pair in sorted.chunks(2) {
                if pair.len() == 2 {
                    let mid_y =
                        0.5 * (submesh.vertices[pair[0]].pos.y + submesh.vertices[pair[1]].pos.y);
                    for &vi in pair {
                        kinds[vi] = brow_k;
                        brow_dy[vi] = submesh.vertices[vi].pos.y - mid_y;
                    }
                } else if let Some(&vi) = pair.first() {
                    kinds[vi] = brow_k;
                    brow_dy[vi] = 0.0;
                }
            }
        }
        if let Some((up, _, _)) = grp.get(1) {
            for &vi in up {
                kinds[vi] = up_k;
            }
        }
        if let Some((lo, _, _)) = grp.get(2) {
            for &vi in lo {
                kinds[vi] = lo_k;
            }
        }
    };

    assign_side(
        &left,
        InkPartKind::BrowL,
        InkPartKind::UpperLashL,
        InkPartKind::LowerLashL,
        &mut kinds,
        &mut brow_dy,
    );
    assign_side(
        &right,
        InkPartKind::BrowR,
        InkPartKind::UpperLashR,
        InkPartKind::LowerLashR,
        &mut kinds,
        &mut brow_dy,
    );

    (kinds, brow_dy)
}

/// Computes a bounded 3-hop topological BFS mask isolating both outer auricles (ears)
/// strictly from the parietal skull directly above/behind the ear attachment.
#[must_use]
pub fn compute_ear_mask(submesh: &SculptedSubmesh, eye_y: f32) -> Vec<f32> {
    let vc = submesh.vertices.len();
    if submesh.layer != SubmeshLayer::L3Body || submesh.material_id != 7 || vc == 0 {
        return Vec::new();
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); vc];
    for tri in submesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a < vc && b < vc && c < vc {
            adj[a].push(b);
            adj[a].push(c);
            adj[b].push(a);
            adj[b].push(c);
            adj[c].push(a);
            adj[c].push(b);
        }
    }

    let mut hop = vec![u8::MAX; vc];
    let mut queue = VecDeque::new();
    for (i, v) in submesh.vertices.iter().enumerate() {
        let p = v.pos;
        if p.x.abs() > 0.0845
            && p.y > eye_y - 0.044
            && p.y < eye_y + 0.0085
            && p.z > -0.031
            && p.z < 0.006
        {
            hop[i] = 0;
            queue.push_back(i);
        }
    }

    while let Some(u) = queue.pop_front() {
        let d = hop[u];
        if d >= 3 {
            continue;
        }
        for &w in &adj[u] {
            if hop[w] != u8::MAX {
                continue;
            }
            let pw = submesh.vertices[w].pos;
            if pw.x.abs() > 0.075
                && pw.y > eye_y - 0.048
                && pw.y < eye_y + 0.0090
                && pw.z > -0.032
                && pw.z < 0.012
            {
                hop[w] = d + 1;
                queue.push_back(w);
            }
        }
    }

    hop.into_iter()
        .map(|d| match d {
            0 => 1.0,
            1 => 0.78,
            2 => 0.42,
            3 => 0.14,
            _ => 0.0,
        })
        .collect()
}

/// Evaluates rest-space geometric facial sculpting on `Body_Canonical` skin vertices.
#[must_use]
pub fn evaluate_body_face_sculpt(
    p: Vec3,
    ear_weight: f32,
    lm: &FaceLandmarks,
    f: &FaceAnatomyParams,
) -> Vec3 {
    if f.is_neutral() || p.y < lm.chin_tip.y - 0.055 {
        return Vec3::ZERO;
    }

    let mut d = Vec3::ZERO;
    let ax = p.x.abs();
    let side = if p.x >= 0.0 { 1.0_f32 } else { -1.0_f32 };
    let side_s = (p.x / 0.010).clamp(-1.0, 1.0);
    let eye_y = lm.eye_l.y;
    let front = smoothstep01((p.z - 0.032) / 0.042);
    let mid_front = smoothstep01((p.z - 0.052) / 0.032);

    // 1. Cranium / Forehead / Brow ridge
    if f.forehead_height.abs() > 1e-4 {
        let g = smoothstep01((p.y - (eye_y + 0.022)) / 0.045);
        d.y += f.forehead_height * 0.016 * g;
    }
    if f.brow_ridge.abs() > 1e-4 && front > 1e-3 {
        let g = gauss2(ax - 0.028, p.y - (lm.brow_y - 0.002), 0.034, 0.012) * front;
        d.z += f.brow_ridge * 0.0065 * g;
    }

    // 2. Cheekbones & Buccal fullness
    if f.cheekbone_prominence.abs() > 1e-4 || f.cheekbone_height.abs() > 1e-4 {
        let cb_y = eye_y - 0.026 + f.cheekbone_height * 0.010;
        let g = gauss2(ax - 0.046, p.y - cb_y, 0.026, 0.018) * smoothstep01((p.z - 0.018) / 0.048);
        d.x += side_s * f.cheekbone_prominence * 0.0065 * g;
        d.z += f.cheekbone_prominence * 0.0055 * g;
        d.y += f.cheekbone_height * 0.0025 * g;
    }
    if f.cheek_fullness.abs() > 1e-4 {
        let g_bucc = gauss2(ax - 0.042, p.y - (lm.mouth_y + 0.014), 0.026, 0.020)
            * smoothstep01((p.z - 0.020) / 0.050);
        d.x += side_s * f.cheek_fullness * 0.0075 * g_bucc;
        d.z += f.cheek_fullness * 0.0050 * g_bucc;
    }

    // 3. Jaw angle & Chin width / projection
    if f.jaw_angle.abs() > 1e-4 {
        let g_jaw = gauss2(ax - 0.052, p.y - (lm.mouth_y - 0.002), 0.022, 0.022)
            * smoothstep01((p.z + 0.010) / 0.045)
            * smoothstep01((0.080 - p.z) / 0.035);
        d.x += side_s * f.jaw_angle * 0.0095 * g_jaw;
        d.y -= f.jaw_angle * 0.0030 * g_jaw;
    }
    if f.chin_width.abs() > 1e-4 || f.chin_projection.abs() > 1e-4 {
        let g_ch = gauss2(p.x, p.y - (lm.chin_tip.y + 0.008), 0.028, 0.018) * mid_front;
        d.x += side_s * f.chin_width * 0.0065 * g_ch * smoothstep01(ax / 0.012);
        d.z += f.chin_projection * 0.0095 * g_ch;
    }

    // 4. Nose (11 parameters) with Blender-calibrated smooth C2 dorsal hump & strict eye guard
    let nt = lm.nose_tip;
    let ns = lm.nasion;
    let has_nose = f.nose_length.abs() > 1e-4
        || f.nose_projection.abs() > 1e-4
        || f.nose_bridge_height.abs() > 1e-4
        || f.nose_bridge_width.abs() > 1e-4
        || f.nose_bridge_curve.abs() > 1e-4
        || f.nose_tip_size.abs() > 1e-4
        || f.nose_tip_upturn.abs() > 1e-4
        || f.nose_width.abs() > 1e-4
        || f.nostril_flare.abs() > 1e-4
        || f.nostril_height.abs() > 1e-4
        || f.nose_asymmetry.abs() > 1e-4;
    if has_nose && p.z > 0.068 && ax < 0.032 && p.y > lm.nose_base_y - 0.022 && p.y < ns.y + 0.020 {
        let inner_canthus_dist = ((ax - 0.017).powi(2) + (p.y - eye_y).powi(2)).sqrt();
        let eye_guard = smoothstep01((inner_canthus_dist - 0.004) / 0.010);
        let t_br = ((ns.y - p.y) / (ns.y - nt.y).max(0.020)).clamp(0.0, 1.0);
        let n_front = smoothstep01((p.z - 0.072) / 0.020);
        let g_bridge =
            gauss2(ax, p.y - (ns.y * 0.50 + nt.y * 0.50), 0.0120, 0.0230) * n_front * eye_guard;
        // Widened dorsum Gaussian avoids a stepped ridge between nasal hump and tip
        let g_dorsum =
            gauss2(ax, p.y - (ns.y * 0.54 + nt.y * 0.46), 0.0125, 0.0165) * n_front * eye_guard;
        let g_tip = gauss2(p.x, p.y - nt.y, 0.0135, 0.0155) * n_front * eye_guard;
        let g_alar =
            gauss2(ax - lm.nostril_x, p.y - lm.nostril_y, 0.0095, 0.0095) * n_front * eye_guard;
        let g_nose_all = gauss2(p.x, p.y - (nt.y + 0.012), 0.020, 0.026) * n_front * eye_guard;

        d.z += f.nose_bridge_height * 0.0085 * g_bridge
            + f.nose_projection * (0.0135 * g_tip + 0.0078 * g_bridge)
            + f.nose_bridge_curve * 0.0046 * g_dorsum;
        d.x += side_s * f.nose_bridge_width * 0.0044 * g_bridge * smoothstep01(ax / 0.006);
        d.y -= f.nose_length * 0.0080 * (g_tip * 0.95 + g_alar * 0.75 + g_bridge * t_br * 0.35);

        let tip_dir = p - nt;
        let tip_len = tip_dir.length();
        if tip_len > 1e-5 {
            d += (tip_dir / tip_len) * (f.nose_tip_size * 0.0050 * g_tip);
        }
        d.y += f.nose_tip_upturn * 0.0070 * g_tip;
        d.z += f.nose_tip_upturn * 0.0022 * g_tip;
        d.x += side_s * (f.nose_width * 0.0060 + f.nostril_flare * 0.0038) * g_alar;
        d.z += f.nostril_flare * 0.0028 * g_alar;
        d.y += f.nostril_height * 0.0048 * g_alar;
        d.x += f.nose_asymmetry * 0.0038 * g_nose_all * (1.0 - 0.4 * (1.0 - t_br));
    }

    // 5. Eyes & orbital socket + guaranteed eyeball sphere clearance
    let has_eyes = f.eye_size.abs() > 1e-4
        || f.eye_spacing.abs() > 1e-4
        || f.eye_height.abs() > 1e-4
        || f.eye_depth.abs() > 1e-4
        || f.eye_slant.abs() > 1e-4
        || f.eye_openness.abs() > 1e-4
        || f.eyelid_hood.abs() > 1e-4;
    if has_eyes && p.z > 0.048 {
        let ec = if side > 0.0 { lm.eye_l } else { lm.eye_r };
        let dx_e = p.x - ec.x;
        let dy_e = p.y - ec.y;
        let g_orb = gauss2(dx_e, dy_e, 0.025, 0.019) * smoothstep01((p.z - 0.052) / 0.026);
        if g_orb > 1e-3 {
            d.x += (side * f.eye_spacing * 0.0050 + dx_e * f.eye_size * 0.14) * g_orb;
            let outer_u = (dx_e * side) / 0.019;
            d.y +=
                (f.eye_height * 0.0055 + dy_e * f.eye_size * 0.14 + outer_u * f.eye_slant * 0.0046)
                    * g_orb;
            d.z += f.eye_depth * 0.0055 * g_orb;
            if dy_e >= 0.0 {
                d.y += f.eye_openness * 0.0038 * gauss2(dx_e, dy_e - 0.009, 0.020, 0.009);
            } else {
                d.y -= f.eye_openness * 0.0022 * gauss2(dx_e, dy_e + 0.009, 0.020, 0.009);
            }
            if f.eyelid_hood.abs() > 1e-4 {
                let g_hd = gauss2(dx_e, dy_e - 0.013, 0.021, 0.007);
                d.z += f.eyelid_hood * 0.0032 * g_hd;
                d.y -= f.eyelid_hood * 0.0020 * g_hd;
            }
        }

        // Guarantee eyelid skin never clips the shifted/scaled eyeball sphere
        let ec_def = ec + eye_shift(side, f);
        let r_eff = lm.eye_radius * (1.0 + f.eye_size * 0.08) + 0.0009;
        let pf = p + d;
        if pf.z > ec_def.z + 0.005 {
            let rx = pf.x - ec_def.x;
            let ry = pf.y - ec_def.y;
            let rsq = r_eff * r_eff - rx * rx - ry * ry;
            if rsq > 0.0 && rx.abs() < 0.024 && ry.abs() < 0.016 {
                let min_z = ec_def.z + rsq.sqrt();
                if pf.z < min_z {
                    d.z += min_z - pf.z;
                }
            }
        }
    }

    // 6. Lips & Mouth (7 parameters)
    let has_mouth = f.mouth_width.abs() > 1e-4
        || f.mouth_height.abs() > 1e-4
        || f.mouth_protrusion.abs() > 1e-4
        || f.upper_lip_fullness.abs() > 1e-4
        || f.lower_lip_fullness.abs() > 1e-4
        || f.lip_cupids_bow.abs() > 1e-4
        || f.mouth_corners.abs() > 1e-4;
    if has_mouth && p.z > 0.060 {
        let my = lm.mouth_y;
        let mhw = lm.mouth_half_w;
        let g_m = gauss2(p.x, p.y - my, mhw * 2.2, 0.019) * smoothstep01((p.z - 0.062) / 0.020);
        if g_m > 1e-3 {
            let t_x = (p.x / mhw).clamp(-1.5, 1.5);
            d.x += p.x * f.mouth_width * 0.24 * g_m;
            d.y += f.mouth_height * 0.0065 * g_m;
            d.z += f.mouth_protrusion * 0.0075 * g_m;
            let g_ul = gauss2(p.x, p.y - (my + 0.0045), mhw * 1.15, 0.0055);
            let g_ll = gauss2(p.x, p.y - (my - 0.0050), mhw * 1.15, 0.0060);
            d.z += f.upper_lip_fullness * 0.0042 * g_ul + f.lower_lip_fullness * 0.0048 * g_ll;
            d.y += f.upper_lip_fullness * 0.0018 * g_ul - f.lower_lip_fullness * 0.0020 * g_ll;
            let cupid = gauss1(ax - 0.0045, 0.0032) - 0.65 * gauss1(ax, 0.0022);
            d.y += f.lip_cupids_bow * 0.0018 * cupid * g_ul;
            d.z += f.lip_cupids_bow
                * 0.0012
                * gauss1(ax - 0.0042, 0.0025)
                * smoothstep01((p.y - my) / 0.006)
                * g_m;
            let cw_m = t_x.abs().clamp(0.0, 1.15).powi(2);
            d.y += f.mouth_corners * 0.0045 * cw_m * g_m;
        }
    }

    d + sculpt_ear(p, ear_weight, lm, f)
}

// Evaluate the mask at the final resolution so smoothing cannot spread
// movement of the helix onto the side of the skull.
pub(crate) fn sculpt_ear(
    p: Vec3,
    ear_weight: f32,
    lm: &FaceLandmarks,
    f: &FaceAnatomyParams,
) -> Vec3 {
    let mut d = Vec3::ZERO;
    let side = p.x.signum();
    let ear_weight = ear_weight
        * smoothstep01((p.z + 0.032) / 0.006)
        * smoothstep01((lm.eye_l.y + 0.009 - p.y) / 0.005);
    // 7. Ears — exact topological auricle mask (strictly 0.0 on parietal skull!)
    if ear_weight > 1e-4
        && (f.ear_size.abs() > 1e-4 || f.ear_flare.abs() > 1e-4 || f.ear_pointed.abs() > 1e-4)
    {
        let ec = Vec3::new(
            side * lm.ear_center_l.x,
            lm.ear_center_l.y,
            lm.ear_center_l.z,
        );
        d += (p - ec) * (f.ear_size * 0.24 * ear_weight);
        d.x += side * f.ear_flare * 0.011 * ear_weight;
        if f.ear_pointed > 1e-4 {
            let et = Vec3::new(side * lm.ear_tip_l.x, lm.ear_tip_l.y, lm.ear_tip_l.z);
            let tip_g = gauss2(p.y - et.y, p.z - et.z, 0.018, 0.014) * ear_weight;
            d.x += side * f.ear_pointed * 0.028 * tip_g;
            d.y += f.ear_pointed * 0.025 * tip_g;
            d.z -= f.ear_pointed * 0.020 * tip_g;
        }
    }

    d
}

/// Evaluates rest-space eyeball translation, scaling, and iris/pupil spherical rescaling.
#[must_use]
pub fn evaluate_eyeball_sculpt(
    p: Vec3,
    mat_id: u8,
    is_left: bool,
    lm: &FaceLandmarks,
    f: &FaceAnatomyParams,
) -> Vec3 {
    let side = if is_left { 1.0_f32 } else { -1.0_f32 };
    eye_shift(side, f) + eyeball_shape(p, mat_id, is_left, lm, f)
}

pub(crate) fn eye_shift(side: f32, f: &FaceAnatomyParams) -> Vec3 {
    Vec3::new(
        side * f.eye_spacing * 0.0050,
        f.eye_height * 0.0055,
        f.eye_depth * 0.0055,
    )
}

/// Intrinsic shape only. In the rig the eye bone carries the socket shift.
pub(crate) fn eyeball_shape(
    p: Vec3,
    mat_id: u8,
    is_left: bool,
    lm: &FaceLandmarks,
    f: &FaceAnatomyParams,
) -> Vec3 {
    let ec = if is_left { lm.eye_l } else { lm.eye_r };
    let side = if is_left { 1.0 } else { -1.0 };
    let sc = 1.0 + f.eye_size * 0.08;
    let mut rel = p - ec;

    // Rescale painted iris & pupil tangentially across the eyeball sphere
    if (10..=14).contains(&mat_id) && (f.iris_size.abs() > 1e-4 || f.pupil_size.abs() > 1e-4) {
        let r_sph = rel.length().max(lm.eye_radius);
        let cx = -side * 0.00065;
        let cy = 0.00048;
        let lx = rel.x - cx;
        let ly = rel.y - cy;
        let r2d = (lx * lx + ly * ly).sqrt();
        let iris_s = (1.0 + f.iris_size * 0.40).clamp(0.70, 1.38);
        let is_pupil_zone = smoothstep01((0.0058 - r2d) / 0.0018);
        let pupil_s = (1.0 + f.pupil_size * 0.45 * is_pupil_zone).clamp(0.65, 1.50);
        let mul = iris_s * pupil_s;
        let nlx = lx * mul;
        let nly = ly * mul;
        let nx = cx + nlx;
        let ny = cy + nly;
        let nz = (r_sph * r_sph - nx * nx - ny * ny).max(1e-6).sqrt();
        rel = Vec3::new(nx, ny, nz);
    }

    (ec + rel * sc) - p
}

/// Evaluates rest-space `Expression ink` sculpting aligned with eyes, brows, and lips.
#[must_use]
pub fn evaluate_ink_face_sculpt(
    p: Vec3,
    kind: InkPartKind,
    brow_spine_dy: f32,
    lm: &FaceLandmarks,
    f: &FaceAnatomyParams,
) -> Vec3 {
    if f.is_neutral() {
        return Vec3::ZERO;
    }
    let mut d = Vec3::ZERO;
    let side = if p.x >= 0.0 { 1.0_f32 } else { -1.0_f32 };

    match kind {
        InkPartKind::UpperLashL
        | InkPartKind::UpperLashR
        | InkPartKind::LowerLashL
        | InkPartKind::LowerLashR => {
            let is_left = matches!(kind, InkPartKind::UpperLashL | InkPartKind::LowerLashL);
            let is_upper = matches!(kind, InkPartKind::UpperLashL | InkPartKind::UpperLashR);
            let ec = if is_left { lm.eye_l } else { lm.eye_r };
            let dx_e = p.x - ec.x;
            let dy_e = p.y - ec.y;
            let g_orb = gauss2(dx_e, dy_e, 0.025, 0.019);
            d.x += (side * f.eye_spacing * 0.0050 + dx_e * f.eye_size * 0.14) * g_orb;
            let outer_u = (dx_e * side) / 0.019;
            d.y +=
                (f.eye_height * 0.0055 + dy_e * f.eye_size * 0.14 + outer_u * f.eye_slant * 0.0046)
                    * g_orb;
            d.z += f.eye_depth * 0.0055 * g_orb;
            if is_upper {
                d.y += f.eye_openness * 0.0038 * gauss2(dx_e, dy_e - 0.009, 0.020, 0.009);
            } else {
                d.y -= f.eye_openness * 0.0022 * gauss2(dx_e, dy_e + 0.009, 0.020, 0.009);
            }
            // Keep lashes hugging cleanly outside scaled eyeball surface
            let ec_def = ec + eye_shift(side, f);
            let r_eff = lm.eye_radius * (1.0 + f.eye_size * 0.08) + 0.0014;
            let pf = p + d;
            let rsq = r_eff * r_eff - (pf.x - ec_def.x).powi(2) - (pf.y - ec_def.y).powi(2);
            if rsq > 0.0 {
                let min_z = ec_def.z + rsq.sqrt();
                if pf.z < min_z {
                    d.z += min_z - pf.z;
                }
            }
        }
        InkPartKind::BrowL | InkPartKind::BrowR => {
            let t = ((p.x.abs() - lm.brow_inner_x) / (lm.brow_outer_x - lm.brow_inner_x).max(0.01))
                .clamp(0.0, 1.0);
            d.y += f.brow_height * 0.008 + f.eye_height * 0.003;
            d.y += f.brow_arch * 0.006 * (t * std::f32::consts::PI).sin();
            d.y += f.brow_tilt * 0.005 * (t - 0.5);
            d.y += brow_spine_dy * f.brow_thickness * 0.85;
            d.x -= side * f.brow_spacing * 0.005 * (1.0 - t * 0.5);
            d.x += side * f.brow_length * 0.009 * t;
            // Wrap tail gently inward along temple curvature when lengthening
            d.z += f.brow_ridge * 0.006 - (f.brow_length.max(0.0) * t * 0.0045);
        }
        InkPartKind::Mouth => {
            // The authored line already sits above the skin. Use the same
            // displacement field, including the Cupid's bow and cheek falloff.
            d = evaluate_body_face_sculpt(p, 0.0, lm, f);
        }
        InkPartKind::Other => {}
    }

    d
}

/// Synchronizes teeth and tongue meshes with mouth width, height, and protrusion.
#[must_use]
pub fn evaluate_teeth_tongue_sculpt(p: Vec3, lm: &FaceLandmarks, f: &FaceAnatomyParams) -> Vec3 {
    if f.is_neutral() {
        return Vec3::ZERO;
    }
    let _ = lm;
    Vec3::new(
        p.x * f.mouth_width * 0.20,
        f.mouth_height * 0.0065,
        f.mouth_protrusion * 0.0075,
    )
}

/// Keeps hairstyle bangs and crown aligned with `forehead_height` and `brow_ridge`.
#[must_use]
pub fn evaluate_hair_forehead_sculpt(p: Vec3, lm: &FaceLandmarks, f: &FaceAnatomyParams) -> Vec3 {
    if f.forehead_height.abs() <= 1e-4 && f.brow_ridge.abs() <= 1e-4 {
        return Vec3::ZERO;
    }
    let g_fh = smoothstep01((p.y - (lm.eye_l.y + 0.015)) / 0.055);
    let g_br = gauss2(p.x.abs() - 0.028, p.y - (lm.brow_y - 0.002), 0.048, 0.028)
        * smoothstep01((p.z - 0.04) / 0.04);
    Vec3::new(
        0.0,
        f.forehead_height * 0.014 * g_fh,
        f.brow_ridge * 0.0055 * g_br,
    )
}

/// Applies one of the 6 curated facial archetype presets to `CausalDeformParams`.
pub fn apply_face_archetype_preset(preset: FaceArchetypePreset, params: &mut CausalDeformParams) {
    params.motif = Default::default();
    params.portrait = Default::default();
    params.face_motion = Default::default();
    params.face = FaceAnatomyParams::default();
    params.face_detail = FaceDetailParams::default();
    match preset {
        FaceArchetypePreset::Canon => {}
        FaceArchetypePreset::SunKissedFreckles => {
            params.face.nose_length = -0.35;
            params.face.nose_tip_upturn = 0.72;
            params.face.nose_width = 0.18;
            params.face.nostril_flare = 0.25;
            params.face.eye_size = 0.32;
            params.face.eye_openness = 0.22;
            params.face.cheek_fullness = 0.42;
            params.face.upper_lip_fullness = 0.55;
            params.face.lower_lip_fullness = 0.65;
            params.face.lip_cupids_bow = 0.50;
            params.face.mouth_corners = 0.28;
            params.face_detail.freckle_pattern = FrecklePattern::SunKissed;
            params.face_detail.freckle_density = 0.78;
            params.face_detail.freckle_intensity = 0.72;
            params.face_detail.freckle_size = 1.05;
            params.face_detail.freckle_spread = 0.62;
            params.face_detail.freckle_warmth = 0.68;
            params.face_detail.blush_intensity = 0.48;
            params.face_detail.nose_blush = 0.42;
            params.face_detail.lip_tint_strength = 0.55;
            params.face_detail.lip_gloss = 0.65;
            params.face_detail.nose_definition = 0.45;
            params.face_detail.face_realism_shading = 0.35;
        }
        FaceArchetypePreset::Aristocrat => {
            params.face.nose_bridge_height = 0.78;
            params.face.nose_projection = 0.85;
            params.face.nose_bridge_curve = 0.68;
            params.face.nose_bridge_width = -0.32;
            params.face.cheekbone_prominence = 0.78;
            params.face.cheekbone_height = 0.45;
            params.face.cheek_fullness = -0.35;
            params.face.jaw_angle = 0.55;
            params.face.chin_projection = 0.35;
            params.face.eye_depth = -0.45;
            params.face.eye_slant = 0.42;
            params.face.brow_arch = 0.58;
            params.face.upper_lip_fullness = 0.45;
            params.face.lower_lip_fullness = 0.50;
            params.face.lip_cupids_bow = 0.65;
            params.face_detail.mole_preset = MolePreset::UpperLip;
            params.face_detail.mole_intensity = 0.88;
            params.face_detail.lip_tint_strength = 0.72;
            params.face_detail.lip_gloss = 0.48;
            params.face_detail.lip_color_linear = [0.44, 0.08, 0.12, 1.0];
            params.face_detail.nose_definition = 0.78;
            params.face_detail.face_realism_shading = 0.72;
            params.face_detail.under_eye_shade = 0.20;
            params.face_detail.face_pore_detail = 0.45;
        }
        FaceArchetypePreset::AnimeDoll => {
            params.face.forehead_height = 0.22;
            params.face.nose_length = -0.48;
            params.face.nose_projection = -0.18;
            params.face.nose_tip_size = -0.35;
            params.face.nose_width = -0.45;
            params.face.eye_size = 0.58;
            params.face.eye_openness = 0.45;
            params.face.iris_size = 0.38;
            params.face.cheek_fullness = 0.52;
            params.face.jaw_angle = -0.58;
            params.face.chin_width = -0.45;
            params.face.mouth_width = -0.32;
            params.face.upper_lip_fullness = 0.35;
            params.face.lower_lip_fullness = 0.55;
            params.face.mouth_corners = 0.24;
            params.face_detail.blush_intensity = 0.62;
            params.face_detail.nose_blush = 0.28;
            params.face_detail.lip_tint_strength = 0.48;
            params.face_detail.lip_gloss = 0.80;
            params.face_detail.face_realism_shading = 0.05;
            params.face_detail.face_pore_detail = 0.0;
            params.face_detail.mole_preset = MolePreset::UnderEye;
            params.face_detail.eye_saturation = 1.32;
        }
        FaceArchetypePreset::SculptedReal => {
            params.face.brow_ridge = 0.62;
            params.face.nose_bridge_height = 0.55;
            params.face.nose_projection = 0.68;
            params.face.nose_bridge_width = 0.22;
            params.face.nose_width = 0.16;
            params.face.cheekbone_prominence = 0.68;
            params.face.cheek_fullness = -0.30;
            params.face.jaw_angle = 0.65;
            params.face.chin_width = 0.28;
            params.face.chin_projection = 0.38;
            params.face.eye_depth = -0.52;
            params.face.eyelid_hood = 0.42;
            params.face.brow_thickness = 0.55;
            params.face.brow_height = -0.22;
            params.face.upper_lip_fullness = 0.30;
            params.face.lower_lip_fullness = 0.38;
            params.face_detail.freckle_pattern = FrecklePattern::CheeksAndNose;
            params.face_detail.freckle_density = 0.28;
            params.face_detail.freckle_intensity = 0.45;
            params.face_detail.freckle_warmth = 0.35;
            params.face_detail.face_pore_detail = 0.88;
            params.face_detail.nose_definition = 0.85;
            params.face_detail.face_realism_shading = 0.92;
            params.face_detail.under_eye_shade = 0.34;
            params.face_detail.blush_intensity = 0.14;
            params.face_detail.lip_tint_strength = 0.24;
            params.face_detail.lip_gloss = 0.18;
        }
        FaceArchetypePreset::HighElf => {
            params.face.nose_bridge_height = 0.45;
            params.face.nose_projection = 0.42;
            params.face.nose_width = -0.58;
            params.face.nose_bridge_width = -0.45;
            params.face.cheekbone_prominence = 0.58;
            params.face.cheekbone_height = 0.52;
            params.face.jaw_angle = -0.48;
            params.face.chin_width = -0.62;
            params.face.chin_projection = 0.32;
            params.face.eye_size = 0.24;
            params.face.eye_slant = 0.72;
            params.face.brow_arch = 0.78;
            params.face.brow_length = 0.38;
            params.face.ear_size = 0.26;
            params.face.ear_pointed = 1.05;
            params.face.upper_lip_fullness = 0.28;
            params.face.lower_lip_fullness = 0.42;
            params.face.lip_cupids_bow = 0.62;
            params.face_detail.freckle_pattern = FrecklePattern::NoseBridge;
            params.face_detail.freckle_density = 0.38;
            params.face_detail.freckle_intensity = 0.52;
            params.face_detail.freckle_warmth = 0.20;
            params.face_detail.eye_heterochromia_deg = 128.0;
            params.face_detail.eye_saturation = 1.25;
            params.face_detail.mole_preset = MolePreset::Scatter;
            params.face_detail.lip_tint_strength = 0.46;
            params.face_detail.lip_gloss = 0.52;
            params.face_detail.nose_definition = 0.62;
            params.face_detail.face_realism_shading = 0.45;
        }
    }
}
