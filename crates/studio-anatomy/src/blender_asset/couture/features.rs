//! Features of the two adult faces: nose, sockets, cheekbones, lips and chin
//! in relief over the plain solid, and the way the control mesh is brought
//! onto it. Millimetres of the head, the eye line is zero.
use super::super::{CharacterGender, SculptedCharacterAsset, SculptedSubmesh};
use super::nose::Nose;
use super::solid::Solid;
use super::visage::{
    bell, curve, fit_muzzle, neighbours, ramp, relax, skin_uv, Mask, Orbit, Visage, Zone, MOUTH_TOP,
};
use super::{Vec2, Vec3};
use CharacterGender::{Female, Male};

/// Everything that rises from or sinks into the solid.
pub(super) fn relief(gender: CharacterGender, p: Vec2) -> f32 {
    let (x, y) = (p.x.abs(), p.y);
    let (rise, width) = Nose::of(Mask::Adult(gender)).ridge(y);
    let ridge = rise * bell(x / width, 0.0);
    match gender {
        Female => {
            let wings = 2.2 * bell((x - 8.0) / 3.8, (y + 36.6) / 4.6)
                - 0.5 * bell((x - 13.4) / 3.0, (y + 37.0) / 5.0)
                - 0.7 * bell((x - 4.6) / 2.6, (y + 42.4) / 1.9);
            let socket = 3.4 * bell((x - 18.0) / 8.0, (y + 0.5) / 9.0)
                + 1.8 * bell((x - 37.0) / 18.0, (y - 1.0) / 11.0);
            let brow = 1.5 * bell((x - 29.0) / 17.0, (y - 19.0) / 7.0);
            let cheek = 2.6 * bell((x - 41.0) / 15.0, (y + 24.0) / 12.0)
                - 1.5 * bell((x - 45.0) / 11.0, (y + 51.0) / 13.0);
            let mouth = 1.5 * bell(x / 21.0, (y + 54.0) / 11.0)
                - 0.8 * bell((x - 18.6) / 4.2, (y + 58.0) / 4.6)
                - 0.7 * bell(x / 2.2, (y + 48.4) / 3.8)
                - 1.3 * bell(x / 11.0, (y + 67.4) / 3.2);
            let bow = 0.7 * bell(x / 2.6, 0.0);
            let lips = 2.0 * bell(x / 11.0, (y + 55.0 + bow) / 2.2)
                + 2.7 * bell(x / 9.4, (y + 61.0) / 2.9);
            let chin = 2.4 * bell(x / 12.5, (y + 82.0) / 8.5);
            ridge + wings - socket + brow + cheek + mouth + lips + chin
        }
        Male => {
            let wings = 3.2 * bell((x - 10.6) / 4.0, (y + 40.0) / 4.8)
                - 1.1 * bell((x - 15.6) / 2.8, (y + 38.5) / 5.4)
                - 1.0 * bell((x - 5.6) / 2.6, (y + 44.6) / 2.0);
            let socket = 4.4 * bell((x - 19.5) / 8.5, (y + 0.5) / 8.5)
                + 2.8 * bell((x - 38.0) / 18.0, (y - 0.5) / 10.0);
            let brow = 3.4 * bell((x - 27.0) / 19.0, (y - 14.0) / 6.5);
            let cheek = 2.6 * bell((x - 46.0) / 14.0, (y + 22.0) / 11.0)
                - 2.6 * bell((x - 48.0) / 12.0, (y + 50.0) / 15.0);
            let mouth = 1.2 * bell(x / 24.0, (y + 56.0) / 12.0)
                - 0.8 * bell((x - 22.0) / 4.4, (y + 59.4) / 5.0)
                - 0.6 * bell(x / 2.4, (y + 50.5) / 3.6)
                - 1.4 * bell(x / 13.0, (y + 69.0) / 3.6);
            let lips =
                1.1 * bell(x / 12.5, (y + 57.0) / 2.0) + 1.8 * bell(x / 11.0, (y + 62.4) / 2.7);
            let chin =
                3.0 * bell(x / 17.0, (y + 87.0) / 9.5) - 0.8 * bell(x / 2.2, (y + 88.0) / 6.0);
            ridge + wings - socket + brow + cheek + mouth + lips + chin
        }
    }
}

/// Heights of an adult face and of the shared paint that belongs there.
pub(super) fn paint(gender: CharacterGender, p: Vec2) -> Vec2 {
    let (tall, wide): (&[_], &[_]) = match gender {
        Female => (
            &[
                (96.0, 96.0),
                (60.0, 60.0),
                (20.0, 21.0),
                (-3.0, -4.0),
                (-22.0, -21.0),
                (-36.0, -33.0),
                (-42.8, -39.6),
                (-48.6, -47.4),
                (-52.8, -54.0),
                (-57.6, -57.2),
                (-64.4, -61.7),
                (-67.4, -64.6),
                (-80.0, -73.0),
                (-98.0, -84.0),
                (-120.0, -100.0),
            ],
            &[
                (60.0, 1.0),
                (10.0, 1.10),
                (-26.0, 1.09),
                (-40.0, 0.96),
                (-50.0, 0.76),
                (-66.0, 0.76),
                (-82.0, 0.94),
                (-98.0, 1.0),
            ],
        ),
        Male => (
            &[
                (96.0, 96.0),
                (60.0, 60.0),
                (18.0, 21.0),
                (-3.0, -4.0),
                (-22.0, -20.0),
                (-37.0, -33.0),
                (-45.0, -39.6),
                (-51.0, -47.4),
                (-55.6, -54.0),
                (-59.0, -57.2),
                (-65.4, -61.7),
                (-69.0, -64.6),
                (-84.0, -73.0),
                (-104.0, -84.0),
                (-126.0, -100.0),
            ],
            &[
                (60.0, 1.0),
                (10.0, 1.05),
                (-26.0, 1.0),
                (-42.0, 0.86),
                (-52.0, 0.62),
                (-68.0, 0.62),
                (-86.0, 0.86),
                (-104.0, 0.94),
            ],
        ),
    };
    Vec2::new(p.x * curve(wide, p.y), curve(tall, p.y))
}

/// The lower face of the control mesh is long. Its features move up to where
/// the sculpture has them, the throat follows and fades out at its foot.
fn raise(gender: CharacterGender, p: Vec3) -> f32 {
    let points: &[_] = match gender {
        Female => &[
            (30.0, 0.0),
            (0.0, 0.0),
            (-20.0, 0.6),
            (-38.0, 2.2),
            (-46.0, 3.7),
            (-63.0, 5.6),
            (-85.0, 7.2),
            (-106.0, 8.8),
            (-116.0, 7.6),
            (-135.0, 3.0),
            (-152.0, 0.0),
        ],
        Male => &[
            (30.0, 0.0),
            (0.0, 0.0),
            (-20.0, 0.2),
            (-38.0, 0.8),
            (-46.0, 1.0),
            (-60.2, 1.2),
            (-85.0, 3.4),
            (-110.0, 6.0),
            (-120.0, 5.4),
            (-138.0, 2.4),
            (-156.0, 0.0),
        ],
    };
    curve(points, p.y) * ramp(-24.0, 34.0, p.z)
}

impl Visage {
    /// Brings the control mesh of an adult mannequin onto its solid.
    pub(in crate::blender_asset) fn mature(asset: &SculptedCharacterAsset) -> Option<Self> {
        let gender = asset.gender;
        let mask = Mask::Adult(gender);
        let solid = Solid::new(gender);
        let is_body = |s: &&SculptedSubmesh| s.material_id == 7 && !s.quads.is_empty();
        let body = asset.submeshes.iter().find(is_body)?;
        let origin = Vec3::new(0.0, asset.face_landmarks.eye_l.y, 0.0);
        let points: Vec<_> = body
            .vertices
            .iter()
            .map(|v| (v.pos - origin) * 1000.0)
            .collect();
        let near: Vec<bool> = points
            .iter()
            .map(|p| p.y > -164.0 && p.x.abs() < if p.y > -126.0 { 110.0 } else { 88.0 })
            .collect();
        let mouth = Vec2::new(0.0, (asset.face_landmarks.mouth_y - origin.y) * 1000.0);
        let lining = Self::linings(&points, body);
        let muzzle = fit_muzzle(&points, body, &near, &lining, mouth);

        let ear = |i: usize| body.ear_mask.get(i).copied().unwrap_or_default();
        let mut shape: Vec<_> = points
            .iter()
            .zip(&near)
            .map(|(&p, &near)| p + Vec3::Y * if near { raise(gender, p) } else { 0.0 })
            .collect();
        let mut weight = vec![0.0f32; points.len()];
        for i in 0..points.len() {
            if near[i] && ear(i) < 0.02 && !lining[i] {
                let w = Solid::share(points[i]);
                shape[i] = shape[i].lerp(solid.project(shape[i]), w);
                weight[i] = w;
            }
        }
        even_out(&mut shape, &weight, body, solid);

        // Rims of the eye openings and nostrils spread out over the front.
        let mut pinned = vec![0.0f32; points.len()];
        let hollow = relax(&mut shape, &mut pinned, body, &near, &lining, &zones(mask));
        for (i, p) in shape.iter_mut().enumerate() {
            if !near[i] || ear(i) >= 0.02 {
                continue;
            }
            let q = p.truncate();
            if lining[i] && points[i].y < MOUTH_TOP {
                let detail = points[i].z - muzzle.at(points[i].truncate());
                let deeper = 2.5 * ramp(0.5, -2.5, detail) + 3.5 * ramp(-59.0, -63.5, q.y);
                p.z = points[i].z + Self::lift(mask, muzzle, points[i].truncate(), q) - deeper;
                if detail < -3.0 {
                    *p = inside(solid, *p);
                }
                continue;
            }
            let sunk = lining[i] || hollow[body.seam_weld_groups[i] as usize];
            if pinned[i] > 0.0 || sunk {
                p.z = mask.surface(q) - 7.0 * f32::from(sunk);
                continue;
            }
            let front = ramp(18.0, 48.0, p.z) * ramp(-104.0, -90.0, p.y);
            let lips = (q - mask.lips()) / Vec2::new(23.0, 10.0);
            let lips = 1.0 - ramp(1.0, 1.5, lips.length());
            let detail = (points[i].z - muzzle.at(points[i].truncate())).min(6.0);
            p.z += front * (relief(gender, q) + 0.55 * detail * lips);
        }
        follow(&mut shape, &points, body, &|i| near[i] && ear(i) >= 0.02);

        // Flat coordinates reach further than the paint, which fades out in
        // the shading. No seam of the skin can show through that way.
        let anchors = &asset.face_uv_anchors;
        let uv = shape
            .iter()
            .zip(&near)
            .map(|(p, &near)| {
                let w = ramp(-12.0, 2.0, p.z) * ramp(-150.0, -136.0, p.y) * ramp(112.0, 100.0, p.y);
                let flat = skin_uv(anchors, mask.paint(p.truncate()));
                (flat, w * f32::from(near))
            })
            .collect();
        let front = shape
            .iter()
            .map(|p| ramp(8.0, 40.0, p.z) * ramp(-100.0, -84.0, p.y) * ramp(92.0, 60.0, p.y))
            .collect();
        Some(Self {
            mask,
            offset: shape
                .iter()
                .zip(&points)
                .map(|(a, b)| (*a - *b) * 0.001)
                .collect(),
            origin,
            clean: shape.iter().map(|p| *p * 0.001 + origin).collect(),
            uv,
            front,
            orbit: Orbit::new(mask),
            rim: super::mouth::Rim::find(&points, body, mouth),
        })
    }

    /// Offset of a control vertex in bind space.
    pub(in crate::blender_asset) fn offset(&self, index: usize) -> Vec3 {
        self.offset[index]
    }

    /// Lays the shared paint over the front of the face. Returns the texture
    /// coordinate and the share of the paint in the shading.
    pub(in crate::blender_asset) fn repaint(&self, index: usize, uv: Vec2) -> (Vec2, f32) {
        let (flat, w) = self.uv[index];
        (uv.lerp(flat, w), self.front[index])
    }
}

/// The jaw is slimmer than the one the mouth was made for. Keeps a point of
/// the mouth at least 5 mm below the skin.
fn inside(solid: Solid, mut p: Vec3) -> Vec3 {
    for _ in 0..12 {
        let (d, slope) = solid.distance(p);
        if d < -5.0 {
            break;
        }
        p -= slope * (d + 5.1).min(6.0);
    }
    p
}

fn zones(mask: Mask) -> Vec<Zone> {
    // The nostril with the fold of the wing over it.
    let (nostril, fold) = match mask {
        Mask::Adult(Male) => (Vec2::new(7.8, -41.6), Vec2::new(8.4, 6.6)),
        _ => (Vec2::new(6.8, -39.6), Vec2::new(7.4, 6.0)),
    };
    [1.0f32, -1.0]
        .into_iter()
        .flat_map(|s| {
            let side = Vec2::new(s, 1.0);
            [
                Zone {
                    at: mask.eye() * side,
                    size: Vec2::new(26.0, 19.0),
                    // Well behind the drawn eye, whose sheet is narrower.
                    rim: 0.28,
                },
                Zone {
                    at: nostril * side,
                    size: fold,
                    rim: 0.14,
                },
            ]
        })
        .collect()
}

/// Spreads the control vertices of skull, jaw and neck evenly over the solid.
fn even_out(shape: &mut [Vec3], weight: &[f32], body: &SculptedSubmesh, solid: Solid) {
    let groups = &body.seam_weld_groups;
    let count = body.weld_group_count as usize;
    let mut at = vec![Vec3::ZERO; count];
    let mut free = vec![0.0f32; count];
    for (i, p) in shape.iter().enumerate() {
        let g = groups[i] as usize;
        at[g] = *p;
        // Eyes, nose and lips keep the loops that were modelled for them.
        let features = ramp(56.0, 74.0, p.z) * ramp(-80.0, -70.0, p.y) * ramp(30.0, 20.0, p.y);
        free[g] = weight[i] * (1.0 - features) * ramp(100.0, 70.0, p.y);
    }
    let ring = neighbours(body, |g| free[g] > 0.0);
    for _ in 0..10 {
        let next: Vec<_> = (0..count)
            .map(|g| {
                let n = &ring[g];
                if n.is_empty() {
                    return at[g];
                }
                let step = n.iter().map(|&k| at[k]).sum::<Vec3>() / n.len() as f32 - at[g];
                let out = solid.distance(at[g]).1.normalize_or_zero();
                at[g] + (step - out * step.dot(out)) * (0.45 * free[g])
            })
            .collect();
        at = next;
    }
    for (i, p) in shape.iter_mut().enumerate() {
        let g = groups[i] as usize;
        if free[g] > 0.0 {
            *p = p.lerp(solid.project(at[g]), smooth(free[g]));
        }
    }
}

fn smooth(w: f32) -> f32 {
    super::super::smoothstep01(w * 2.0)
}

/// Parts that keep their own shape travel with the skin around them.
fn follow(
    shape: &mut [Vec3],
    points: &[Vec3],
    body: &SculptedSubmesh,
    rider: &dyn Fn(usize) -> bool,
) {
    let groups = &body.seam_weld_groups;
    let count = body.weld_group_count as usize;
    let mut shift = vec![Vec3::ZERO; count];
    let mut rides = vec![false; count];
    for (i, p) in shape.iter().enumerate() {
        let g = groups[i] as usize;
        rides[g] |= rider(i);
        shift[g] = *p - points[i];
    }
    let ring = neighbours(body, |g| rides[g]);
    let riders: Vec<_> = (0..count).filter(|&g| !ring[g].is_empty()).collect();
    // Start from the mean of the skin that the riders touch.
    let (mut sum, mut n) = ([Vec3::ZERO; 2], [0.0f32; 2]);
    let mut place = vec![0usize; count];
    for (i, p) in points.iter().enumerate() {
        place[groups[i] as usize] = usize::from(p.x < 0.0);
    }
    for &g in &riders {
        for &k in ring[g].iter().filter(|&&k| !rides[k]) {
            sum[place[g]] += shift[k];
            n[place[g]] += 1.0;
        }
    }
    for &g in &riders {
        shift[g] = sum[place[g]] / n[place[g]].max(1.0);
    }
    for _ in 0..160 {
        for &g in &riders {
            shift[g] = ring[g].iter().map(|&k| shift[k]).sum::<Vec3>() / ring[g].len() as f32;
        }
    }
    for (i, p) in shape.iter_mut().enumerate() {
        let g = groups[i] as usize;
        if rides[g] {
            *p = points[i] + shift[g];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blender_asset::couture::{tests::asset, visage};

    #[test]
    fn paint_follows_the_adult_layout_in_order() {
        for gender in [Female, Male] {
            let mask = Mask::Adult(gender);
            let eye = mask.paint(mask.eye());
            assert!((eye - visage::EYE).length() < 1.6, "{eye}");
            let mut last = f32::MAX;
            for i in 0..190 {
                let y = mask.paint(Vec2::new(0.0, 90.0 - i as f32)).y;
                assert!(y < last, "{gender:?} at {}", 90 - i);
                last = y;
            }
        }
    }

    #[test]
    fn the_adult_profile_has_a_nose_lips_and_a_chin() {
        for (name, gender) in [("female", Female), ("male", Male)] {
            let asset = asset(name);
            let visage = Visage::mature(asset).unwrap();
            let mask = Mask::Adult(gender);
            let at = |y: f32| mask.surface(Vec2::new(0.0, y));
            let tip = at(-36.0);
            assert!(tip > at(-2.0) + 12.0 && tip > at(-50.0) + 10.0, "{tip}");
            assert!(at(-61.0) > at(-68.0) + 1.5, "lower lip over the hollow");
            assert!(at(-82.0) > at(-68.0) + 1.0, "chin over the hollow");
            // The mesh really reaches the sculpture, on both sides alike.
            let body = asset.submeshes.iter().find(|s| s.material_id == 7).unwrap();
            let eyes = asset.face_landmarks.eye_l.y;
            let top = body
                .vertices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.pos.y > eyes - 0.1)
                .map(|(i, v)| (v.pos + visage.offset(i)).z * 1000.0)
                .fold(0.0, f32::max);
            assert!((top - tip).abs() < 3.0, "{top} {tip}");
        }
    }
}
