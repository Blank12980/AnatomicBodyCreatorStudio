//! Small-scale surface anatomy of the canonical meshes. All pigment and
//! relief are authored in bind space so neither follows the camera or pose.
use super::{
    gauss2, smoothstep01, BoneRole, CharacterLandmarks, SculptedBone, SculptedSubmesh, Vec3,
};

fn bell(x: f32) -> f32 {
    (-x * x).exp()
}

/// Signed mean curvature at the original welded vertices. A concave fold
/// sees less skylight. Average the result with its one-ring to avoid speckles.
fn cavities(body: &SculptedSubmesh) -> Vec<f32> {
    let mut sum = vec![Vec3::ZERO; body.weld_group_count as usize];
    let mut lengths = vec![0.0; sum.len()];
    let group = |i: u32| body.seam_weld_groups[i as usize] as usize;
    let mut visit = |i: u32, j: u32| {
        let d = body.vertices[j as usize].pos - body.vertices[i as usize].pos;
        sum[group(i)] += d;
        lengths[group(i)] += d.length();
    };
    for q in &body.quads {
        for j in 0..4 {
            visit(q[j], q[(j + 1) % 4]);
            visit(q[(j + 1) % 4], q[j]);
        }
    }
    let mut raw = vec![0.0; sum.len()];
    for (v, &g) in body.vertices.iter().zip(&body.seam_weld_groups) {
        let i = g as usize;
        raw[i] = smoothstep01((sum[i].dot(v.normal) / lengths[i].max(1e-6) - 0.018) * 3.8);
    }
    let mut total = vec![0.; sum.len()];
    let mut count = vec![0.; sum.len()];
    for q in &body.quads {
        let av = q.iter().map(|&i| raw[group(i)]).sum::<f32>() * 0.25;
        for &v in q {
            total[group(v)] += av;
            count[group(v)] += 1.;
        }
    }
    body.seam_weld_groups
        .iter()
        .map(|&g| {
            let i = g as usize;
            (raw[i] + total[i]) / (1.0 + count[i])
        })
        .collect()
}

pub(super) fn sculpt(
    body: &mut SculptedSubmesh,
    lm: &CharacterLandmarks,
    bones: &[SculptedBone],
    female: bool,
) -> Vec<Vec3> {
    let shadows = cavities(body);
    let joint = |role| bones.iter().find(|b| b.role == role).map(|b| b.head_rest);
    let elbow = joint(BoneRole::LowerArmL);
    let wrist = joint(BoneRole::HandL);
    let ankle = joint(BoneRole::FootL);
    let knee = joint(BoneRole::LowerLegL);
    let relief = if female { 0.84 } else { 1.12 };
    let mut tints = Vec::with_capacity(body.vertices.len());
    for (i, v) in body.vertices.iter_mut().enumerate() {
        let p = v.pos;
        let x = p.x.abs();
        let y = p.y;
        let front = smoothstep01((p.z + 0.006) / 0.055);
        let side = Vec3::new(x, y, p.z);
        let near =
            |anchor: Option<Vec3>, r: f32| anchor.map_or(0.0, |c| bell(side.distance(c) / r));
        let mut flush =
            near(elbow, 0.061) * 0.48 + near(wrist, 0.044) * 0.30 + near(ankle, 0.058) * 0.38;
        let patella = near(knee, 0.077);
        flush += patella * (0.25 + front * 0.56);
        let mut hollow = shadows[i];
        let mut highlight = 0.0;
        let mut depth = 0.0;

        // S-curve from the sternal notch to the acromion and the paired
        // tendons running up the sides of the throat.
        if y > lm.shoulder_y - 0.085 && y < lm.head_y && front > 0.0 {
            let t = x / lm.shoulder_x;
            let center = lm.upper_chest_y - 0.029 + 0.016 * smoothstep01(t / 0.78)
                - 0.006 * bell((t - 0.33) / 0.19);
            let band = smoothstep01((x - 0.008) / 0.022) * (1.0 - smoothstep01((t - 0.69) / 0.31));
            let ridge = band * bell((y - center) / 0.010);
            let fossa = band * bell((y - center - 0.016) / 0.015);
            let notch = gauss2(x, y - lm.upper_chest_y + 0.027, 0.014, 0.013);
            let neck =
                (y - lm.upper_chest_y + 0.024) / (lm.head_y - lm.upper_chest_y + 0.024).max(0.01);
            let tendon = bell((x - 0.012 - 0.044 * neck) / 0.010) * bell((neck - 0.47) / 0.34);
            depth += front
                * relief
                * (0.0038 * ridge - 0.0023 * fossa - 0.0031 * notch + 0.0022 * tendon);
            hollow += front
                * (0.51 * fossa + 0.68 * notch + band * 0.28 * bell((y - center + 0.014) / 0.009));
            highlight += front * (0.19 * ridge + 0.065 * tendon);
            flush += 0.25 * gauss2(x - lm.shoulder_x, y - lm.shoulder_y, 0.069, 0.080);
        }
        if let Some(c) = knee {
            let cap = gauss2(x - c.x, y - c.y, 0.031, 0.041) * front;
            depth += 0.0031 * cap;
            hollow += 0.25 * gauss2(x - c.x, y - c.y + 0.044, 0.029, 0.012) * front;
        }
        // The linea alba and umbilical depression have a much lower
        // amplitude than the muscle and adipose controls.
        let navel = lm.waist_y - 0.025;
        let pit = gauss2(x, y - navel, 0.009, 0.012) * front;
        let midline = gauss2(x, y - navel - 0.047, 0.012, 0.083) * front;
        depth -= 0.0038 * pit + 0.0014 * midline;
        hollow += 0.94 * pit + 0.18 * midline;

        let ear = body.ear_mask.get(i).copied().unwrap_or_default();
        if ear > 0.0 {
            let inset = gauss2(p.z + 0.010, y - lm.eye_l.y + 0.021, 0.010, 0.016);
            depth -= 0.0028 * inset * ear;
            flush += ear * 0.93;
            hollow += ear * inset * 0.72;
        }
        v.pos += v.normal * depth;
        let warm = Vec3::new(0.015, -0.21, -0.19) * flush.min(1.0);
        let shade = Vec3::new(0.33, 0.52, 0.47) * hollow.min(1.0);
        tints.push(Vec3::ONE + warm - shade + Vec3::splat(highlight));
    }
    tints
}
