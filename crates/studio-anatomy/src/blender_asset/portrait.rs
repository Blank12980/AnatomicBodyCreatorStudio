//! Surface detail for the two canonical ABCS heads. Units are metres.
use super::{
    gauss2, smoothstep01, CharacterGender, ExpressionBlendParams, FaceAnatomyParams, FaceLandmarks,
    InkPartKind, SculptedSubmesh, SculptedVertex, Vec2, Vec3,
};
use std::f32::consts::TAU;

const PUPIL: f32 = 0.425;
const LIMBUS: f32 = 0.895;

pub(super) fn is_iris(sm: &SculptedSubmesh) -> bool {
    sm.layer == super::SubmeshLayer::L3Eyes
        && (10..=14).contains(&sm.material_id)
        && sm.name.contains(" | Eye.")
}

/// UV stores the iris disc in a unit circle. Pupil dilation remaps both
/// sides of the same boundary monotonically, including at extreme settings.
pub(super) fn cornea(
    v: &SculptedVertex,
    eye: Vec3,
    radius: f32,
    f: &FaceAnatomyParams,
    glint: bool,
) -> Vec3 {
    let mut xy = v.uv;
    if !glint {
        let r = xy.length();
        let pupil = PUPIL * (1.0 + 0.44 * f.pupil_size).clamp(0.65, 1.5);
        let scale = if r <= PUPIL {
            pupil / PUPIL
        } else {
            (pupil + (r - PUPIL) * (1.0 - pupil) / (1.0 - PUPIL)) / r
        };
        xy *= scale;
    }
    let scale = (1.0 + 0.40 * f.iris_size).clamp(0.7, 1.38);
    let x = xy.x * v.aux[0] * scale - eye.x.signum() * 0.00143;
    let y = xy.y * v.aux[2] * scale + 0.00035;
    let r = radius + if glint { 0.00034 } else { 0.00016 };
    let z = (r * r - x * x - y * y).max(0.0).sqrt();
    eye + Vec3::new(x, y, z) * (1.0 + 0.08 * f.eye_size)
}

pub(super) fn iris_mesh(sm: &mut SculptedSubmesh, lm: &FaceLandmarks, gender: CharacterGender) {
    let Some(mut source) = sm.vertices.first().copied() else {
        return;
    };
    let eye = if sm.rest_centroid.x > 0.0 {
        lm.eye_l
    } else {
        lm.eye_r
    };
    let glint = sm.material_id == 14;
    let (w, h) = if gender == CharacterGender::Female {
        (0.01098, 0.01266)
    } else {
        (0.00918, 0.01091)
    };
    // Material 10 is shared with facial ink. Flag only the pupil for
    // the continuous corneal reflection, leaving eyelid ink matte.
    let mask = if sm.material_id == 10 { -1.0 } else { 0.0 };
    source.aux = [w, mask, h, 0.0];
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    let f = FaceAnatomyParams::default();
    let mut disc = |center: Vec2, axes: Vec2, radii: &[f32], sides: u32| {
        let base = verts.len() as u32;
        let fan = radii[0] == 0.0;
        let mut prev = base;
        for (i, &r) in radii.iter().enumerate() {
            let start = verts.len() as u32;
            for j in 0..if i == 0 && fan { 1 } else { sides } {
                let (s, c) = (TAU * j as f32 / sides as f32).sin_cos();
                let mut v = source;
                let local = Vec2::new(c, s);
                let brush = if glint {
                    // Slightly slanted, almond-shaped catchlights.
                    Vec2::new(c * (1.0 + 0.16 * s), s + 0.30 * c)
                } else {
                    local
                };
                v.uv = center + axes * brush * r;
                v.pos = cornea(&v, eye, lm.eye_radius, &f, glint);
                v.normal = (v.pos - eye).normalize();
                // Radial striations follow the iris when the character looks away.
                let grain = 0.09 * (j as f32 * 2.89).cos() + 0.06 * (j as f32 * 1.31).sin();
                v.aux[3] = 1.0 + grain;
                verts.push(v);
                if i > 0 {
                    let k = (j + 1) % sides;
                    if i == 1 && fan {
                        tris.extend([base, start + j, start + k]);
                    } else {
                        tris.extend([
                            prev + j,
                            start + j,
                            start + k,
                            prev + j,
                            start + k,
                            prev + k,
                        ]);
                    }
                }
            }
            prev = start;
        }
    };
    if glint {
        for (x, y, rx, ry) in [
            (-0.493, 0.248, 0.146, 0.096),
            (-0.250, 0.351, 0.055, 0.036),
            (0.610, -0.234, 0.054, 0.043),
            (-0.28, -0.615, 0.080, 0.023),
        ] {
            disc(Vec2::new(x, y), Vec2::new(rx, ry), &[0.0, 0.56, 1.0], 24);
        }
    } else {
        let radii: &[f32] = match sm.material_id {
            10 => &[
                0.0, 0.048, 0.085, 0.12, 0.16, 0.20, 0.23, 0.26, 0.292, 0.32, 0.35, 0.38, PUPIL,
            ],
            11 => &[LIMBUS, 0.946, 1.0],
            12 => &[PUPIL, 0.47, 0.515, 0.58, 0.64, 0.70],
            13 => &[0.70, 0.76, 0.82, 0.865, LIMBUS],
            _ => return,
        };
        disc(Vec2::ZERO, Vec2::ONE, radii, 80);
    }
    sm.vertices = verts;
    sm.indices = tris;
    sm.quads.clear();
    sm.seam_weld_groups.clear();
    sm.weld_group_count = 0;
}
pub(super) fn eye_color(
    v: &SculptedVertex,
    mat: u8,
    base: [f32; 4],
    petals: f32,
    motif: super::atelier::Motif,
) -> [f32; 4] {
    let uv = v.uv;
    let r = uv.length();
    let deep = Vec3::new(0.011, 0.008, 0.029);
    let color = Vec3::new(base[0], base[1], base[2]);
    let rgb = match mat {
        10 => deep * (0.44 + 0.72 * smoothstep01(-2.0 * uv.y)),
        11 => deep.lerp(color, 0.08 + 0.11 * smoothstep01(-uv.y)),
        14 => Vec3::ONE,
        _ => {
            let light = smoothstep01((0.36 - uv.y) * 0.86);
            let rim = smoothstep01((LIMBUS - r) / 0.115);
            let inner = smoothstep01((r - PUPIL) / 0.12);
            let glow = gauss2(uv.x, uv.y + 0.67, 0.55, 0.15);
            let t = (0.073 + 0.79 * light) * inner * rim * v.aux[3];
            deep + color * (t + glow * 0.29) + Vec3::splat(0.032 * glow)
        }
    };
    // Bake the iris motif into the actual rings as well. It remains
    // visible on mesh-only exports without the native corneal shader.
    if petals <= 0. || mat == 14 {
        return rgb.extend(1.).to_array();
    }
    let wine = Vec3::new(0.040, 0.009, 0.017) + color * 0.058;
    let honey = color * Vec3::new(1.43, 1.82, 1.45) + Vec3::new(0.095, 0.028, 0.011);
    let style = if mat == 10 {
        use super::atelier::Motif;
        let (x, y) = (uv.x.abs(), uv.y.abs());
        let flower = match motif {
            Motif::Blossom => {
                let a = uv.x.atan2(uv.y);
                let angle = a - (a * 5. / TAU).round() * TAU / 5.;
                let (sin, cos) = angle.sin_cos();
                let edge = Vec2::new(r * sin / 0.091, (r * cos - 0.14) / 0.146).length();
                smoothstep01((1.12 - edge) / 0.36).max(smoothstep01((0.093 - r) / 0.045))
            }
            Motif::Star => smoothstep01((0.32 - x - y - 14. * x * y) / 0.045),
            Motif::Diamond => smoothstep01((0.31 - x * 1.6 - y) / 0.045),
            Motif::Crescent => {
                smoothstep01((0.266 - r) / 0.045)
                    * smoothstep01(((uv - Vec2::new(0.092, 0.055)).length() - 0.155) / 0.045)
            }
            // A dark pupil with one point of light.
            Motif::Round => smoothstep01((0.075 - (uv - Vec2::new(-0.11, 0.15)).length()) / 0.03),
            Motif::Slit => {
                let half = 0.075 * (1. - (y / 0.40).powi(2)).max(0.).sqrt();
                smoothstep01((x - half) / 0.03)
            }
        };
        (wine * 0.64).lerp(Vec3::new(1.48, 1.16, 0.78), flower)
    } else {
        let rim = smoothstep01((0.94 - r) / 0.10);
        let light = smoothstep01((0.59 - uv.y) / 1.25);
        let streak = smoothstep01((r - PUPIL) / 0.1) * rim;
        let lit = 0.19 + 0.76 * light + 0.21 * light * streak * (v.aux[3] - 0.85) * 3.;
        wine.lerp(honey, lit * rim * smoothstep01((r - PUPIL + 0.035) / 0.12))
    };
    rgb.lerp(style, petals).extend(1.).to_array()
}

/// Low-frequency silhouette corrections shared by the skin and its line work.
/// Use bind-space landmarks to avoid swimming as the jaw and lids move.
pub(super) fn profile(p: Vec3, lm: &FaceLandmarks, female: bool) -> Vec3 {
    let y = p.y - lm.mouth_y;
    if !(-0.067..0.092).contains(&y) || p.z < 0.016 {
        return Vec3::ZERO;
    }
    let x = p.x.abs();
    let face = smoothstep01((p.z - 0.016) / 0.049);
    let lip = gauss2(x, y, 0.024, 0.011);
    let bow = gauss2(x - 0.0043, y - 0.0023, 0.003, 0.0028);
    let lower = gauss2(x, y + 0.004, 0.011, 0.0035);
    let chin = gauss2(x, y + 0.037, 0.038, 0.019);
    let alar = gauss2(x - 0.009, p.y - lm.nose_tip.y + 0.004, 0.0045, 0.004);
    let bridge = gauss2(x, p.y - lm.nose_tip.y - 0.010, 0.007, 0.018);
    let tip = gauss2(x, p.y - lm.nose_tip.y, 0.007, 0.006);
    let cheek = gauss2(x - 0.046, y - 0.021, 0.023, 0.020);
    let mut d = Vec3::new(
        0.0,
        0.00060 * bow - 0.00066 * lower,
        0.00165 * lip + 0.0013 * bow + 0.00179 * lower + 0.0013 * bridge + 0.0029 * tip
            - 0.0009 * alar
            + 0.00235 * cheek,
    );
    if female {
        // Ease the transition from the malar plane into the mandibular arch.
        d.x += p.x
            * (0.022 * gauss2(x - 0.046, y + 0.005, 0.024, 0.027)
                - 0.040 * gauss2(x - 0.033, y + 0.023, 0.028, 0.021));
        // Smooth the inflection under the lip without flattening the lip
        // itself. Let the chin recede progressively towards the neck.
        d.z += 0.0014 * gauss2(x, y + 0.018, 0.022, 0.011) - 0.0106 * chin;
        d.y += 0.0034 * chin + 0.0009 * gauss2(x - 0.024, y + 0.030, 0.014, 0.015);
        // Round the tip into a sloping underside, fading out before the throat.
        let depth = p.z + d.z;
        let slope = 0.0038 * smoothstep01((depth - 0.074) / 0.011)
            - 0.009 * (1.0 - smoothstep01((depth - 0.045) / 0.032));
        d.y += slope * gauss2(x, y + 0.041, 0.037, 0.012);
        d.x -= p.x
            * (0.052 * gauss2(x - 0.042, y + 0.002, 0.032, 0.022)
                + 0.151 * gauss2(x - 0.025, y + 0.030, 0.027, 0.021));
    } else {
        d.x += p.x
            * (0.033 * gauss2(x - 0.044, y + 0.029, 0.035, 0.024)
                - 0.032 * gauss2(x - 0.057, y - 0.004, 0.023, 0.022));
        d.x -= p.x * 0.065 * gauss2(x - 0.024, y + 0.041, 0.032, 0.020);
        d.z += 0.00085 * bridge - 0.0057 * chin;
        d.y += 0.002 * chin;
    }
    d * face
}

/// Turns the boxy side planes of the female head into round cheeks and a
/// narrower jaw. Works in bind space around the eyes, nose and lips, which
/// keep their own shape together with everything that is attached to them.
pub(super) fn cheeks(p: Vec3, lm: &FaceLandmarks) -> Vec3 {
    use super::couture::visage::{curve, AXIS, POWER};
    let x = p.x.abs() * 1000.0;
    let y = (p.y - lm.eye_l.y) * 1000.0;
    let z = p.z * 1000.0;
    if !(-112.0..46.0).contains(&y) || z < 10.0 {
        return Vec3::ZERO;
    }
    let depth = curve(
        &[
            (60.0, 94.0),
            (20.0, 93.0),
            (-16.0, 91.0),
            (-46.0, 91.0),
            (-64.0, 90.0),
            (-80.0, 87.0),
            (-94.0, 84.0),
            (-104.0, 76.0),
            (-112.0, 62.0),
        ],
        y,
    ) - AXIS;
    let width = curve(
        &[
            (60.0, 84.0),
            (24.0, 81.0),
            (0.0, 78.5),
            (-16.0, 78.0),
            (-32.0, 75.5),
            (-48.0, 69.5),
            (-64.0, 60.0),
            (-76.0, 50.0),
            (-88.0, 38.0),
            (-98.0, 27.0),
            (-106.0, 16.0),
        ],
        y,
    );
    let ray = Vec2::new(x, z - AXIS);
    let dir = ray.normalize_or(Vec2::Y);
    let reach = ((dir.x / width).powf(POWER) + (dir.y.max(0.0) / depth).powf(POWER))
        .max(1e-9)
        .powf(-1.0 / POWER);
    let ramp = |from: f32, to: f32, v: f32| smoothstep01((v - from) / (to - from));
    let eye = Vec2::new((x - lm.eye_l.x * 1000.0) / 24.0, y / 15.0).length();
    let weight = 0.78
        * ramp(16.0, 36.0, x)
        * ramp(1.0, 1.6, eye)
        * (1.0 - ramp(16.0, 40.0, y - 0.9 * (x - 58.0).max(0.0)))
        * ramp(-112.0, -96.0, y)
        * ramp(18.0, 62.0, z)
        * ramp(0.72, 0.88, ray.length() / reach);
    // Only the corners go, nothing swells in front of the ear.
    let shift = dir * (reach - ray.length()).min(0.6) * weight * 0.001;
    let chin =
        0.0022 * (-(x / 17.0).powi(2) - ((y + 91.0) / 11.0).powi(2)).exp() * ramp(50.0, 70.0, z);
    Vec3::new(shift.x * p.x.signum(), 0.0, shift.y + chin)
}

/// Removes the crease that is left between the cheek and the ear.
pub(super) fn smooth_cheeks(body: &mut SculptedSubmesh, lm: &FaceLandmarks) {
    let count = body.weld_group_count as usize;
    let ramp = |from: f32, to: f32, v: f32| smoothstep01((v - from) / (to - from));
    let mut at = vec![Vec3::ZERO; count];
    let mut weight = vec![0.0f32; count];
    for (v, &g) in body.vertices.iter().zip(&body.seam_weld_groups) {
        let (x, z) = (v.pos.x.abs() * 1000.0, v.pos.z * 1000.0);
        let y = (v.pos.y - lm.eye_l.y) * 1000.0;
        let eye = Vec2::new((x - lm.eye_l.x * 1000.0) / 24.0, y / 15.0).length();
        at[g as usize] = v.pos;
        weight[g as usize] = ramp(26.0, 46.0, x)
            * ramp(1.1, 1.6, eye)
            * ramp(-104.0, -88.0, y)
            * ramp(22.0, 6.0, y)
            * ramp(12.0, 26.0, z);
    }
    let ring = super::couture::visage::neighbours(body, |g| weight[g] > 0.0);
    for _ in 0..40 {
        let next: Vec<_> = (0..count)
            .map(|g| match ring[g].len() {
                0 => at[g],
                n => {
                    let mean = ring[g].iter().map(|&k| at[k]).sum::<Vec3>() / n as f32;
                    at[g].lerp(mean, 0.5 * weight[g])
                }
            })
            .collect();
        at = next;
    }
    for (v, &g) in body.vertices.iter_mut().zip(&body.seam_weld_groups) {
        if weight[g as usize] > 0.0 {
            v.pos = at[g as usize];
        }
    }
}

/// A paired strip carries the offset from the centre line through the blink
/// and brow-thickness morphs. Vertices in the ABCS file follow face order,
/// so the first quad needs sorting by X before we can interpolate its edges.
fn ribbon(
    sm: &mut SculptedSubmesh,
    kind: InkPartKind,
    pairs: impl IntoIterator<Item = [SculptedVertex; 2]>,
) {
    for (i, pair) in pairs.into_iter().enumerate() {
        let base = sm.vertices.len() as u32;
        let [a, b] = pair;
        sm.vertices.extend(pair);
        sm.ink_parts.extend([kind; 2]);
        sm.brow_spine_dy.extend([a.aux[2], b.aux[2]]);
        if i > 0 {
            let mut tri = [base - 2, base, base + 1, base - 2, base + 1, base - 1];
            if a.pos.x < 0.0 {
                tri.swap(1, 2);
                tri.swap(4, 5);
            }
            sm.indices.extend(tri);
        }
    }
}

fn interpolate(points: &[Vec3], t: f32) -> Vec3 {
    let i = (t as usize).min(points.len() - 2);
    let u = t - i as f32;
    let a = points[i];
    let b = points[i + 1];
    let incoming = (b - points[i.saturating_sub(1)]) * 0.5;
    let outgoing = (points[(i + 2).min(points.len() - 1)] - a) * 0.5;
    a.lerp(b, smoothstep01(u)) + (incoming * (1.0 - u) - outgoing * u) * (u * (1.0 - u))
}

/// Rebuild only the known paired ABCS strips. Preserve custom ink meshes.
pub(super) fn lashes(sm: &mut SculptedSubmesh, lm: &FaceLandmarks, female: bool) {
    use InkPartKind::*;
    let parts = [
        (BrowL, 22),
        (BrowR, 22),
        (UpperLashL, 15),
        (UpperLashR, 15),
        (LowerLashL, 16),
        (LowerLashR, 16),
    ];
    if sm.vertices.len() != 212
        || parts
            .iter()
            .any(|&(kind, n)| sm.ink_parts.iter().filter(|&&k| k == kind).count() != 2 * n)
    {
        return;
    }
    let source = std::mem::take(&mut sm.vertices);
    let kinds = std::mem::take(&mut sm.ink_parts);
    sm.indices.clear();
    sm.quads.clear();
    sm.brow_spine_dy.clear();
    for (kind, count) in parts {
        let brow = matches!(kind, BrowL | BrowR);
        let upper = matches!(kind, UpperLashL | UpperLashR);
        let mut rail: Vec<_> = source
            .iter()
            .zip(&kinds)
            .filter_map(|(&v, &k)| (k == kind).then_some(v))
            .collect();
        rail.sort_by(|a, b| a.pos.x.abs().total_cmp(&b.pos.x.abs()));
        let mut path: Vec<_> = rail
            .chunks_exact(2)
            .map(|p| (p[0].pos + p[1].pos) * 0.5)
            .collect();
        let side = path[0].x.signum();
        // The original wing is a single triangle. Follow the lid all the
        // way to the corner, then root the new swept wing on the same rail.
        if upper {
            path.pop();
        }
        let last = (path.len() - 1) as f32;
        let section = |u: f32| {
            let mut p = interpolate(&path, u);
            let t =
                (p.x.abs() - path[0].x.abs()) / (path[path.len() - 1].x.abs() - path[0].x.abs());
            let half = if brow {
                let arch = (t * std::f32::consts::PI).sin();
                let fade = (1.0 - smoothstep01((t - 0.58) / 0.42)).sqrt();
                let taper = (0.16 + 0.84 * smoothstep01(t / 0.17).sqrt()) * fade;
                p.y += if female {
                    -0.0013 * arch + 0.0007 * t - 0.0015 * t.powi(7)
                } else {
                    -0.0052 * arch - 0.0012 + 0.0014 * t
                };
                p.z += 0.00065 + if female { 0.0 } else { 0.00085 * arch };
                0.000025
                    + taper
                        * if female {
                            0.00135 - 0.00062 * t
                        } else {
                            0.00225 - 0.00066 * t
                        }
            } else if upper {
                let arch = (1.0 - ((p.x.abs() - lm.eye_l.x.abs()) / 0.0195).powi(2)).max(0.0);
                let sweep = smoothstep01((t - 0.16) / 0.70);
                p.y -= if female {
                    0.00137 * arch
                } else {
                    0.00040 * arch
                };
                p.z += 0.00066 + 0.00055 * arch;
                let width = if female {
                    0.00124 + 0.00139 * sweep
                } else {
                    0.00089 + 0.00080 * sweep
                };
                width
                    * (0.12 + 0.88 * smoothstep01(t / 0.21).sqrt())
                    * (1.0 - 0.26 * smoothstep01((t - 0.91) / 0.09))
            } else {
                p.z += 0.00069;
                0.000115
                    + 0.00010 * smoothstep01(t / 0.41)
                    + 0.00054 * smoothstep01((t - 0.71) / 0.29)
            };
            [-half, half].map(|edge| {
                let mut v = rail[0];
                v.pos = p + Vec3::Y * edge;
                v.aux[2] = edge;
                v.aux[3] = 0.0;
                v
            })
        };
        let steps = (count - 1 - usize::from(upper)) * 4;
        ribbon(
            sm,
            kind,
            (0..=steps).map(|j| section(last * j as f32 / steps as f32)),
        );
        if !upper && !brow {
            // The tear meniscus rides the inside of the lower lid. Store its
            // reflectivity separately from the vertical blink displacement.
            for (start, end, height, shine) in [
                (0.15, 6.35, 0.38, 0.41),
                (5.55, 8.22, 0.21, 1.0),
                (8.44, 9.03, 0.17, 0.91),
                (10.33, 13.42, 0.24, 0.36),
            ] {
                ribbon(
                    sm,
                    kind,
                    (0..=16).map(|k| {
                        let t = k as f32 / 16.0;
                        let rim = section(start + (end - start) * t)[1];
                        let fade = (4.0 * t * (1.0 - t)).sqrt();
                        let half = (0.018 + height * fade) * 0.001;
                        [-half, half].map(|edge| {
                            let mut v = rim;
                            let y = edge + half + 0.00006;
                            v.pos += Vec3::new(0.0, y, 0.00028);
                            v.aux[2] += y;
                            v.aux[3] = shine * fade;
                            v
                        })
                    }),
                );
            }
        }
        if brow || (!upper && !female) {
            continue;
        }
        // Lashes are small curved ribbons with a shared root on the rim.
        // Preserve the height of each tuft relative to the animated lid.
        let tufts: &[(f32, f32, f32, f32)] = if !upper {
            &[
                (8.45, 1.20, -1.35, 0.23),
                (9.1, 1.55, -1.42, 0.30),
                (9.8, 1.85, -0.86, 0.24),
                (10.7, 2.0, -0.50, 0.27),
            ]
        } else if female {
            &[
                (11.7, 7.65, 5.3, 1.93),
                (10.8, 6.34, 5.2, 0.97),
                (10.1, 5.1, 4.3, 0.77),
                (9.0, 4.6, 3.8, 0.62),
                (8.15, 3.1, 3.5, 0.49),
                (7.4, 1.9, 2.8, 0.32),
                (6.7, 1.4, 2.7, 0.27),
            ]
        } else {
            &[(11.4, 5.45, 3.3, 1.22), (10.24, 3.7, 2.4, 0.47)]
        };
        for &(at, dx, dy, radius) in tufts {
            let base = section(at)[usize::from(upper)];
            let sign = dy.signum();
            ribbon(
                sm,
                kind,
                (0..=8).map(|k| {
                    let t = k as f32 / 8.0;
                    let half = radius * (1.0 - t).powf(1.38) + 0.015;
                    let lift = dy * t * (0.36 + 0.64 * t) - sign * radius * 0.55;
                    [-half, half].map(|edge| {
                        let mut v = base;
                        v.pos +=
                            Vec3::new(side * dx * t, lift + edge, 0.17 - 0.32 * dx * t) * 0.001;
                        v.aux[2] += (lift + edge) * 0.001;
                        v
                    })
                }),
            );
        }
    }
    sm.seam_weld_groups = (0..sm.vertices.len() as u32).collect();
    sm.weld_group_count = sm.vertices.len() as u32;
}

/// Both edges meet on the same arc. The corner stays attached and the
/// middle of the upper lid sweeps forward over the cornea as it closes.
pub(super) fn lid(p: Vec3, edge: f32, eye: Vec3, e: &ExpressionBlendParams, upper: bool) -> Vec3 {
    let blink = if p.x > 0.0 { e.blink_l } else { e.blink_r };
    let x = ((p.x.abs() - eye.x.abs()) / 0.0195).clamp(-1.0, 1.3);
    let arch = (1.0 - x * x).max(0.0);
    let lift = if upper {
        e.eye_wide * 0.0040 - e.eye_squint * 0.0030
    } else {
        e.eye_squint * 0.0034 - e.eye_wide * 0.001
    };
    let smile = smoothstep01(e.smile_corners_y / 0.007);
    let y = eye.y - 0.0029
        + 0.0017 * x
        + (0.0035 - 0.0058 * smile) * x * x
        + 0.0009 * smile * arch
        + 0.64 * edge;
    let target = if upper { y } else { y - 0.0004 };
    let front = 0.0018 * arch + 0.0019;
    Vec3::new(
        0.0,
        (target - p.y) * blink + lift * arch * (1.0 - blink),
        front * blink + 0.0007 * e.eye_squint * arch,
    )
}

/// The rims share a corner weight. Towards the middle of the mouth the
/// upper lip follows the head and the lower lip follows the jaw. The ink
/// strip uses the upper rim's weights so it stays attached as the jaw opens.
pub(super) fn lip_weights(sm: &mut SculptedSubmesh, lm: &FaceLandmarks, head: u16, jaw: u16) {
    let ink = sm.material_id == 15;
    for v in &mut sm.vertices {
        let t = v.pos.x.abs() / lm.mouth_half_w;
        let y = (v.pos.y - lm.mouth_y).abs();
        if !ink && (t >= 1.38 || y >= 0.011 || v.pos.z < lm.mouth_z - 0.016) {
            continue;
        }
        let old = v
            .joints
            .iter()
            .zip(v.weights)
            .filter(|(joint, _)| **joint == jaw)
            .map(|(_, w)| w)
            .sum::<f32>();
        let arc = (1.0 - t * t).max(0.0);
        let lower = if ink {
            0.0
        } else {
            smoothstep01((old - 0.27) / 0.45)
        };
        let target = 0.47 + arc * (0.45 * lower - 0.424 * (1.0 - lower));
        let blend = if ink {
            1.0
        } else {
            (1.0 - smoothstep01((t - 1.0) / 0.38))
                * (1.0 - smoothstep01((y - 0.002) / 0.009))
                * smoothstep01((v.pos.z - lm.mouth_z + 0.016) / 0.009)
        };
        let w = old + (target - old) * blend;
        v.joints = [head, jaw, 0, 0];
        v.weights = [1.0 - w, w, 0.0, 0.0];
    }
}

/// Flatten the rounded tips of the front teeth into a shallow cutting edge.
/// Keep the original roots and jaw weights, including on the lower arch.
pub(super) fn incisors(sm: &mut SculptedSubmesh, lm: &FaceLandmarks) {
    let side = if sm.name.contains("Teeth_Lower") {
        -1.0
    } else {
        1.0
    };
    for v in &mut sm.vertices {
        let depth = side * (v.pos.y - lm.mouth_y);
        let front = 1.0 - smoothstep01((v.pos.x.abs() - 0.010) / 0.008);
        let weight = front * (1.0 - smoothstep01((depth - 0.0018) / 0.003));
        v.pos.y += side * weight * (0.0005 - 0.82 * depth);
    }
}

/// A recessed palate stops the back of the head showing through the
/// open mouth. Its rim stays inside the oral cavity behind the teeth.
pub(super) fn palate(sm: &mut SculptedSubmesh, lm: &FaceLandmarks, head: u16) {
    let Some(mut v) = sm.vertices.first().copied() else {
        return;
    };
    let start = sm.vertices.len() as u32;
    v.joints = [head, 0, 0, 0];
    v.weights = [1.0, 0.0, 0.0, 0.0];
    v.pos = Vec3::new(0.0, lm.mouth_y - 0.007, lm.mouth_z - 0.054);
    v.normal = Vec3::Z;
    let center = v.pos;
    sm.vertices.push(v);
    for j in 0..32 {
        let (s, c) = (TAU * j as f32 / 32.0).sin_cos();
        v.pos = center + Vec3::new(0.031 * c, 0.027 * s, 0.012);
        sm.vertices.push(v);
        sm.indices
            .extend([start, start + 1 + j, start + 1 + (j + 1) % 32]);
    }
    for _ in 0..33 {
        sm.seam_weld_groups.push(sm.weld_group_count);
        sm.weld_group_count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;
    use super::*;

    #[test]
    fn cheeks_only_lose_their_corners_and_leave_the_features_alone() {
        let asset = asset("female");
        let lm = asset.face_landmarks;
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, lm.eye_l.y + y, z);
        for still in [
            lm.eye_l,
            lm.nose_tip,
            Vec3::new(0.0, lm.mouth_y, lm.mouth_z),
            at(0.074, 0.0, -0.02),
            at(0.03, -0.20, 0.04),
        ] {
            assert!(cheeks(still, &lm).length() < 1e-5, "{still}");
        }
        // The corner of the jaw goes in, on both sides alike.
        let corner = at(0.066, -0.066, 0.055);
        let [l, r] = [1.0, -1.0].map(|s| cheeks(corner * Vec3::new(s, 1.0, 1.0), &lm));
        assert!(l.x < -0.002 && l.y == 0.0, "{l}");
        assert_eq!(r, l * Vec3::new(-1.0, 1.0, 1.0));
        // Nothing grows by more than a fraction of a millimetre.
        for i in 0..400 {
            let (a, b) = (i % 20, i / 20);
            let p = at(0.003 * a as f32 + 0.02, 0.04 - 0.0075 * b as f32, 0.05);
            assert!(cheeks(p, &lm).x < 0.0007, "{p}");
        }
    }
}
