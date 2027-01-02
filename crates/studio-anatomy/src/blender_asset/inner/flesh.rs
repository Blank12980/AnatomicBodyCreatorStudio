//! The body without its fat: a second cage under every vertex of the skin.
//! Muscles are laid on it and follow it into every pose. It moves with the
//! sliders for muscles, and the skin above it holds it in.
use super::{
    bones::Part,
    canon::Chart,
    couture::solid::Solid as Head,
    is_finger, is_lining, share_out,
    shell::Shell,
    smoothstep01,
    stump::{Dome, Net},
    Body, BoneRole, CharacterGender, Ease, Mat4, SculptedBone, SculptedSubmesh, Vec3, HANDS,
};
use crate::blender_asset::{fascia::evened, skin_pos_nor};

/// Least way between the skin and the flesh, metres.
const SKIN: f32 = 0.0024;

/// Where a vertex of a muscle lies on the cage.
#[derive(Clone, Copy, Debug)]
pub(in crate::blender_asset) struct Hold {
    pub corners: [u32; 3],
    pub share: [f32; 3],
    /// Way down from the faces of the cage, metres.
    pub sink: f32,
}

#[derive(Clone, Debug, Default)]
pub(in crate::blender_asset) struct Flesh {
    /// Places under the vertices of the skin at rest, and the way out there.
    rest: Vec<Vec3>,
    out: Vec<Vec3>,
    /// Way from there to the skin of the plain mannequin, and what that adds
    /// to the file.
    pad: Vec<f32>,
    pub shift: Vec<Vec3>,
    faces: Vec<[u32; 3]>,
    /// For every mesh of the model that lies on the cage, its vertices.
    pub holds: Vec<Vec<Hold>>,
}

/// The cage in a pose.
pub(in crate::blender_asset) struct Posed {
    pub at: Vec<Vec3>,
    out: Vec<Vec3>,
}

/// The skin of the plain mannequin, which the inner layers fill. Millimetres.
pub(super) struct Hide {
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub net: Net,
    /// The outside alone, without ears and the lining of the mouth.
    pub is_plain: Vec<bool>,
    /// What the plain mannequin adds to the skin of the file, metres.
    shift: Vec<Vec3>,
}

impl Hide {
    /// `shape` does what the sliders do when they stand at zero. The head of
    /// the file gives way to the one an adult mannequin wears.
    pub fn new(
        skin: &SculptedSubmesh,
        eye: f32,
        gender: CharacterGender,
        shape: impl Fn(&mut Vec<Vec3>),
    ) -> Self {
        let mut shaped: Vec<_> = skin.vertices.iter().map(|v| v.pos).collect();
        shape(&mut shaped);
        let shift = shaped
            .iter()
            .zip(&skin.vertices)
            .map(|(p, v)| *p - v.pos)
            .collect();
        let is_ear = |i: usize| skin.ear_mask.get(i).is_some_and(|&w| w > 0.02);
        let plain = skin
            .vertices
            .iter()
            .enumerate()
            .map(|(i, v)| !is_ear(i) && !is_lining(v));
        let is_plain: Vec<_> = plain.collect();
        let head = Head::new(gender);
        let eye = Vec3::Y * eye;
        let points = shaped.iter().zip(&is_plain).map(|(p, &plain)| {
            let p = *p * 1000.0;
            let share = Head::share(p - eye);
            if share <= 0.0 || !plain || p.x.abs() > 110.0 {
                return p;
            }
            p.lerp(head.project(p - eye) + eye, share)
        });
        let points: Vec<_> = points.collect();
        let place = |i: u32| skin.seam_weld_groups[i as usize] as usize;
        let mut sum = vec![Vec3::ZERO; skin.weld_group_count as usize];
        for t in skin.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| points[i as usize]);
            let area = (b - a).cross(c - a);
            for &i in t {
                sum[place(i)] += area;
            }
        }
        let normals = (0..points.len() as u32).map(|i| sum[place(i)].normalize_or(Vec3::Y));
        Self {
            normals: normals.collect(),
            net: Net::new(skin),
            points,
            is_plain,
            shift,
        }
    }

    /// Way of every vertex down to the bones under it, less than the skin is
    /// thick.
    pub fn room(&self, skin: &SculptedSubmesh, surface: &Shell, bones: &[Part]) -> Vec<f32> {
        /// Bones deeper than this are out of reach of the sliders.
        const DEEP: f32 = 24.0;
        let place = |i: u32| skin.seam_weld_groups[i as usize] as usize;
        // Hands, feet and head keep their form under all sliders.
        let is_soft = |part: &&Part| {
            let ends = ["Head", "Jaw", "Hand", "Foot", "Toes"];
            !ends.iter().any(|end| part.joint.starts_with(end)) && !is_finger(&part.joint)
        };
        let bones: Vec<_> = bones.iter().filter(is_soft).collect();
        let above = share_out(&bones, HANDS, |part| {
            let mut above = Vec::new();
            for q in &part.mesh.points {
                let Some((depth, out)) = surface.depth_within(*q, 44.0) else {
                    continue;
                };
                if depth > DEEP {
                    continue;
                }
                // The next places around it carry the skin over the bone.
                surface.near(*q + out * depth, 20.0, |i, _, _| {
                    above.push((place(i), depth))
                });
            }
            above
        });
        let mut room = vec![f32::MAX; self.net.first.len()];
        for (place, depth) in above.into_iter().flatten() {
            room[place] = room[place].min((0.001 * depth - SKIN).max(0.0));
        }
        skin.seam_weld_groups
            .iter()
            .map(|&group| room[group as usize])
            .collect()
    }

    /// Way from the skin of the file to the head it gives way to, metres.
    pub fn head_way(&self, skin: &SculptedSubmesh) -> Vec<Vec3> {
        let places = self.points.iter().zip(&self.shift).zip(&skin.vertices);
        places
            .map(|((p, shift), v)| *p * 0.001 - v.pos - *shift)
            .collect()
    }

    /// Faces between places of the skin.
    pub fn faces(&self, skin: &SculptedSubmesh) -> Vec<[u32; 3]> {
        let first = |i: u32| self.net.first[skin.seam_weld_groups[i as usize] as usize];
        let faces = skin
            .indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]].map(first));
        faces
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .collect()
    }
}

/// Fat over the muscles: a piece of the skin that dives under them at its
/// rim. It shows as far as there is fat.
#[derive(Clone, Debug)]
pub(in crate::blender_asset) struct Pad {
    pub mesh: usize,
    /// Vertices of the skin over it, how far each is lifted, and the way to
    /// a rounder outside in metres.
    pub over: Vec<(u32, f32, Vec3)>,
    /// Lifted even without the help of the sliders.
    pub always: bool,
}

/// Fat and skin over the muscles in millimetres, women and men.
fn padding(role: BoneRole) -> [f32; 2] {
    use BoneRole::*;
    match role {
        Neck => [5.0, 4.6],
        UpperChest | ClavicleL | ClavicleR | ScapulaL | ScapulaR => [5.6, 4.6],
        Chest => [6.5, 5.0],
        UpperSpine => [7.6, 5.4],
        Spine => [9.0, 6.4],
        Hips | GluteL | GluteR => [10.5, 7.2],
        UpperArmL | UpperArmR | UpperArmTwistL | UpperArmTwistR => [5.8, 4.4],
        LowerArmL | LowerArmR => [4.4, 3.8],
        ForearmTwistL | ForearmTwistR => [3.6, 3.2],
        UpperLegL | UpperLegR | UpperLegTwistL | UpperLegTwistR => [7.6, 5.4],
        LowerLegL | LowerLegR => [4.6, 4.0],
        FootL | FootR | ToesL | ToesR => [3.0, 3.0],
        HandL | HandR | Other => [2.6, 2.6],
        BreastL | BreastR => [6.5, 5.0],
        _ => [6.0, 6.0],
    }
}

impl Flesh {
    pub fn under(
        skin: &SculptedSubmesh,
        hide: &Hide,
        bones: &[SculptedBone],
        chart: &Chart,
        gender: CharacterGender,
    ) -> Self {
        let sex = usize::from(gender == CharacterGender::Male);
        let role = |j: u16| {
            bones
                .get(usize::from(j))
                .map_or(BoneRole::Other, |b| b.role)
        };
        let place = |i: usize| skin.seam_weld_groups[i] as usize;
        let mut pads = vec![0.0; skin.weld_group_count as usize];
        let seats = bones
            .iter()
            .filter(|b| matches!(b.role, BoneRole::GluteL | BoneRole::GluteR));
        let seats: Vec<_> = seats.map(|b| b.head_rest * 1000.0).collect();
        for (i, v) in skin.vertices.iter().enumerate() {
            let own = v.joints.iter().zip(v.weights);
            let pad: f32 = own.map(|(&j, w)| padding(role(j))[sex] * w).sum();
            // The seat is padded most of all.
            let p = hide.points[i];
            let far = seats.iter().map(|s| {
                let d = (p - *s) / Vec3::new(62.0, 74.0, 90.0);
                (-d.length_squared()).exp()
            });
            let behind = smoothstep01((-p.z - 30.0) / 50.0);
            pads[place(i)] = pad + [9.0, 4.0][sex] * behind * far.fold(0.0, f32::max);
        }
        let net = &hide.net;
        net.blur(&mut pads, 6);
        let mut rest: Vec<_> = (0..hide.points.len())
            .map(|i| hide.points[i] - hide.normals[i] * pads[place(i)])
            .collect();
        let faces = hide.faces(skin);
        unfold(&mut rest, skin, hide, &faces);
        if gender == CharacterGender::Female {
            chest_wall(&mut rest, skin, hide, bones, chart);
        }
        let shell = Shell::new(rest.clone(), faces.clone());
        let out: Vec<_> = (0..rest.len())
            .map(|i| shell.normals[net.first[place(i)] as usize])
            .collect();
        let pad = (0..rest.len()).map(|i| {
            let up = hide.points[i] - rest[i];
            0.001 * up.dot(hide.normals[i]).min(up.dot(out[i])).max(0.0)
        });
        Self {
            pad: pad.collect(),
            rest: rest.iter().map(|p| *p * 0.001).collect(),
            out,
            shift: hide.shift.clone(),
            faces,
            holds: Vec::new(),
        }
    }

    /// The surface muscles are laid on, millimetres.
    pub fn shell(&self, hide: &Hide) -> Shell {
        let points = self.rest.iter().map(|p| *p * 1000.0).collect();
        let is_plain = |f: &&[u32; 3]| f.iter().all(|&i| hide.is_plain[i as usize]);
        Shell::new(
            points,
            self.faces.iter().filter(is_plain).copied().collect(),
        )
    }

    /// How far the cage rises under a vertex. Muscles grow as they like and
    /// take the skin along. Where the sliders draw the skin in and leave no
    /// room under it, the muscles get thinner as well.
    fn rise(&self, i: usize, ease: &Ease, normal: Vec3) -> f32 {
        let room = (ease.moved[i] - self.shift[i]).dot(normal) + self.pad[i] - SKIN;
        ease.growth[i] + room.min(0.0)
    }

    /// The least that the skin over a vertex has to rise for that.
    pub fn over(&self, i: usize, ease: &Ease, normal: Vec3) -> f32 {
        self.rise(i, ease, normal) + SKIN - self.pad[i]
    }

    /// Follows the skin into a pose.
    pub fn pose(
        &self,
        skin: &SculptedSubmesh,
        ease: &Ease,
        mats: &[Mat4],
    ) -> (Vec<Vec3>, Vec<Vec3>) {
        let mut rest = Vec::with_capacity(self.rest.len());
        let mut at = Vec::with_capacity(self.rest.len());
        for (i, v) in skin.vertices.iter().enumerate() {
            let p = self.rest[i] + self.out[i] * self.rise(i, ease, v.normal);
            rest.push(p);
            at.push(skin_pos_nor(p, v.normal, v, mats).0);
        }
        (rest, at)
    }

    /// Where fat may gather: over the belly, on the seat and, on a woman, in
    /// the breasts, for each the vertices of the skin over it.
    pub fn fat(
        &self,
        skin: &SculptedSubmesh,
        hide: &Hide,
        surface: &Shell,
        bones: &[SculptedBone],
        name: &str,
    ) -> Vec<(u32, f32, Vec3)> {
        let side = if name.ends_with(".R") { -1.0 } else { 1.0 };
        let joint = |role| bones.iter().find(|b: &&SculptedBone| b.role == role);
        let joint = |role| joint(role).map_or(Vec3::ZERO, |b| b.head_rest * 1000.0);
        let [hips, waist, chest] = [BoneRole::Hips, BoneRole::Spine, BoneRole::Chest].map(joint);
        let [breast, seat] = [BoneRole::BreastL, BoneRole::GluteL].map(joint);
        let round =
            |p: Vec3, at: Vec3, half: Vec3| smoothstep01((1.0 - ((p - at) / half).length()) / 0.34);
        let share = |i: usize| {
            let (p, n) = (hide.points[i], hide.normals[i]);
            let left = Vec3::new(p.x * side, p.y, p.z);
            if name.starts_with("Breast") {
                // What stands before the chest wall, up to the breastbone.
                let deep = p.distance(self.rest[i] * 1000.0);
                let at = Vec3::new(breast.x + 4.0, breast.y + 4.0, p.z);
                round(left, at, Vec3::new(80.0, 72.0, 1.0))
                    * smoothstep01((deep - 8.0) / 8.0)
                    * smoothstep01((left.x - 7.0) / 16.0)
                    * smoothstep01(p.z / 20.0)
            } else if name.starts_with("Glute") {
                let at = seat + Vec3::new(4.0, -8.0, -40.0);
                round(left, at, Vec3::new(76.0, 88.0, 90.0)) * smoothstep01((0.1 - n.z) / 0.4)
            } else {
                let at = Vec3::new(0.0, 0.95 * waist.y + 0.05 * hips.y, 40.0);
                let half = Vec3::new(1.34, 1.12, 0.9) * (chest.y - at.y).max(1.0);
                round(p, at, half) * smoothstep01((n.z + 0.1) / 0.5)
            }
        };
        let place = |i: usize| skin.seam_weld_groups[i] as usize;
        // Its rim runs even over the mesh.
        let mut shares: Vec<f32> = hide.net.first.iter().map(|&i| share(i as usize)).collect();
        hide.net.blur(&mut shares, 4);
        let shares: Vec<_> = (0..skin.vertices.len()).map(|i| shares[place(i)]).collect();
        // One more row around it is needed to dive.
        let mut is_over = vec![false; shares.len()];
        for t in skin.indices.chunks_exact(3) {
            if t.iter().any(|&i| shares[i as usize] > 0.0) {
                t.iter().for_each(|&i| is_over[i as usize] = true);
            }
        }
        // Fat is round where the skin has its finer forms.
        let over = (0..shares.len()).filter(|&i| is_over[i]);
        let over = over.map(|i| {
            // It never swells through the skin to get there.
            let (p, n) = (hide.points[i], hide.normals[i]);
            let round = surface.calm(p, n, 15.0) - p;
            let round = round - n * round.dot(n).max(0.0);
            (i as u32, shares[i], 0.001 * round)
        });
        over.collect()
    }

    /// The outside of a pad in the pose of the skin over it. `flesh` is the
    /// cage at rest, and `bend` what the joints did to it. There is none while
    /// it lies under the muscles.
    pub fn swell(
        &self,
        pad: &Pad,
        skin: &SculptedSubmesh,
        body: &Body,
        flesh: &[Vec3],
        bend: &[Vec3],
    ) -> Option<Vec<Vec3>> {
        /// Below the ground that the muscles lie on.
        const HIDDEN: f32 = 0.009;
        let mut shows = false;
        let points = pad.over.iter().map(|&(i, share, round)| {
            let i = i as usize;
            let v = &skin.vertices[i];
            let ease = &body.ease;
            // Soft tissue that swings is no fatter for it.
            let swung = ease.swung.get(i).copied().unwrap_or_default();
            let fat = (ease.moved[i] - swung - self.shift[i]).dot(v.normal);
            let filled = if pad.always {
                1.0
            } else {
                smoothstep01((fat - 0.001) / 0.007)
            };
            shows |= share * filled > 0.3;
            let under = flesh[i] - self.out[i] * HIDDEN;
            // Right under the skin, however even that is.
            let up = ease.imprint[i] * evened(1.0) - SKIN;
            let over = v.pos + ease.moved[i] + round + v.normal * up;
            let p = under.lerp(over, share * filled);
            skin_pos_nor(p, v.normal, v, body.mats).0 + bend[i]
        });
        let points: Vec<_> = points.collect();
        shows.then_some(points)
    }

    /// Closes the cage in its pose, ready to carry the muscles. The skin of a
    /// lost limb is drawn together at the pole of the dome over the stump.
    pub fn settle(&self, skin: &SculptedSubmesh, at: Vec<Vec3>, domes: &[Dome]) -> Posed {
        let mut sum = vec![Vec3::ZERO; skin.weld_group_count as usize];
        let place = |i: u32| skin.seam_weld_groups[i as usize] as usize;
        for face in &self.faces {
            let [a, b, c] = face.map(|i| at[i as usize]);
            let area = (b - a).cross(c - a);
            for &i in face {
                sum[place(i)] += area;
            }
        }
        let out = skin.seam_weld_groups.iter().zip(&at).map(|(&g, p)| {
            let out = sum[g as usize].normalize_or(Vec3::Y);
            domes.iter().fold(out, |out, dome| dome.even(*p, out))
        });
        Posed {
            out: out.collect(),
            at,
        }
    }
}

impl Posed {
    pub fn place(&self, hold: &Hold) -> Vec3 {
        let mix = |of: &[Vec3]| -> Vec3 {
            let parts = hold.corners.iter().zip(hold.share);
            parts.map(|(&i, share)| of[i as usize] * share).sum()
        };
        mix(&self.at) - mix(&self.out).normalize_or(Vec3::Y) * hold.sink
    }
}

/// Between the thighs and in other narrow places the cage would turn inside
/// out. It is drawn smooth there until no face looks back into the body.
fn unfold(rest: &mut [Vec3], skin: &SculptedSubmesh, hide: &Hide, faces: &[[u32; 3]]) {
    let place = |i: u32| skin.seam_weld_groups[i as usize] as usize;
    let net = &hide.net;
    let mut at: Vec<Vec3> = net.first.iter().map(|&i| rest[i as usize]).collect();
    let flat = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a);
    for _ in 0..60 {
        let mut turned: Vec<usize> = Vec::new();
        for face in faces {
            let places = face.map(place);
            let now = flat(places.map(|p| at[p]));
            let was = flat(face.map(|i| hide.points[i as usize]));
            if now.dot(was) < 0.2 * now.length() * was.length() {
                turned.extend(places);
            }
        }
        if turned.is_empty() {
            break;
        }
        turned.sort_unstable();
        turned.dedup();
        for p in turned {
            let near = &net.near[p];
            let mean = near.iter().map(|&q| at[q]).sum::<Vec3>() / near.len().max(1) as f32;
            at[p] = at[p].lerp(mean, 0.6);
        }
    }
    for (q, &group) in rest.iter_mut().zip(&skin.seam_weld_groups) {
        *q = at[group as usize];
    }
}

/// The ribs and the chest muscle under the breasts. They span from the
/// breastbone to the sides, the way they do on any chest.
fn chest_wall(
    rest: &mut [Vec3],
    skin: &SculptedSubmesh,
    hide: &Hide,
    bones: &[SculptedBone],
    chart: &Chart,
) {
    let net = &hide.net;
    let anchor = bones.iter().find(|b| b.role == BoneRole::BreastL);
    let Some(anchor) = anchor.map(|b| b.head_rest * 1000.0) else {
        return;
    };
    let place = |i: usize| skin.seam_weld_groups[i] as usize;
    let count = net.first.len();
    let at = |p: usize| hide.points[net.first[p] as usize];
    let share = |p: Vec3| {
        let d = [(p.x.abs() - anchor.x) / 74.0, (p.y - anchor.y + 6.0) / 78.0];
        let front = smoothstep01((p.z - 6.0) / 26.0);
        front * smoothstep01((1.34 - d[0].hypot(d[1])) / 0.42)
    };
    let shares: Vec<_> = (0..count).map(|p| share(at(p))).collect();
    // The mesh of the breasts is laid out evenly over the wall.
    let mut wall: Vec<Vec3> = (0..count).map(at).collect();
    let inside: Vec<_> = (0..count).filter(|&p| shares[p] > 0.0).collect();
    for _ in 0..160 {
        for &p in &inside {
            let near = &net.near[p];
            let mean = near.iter().map(|&q| wall[q]).sum::<Vec3>() / near.len().max(1) as f32;
            wall[p] = wall[p].lerp(mean, 0.9 * shares[p]);
        }
    }
    // The breastbone in the middle and the flank beside the arm, by height.
    const STEP: f32 = 6.0;
    let floor = anchor.y - 150.0;
    let trunk = chart.trunk.body.iter().zip(&chart.trunk.owned);
    let trunk: Vec<Vec3> = trunk.filter(|(_, &own)| own).map(|(p, _)| *p).collect();
    let spans: Vec<[f32; 2]> = (0..50)
        .map(|k| {
            let y = floor + k as f32 * STEP;
            let (mut sum, mut total, mut side) = (0.0, 1e-6, 0.0_f32);
            for b in trunk.iter().filter(|b| (b.y - y).abs() < 26.0) {
                if b.z > 0.0 && b.x.abs() < 9.0 {
                    let w = (-((b.y - y) / 11.0).powi(2) - (b.x / 5.0).powi(2)).exp();
                    sum += w * b.z;
                    total += w;
                }
                if b.z.abs() < 24.0 {
                    side = side.max(b.x.abs() - 0.6 * (b.y - y).abs());
                }
            }
            [sum / total, side]
        })
        .collect();
    for &p in &inside {
        let q = wall[p];
        let y = q.y;
        let k = ((y - floor) / STEP).clamp(0.0, 48.9);
        let [lower, upper] = [spans[k as usize], spans[k as usize + 1]];
        let [front, side] = [0, 1].map(|i| lower[i] + (upper[i] - lower[i]) * k.fract());
        let t = (q.x.abs() / (side + 3.0)).min(0.985);
        let arch = (1.0 - t.powf(2.5)).powf(1.0 / 2.5);
        // The chest muscle is thickest above the breasts.
        let d = Vec3::new((q.x.abs() - 62.0) / 40.0, (y - anchor.y - 44.0) / 46.0, 0.0);
        let muscle = 8.0 * (-d.length_squared()).exp();
        let z = -6.0 + (front + 6.0) * arch + muscle - 6.0;
        wall[p].z = z;
    }
    for (i, q) in rest.iter_mut().enumerate() {
        let p = place(i);
        if shares[p] > 0.0 {
            // Never above the skin it came from.
            let mut to = wall[p];
            to.z = to.z.min(at(p).z - 6.0);
            *q = q.lerp(to, shares[p]);
        }
    }
}
