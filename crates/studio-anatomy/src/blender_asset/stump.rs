//! Limbs that end early. Skin beyond the cut is bent over into a round end, so
//! everything bound to it comes along and the surface stays closed. The cut is
//! a smooth line over the surface and not a row of the mesh, and the end is
//! rounded in the pose, from the skin that is really there.
use super::{
    skeleton::below, smoothstep01, BoneRole, CausalDeformParams, EvaluatedVertex, LimbState, Quat,
    SculptedCharacterAsset, SculptedSubmesh, SubmeshLayer, Vec3,
};
use std::f32::consts::TAU;
use std::sync::OnceLock;

/// Way before the cut in which the narrow forms of the body fade, metres.
const CALM: f32 = 0.022;
/// Skin farther from the cut than this lies at the pole of any end.
const FAR: f32 = 0.26;
/// How much lower a round end is at its pole than the curves that lead there.
/// It is level there, or the refined skin around it would leave a tip.
const LEVEL: f32 = 0.125;

/// Every limb with its end at the elbow or the knee, and at the trunk. They
/// are shaped on first use.
#[derive(Clone, Debug, Default)]
pub(super) struct Ends([[OnceLock<Option<End>>; 2]; 4]);

/// One end of a limb.
#[derive(Clone, Debug)]
pub(super) struct End {
    /// Bones that are gone with the limb, and the one they follow instead.
    pub gone: Vec<usize>,
    pub lead: usize,
    /// Places where the cut crosses the mesh, in order around the limb.
    rim: Vec<Crossing>,
    /// Vertices beyond the cut.
    bent: Vec<Bent>,
    /// What is left of the narrow forms at every vertex of the mesh.
    calm: Vec<f32>,
    /// The side the round end faces, at rest.
    axis: Vec3,
    /// Height of the round end against the radius of the cut.
    height: f32,
}

/// A place on an edge from the skin that stays to the skin that goes.
#[derive(Clone, Copy, Debug)]
struct Crossing {
    ends: [u32; 2],
    share: f32,
}

#[derive(Clone, Copy, Debug)]
struct Bent {
    vertex: u32,
    /// The crossing before it and the share of the next one.
    at: u32,
    mix: f32,
    /// Way from the cut to the pole, one at the pole.
    way: f32,
}

/// The round end in a pose.
pub(super) struct Dome {
    /// Cubic curves from the cut to the pole.
    lines: Vec<[Vec3; 4]>,
    centre: Vec3,
    axis: Vec3,
    /// Of the cut.
    radius: f32,
    /// Where the curves meet over the centre.
    top: f32,
}

/// The mesh with its seams closed.
pub(super) struct Net {
    /// A vertex at every place.
    pub first: Vec<u32>,
    at: Vec<Vec3>,
    pub near: Vec<Vec<usize>>,
}

fn point([a, b, c, d]: [Vec3; 4], t: f32) -> Vec3 {
    let s = 1.0 - t;
    a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
}

fn length(line: [Vec3; 4]) -> f32 {
    const STEPS: usize = 12;
    let at = |k: usize| point(line, k as f32 / STEPS as f32);
    (0..STEPS).map(|k| at(k).distance(at(k + 1))).sum()
}

impl Net {
    pub fn new(skin: &SculptedSubmesh) -> Self {
        let count = skin.weld_group_count as usize;
        let mut first = vec![u32::MAX; count];
        for (i, &place) in (0u32..).zip(&skin.seam_weld_groups) {
            let first = &mut first[place as usize];
            *first = i.min(*first);
        }
        let mut near: Vec<Vec<usize>> = vec![Vec::with_capacity(4); count];
        for quad in &skin.quads {
            let at = quad.map(|i| skin.seam_weld_groups[i as usize] as usize);
            for k in 0..4 {
                let (a, b) = (at[k], at[(k + 1) % 4]);
                for (a, b) in [(a, b), (b, a)] {
                    if !near[a].contains(&b) {
                        near[a].push(b);
                    }
                }
            }
        }
        let at = first.iter().map(|&i| skin.vertices[i as usize].pos);
        Self {
            at: at.collect(),
            first,
            near,
        }
    }

    /// Lets every place take after its neighbours.
    pub fn blur(&self, field: &mut Vec<f32>, times: usize) {
        for _ in 0..times {
            let blurred = self.near.iter().zip(&*field).map(|(near, &own)| {
                let sum: f32 = near.iter().map(|&p| field[p]).sum();
                0.5 * (own + sum / near.len().max(1) as f32)
            });
            *field = blurred.collect();
        }
    }

    /// Way over the surface from places whose distance is known.
    fn spread(&self, way: &mut [f32], limit: f32) {
        let mut open: Vec<usize> = (0..way.len()).filter(|&p| way[p] < limit).collect();
        while !open.is_empty() {
            let mut next = Vec::new();
            for place in open {
                for &other in &self.near[place] {
                    let far = way[place] + self.at[place].distance(self.at[other]);
                    if far < way[other].min(limit) {
                        way[other] = far;
                        next.push(other);
                    }
                }
            }
            open = next;
        }
    }
}

impl SculptedCharacterAsset {
    /// The ends of a figure with these limbs, by the number of the limb.
    pub(super) fn ends(&self, limbs: [LimbState; 4]) -> impl Iterator<Item = (usize, &End)> {
        (0..4).filter_map(move |limb| {
            let whole = match limbs[limb] {
                LimbState::Full => return None,
                LimbState::Stump => false,
                LimbState::Absent => true,
            };
            let end = &self.ends.0[limb][usize::from(whole)];
            let end = end.get_or_init(|| End::shape(self, limb, whole));
            Some((limb, end.as_ref()?))
        })
    }

    /// What is left of the narrow forms of the body, nothing if all of them.
    pub(super) fn calm(&self, params: &CausalDeformParams) -> Vec<f32> {
        let mut out: Vec<f32> = Vec::new();
        for (_, end) in self.ends(params.limb_presence) {
            if out.is_empty() {
                out.clone_from(&end.calm);
            } else {
                for (left, own) in out.iter_mut().zip(&end.calm) {
                    *left *= own;
                }
            }
        }
        out
    }
}

impl End {
    /// Finds the cut near the edge of the set that the file has for it.
    fn shape(asset: &SculptedCharacterAsset, limb: usize, whole: bool) -> Option<Self> {
        use BoneRole::*;
        let is_skin =
            |sm: &&SculptedSubmesh| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7;
        let skin = asset.submeshes.iter().find(is_skin)?;
        let set = skin
            .stumps
            .iter()
            .find(|s| usize::from(s.limb_slot) == limb)?;
        let moved = if whole { &set.proximal } else { &set.distal };
        let bones = &asset.bones;
        let find = |role: BoneRole| bones.iter().position(|b| b.role == role);
        let [trunk, upper, twist, lower] = [
            [ClavicleL, UpperArmL, UpperArmTwistL, LowerArmL],
            [ClavicleR, UpperArmR, UpperArmTwistR, LowerArmR],
            [Hips, UpperLegL, UpperLegTwistL, LowerLegL],
            [Hips, UpperLegR, UpperLegTwistR, LowerLegR],
        ][limb]
            .map(find);
        let (trunk, upper, lower) = (trunk?, upper?, lower?);
        let along = |b: usize| (bones[b].tail_rest - bones[b].head_rest).try_normalize();
        let way = (bones[lower].head_rest - bones[upper].head_rest).try_normalize()?;
        let is_arm = limb < 2;
        // The end of a limb faces the way the limb went, a shoulder the side.
        let axis = match (is_arm, whole) {
            (true, true) => (along(trunk)? + 0.55 * way).try_normalize()?,
            _ => way,
        };

        let net = Net::new(skin);
        let place = |i: u32| skin.seam_weld_groups[i as usize] as usize;
        // The set ends in steps. What is left of it in a blur ends smoothly.
        let mut field = vec![-1.0; net.at.len()];
        for &(i, _) in moved {
            field[place(i)] = 1.0;
        }
        net.blur(&mut field, 14);
        let mut rim = Vec::new();
        for (goes, near) in net.near.iter().enumerate().filter(|(p, _)| field[*p] > 0.0) {
            for &stays in near.iter().filter(|&&p| field[p] <= 0.0) {
                rim.push(Crossing {
                    ends: [net.first[stays], net.first[goes]],
                    share: -field[stays] / (field[goes] - field[stays]),
                });
            }
        }
        if rim.len() < 8 {
            return None;
        }
        let at = |i: u32| skin.vertices[i as usize].pos;
        let mut far = vec![f32::MAX; net.at.len()];
        for c in &rim {
            let [a, b] = c.ends.map(at);
            for (end, share) in c.ends.into_iter().zip([c.share, 1.0 - c.share]) {
                let far = &mut far[place(end)];
                *far = far.min(share * a.distance(b));
            }
        }
        net.spread(&mut far, FAR);

        let crossed = |c: &Crossing| at(c.ends[0]).lerp(at(c.ends[1]), c.share);
        let centre = rim.iter().map(crossed).sum::<Vec3>() / rim.len() as f32;
        let side = axis.cross(Vec3::Z).try_normalize()?;
        let front = axis.cross(side);
        let angle = |p: Vec3| (p - centre).dot(front).atan2((p - centre).dot(side));
        let mut rim: Vec<_> = rim.iter().map(|c| (angle(crossed(c)), *c)).collect();
        rim.sort_by(|a, b| a.0.total_cmp(&b.0));
        let calm = (0..skin.vertices.len() as u32).map(|i| match place(i) {
            p if field[p] > 0.0 => 0.0,
            p => smoothstep01(far[p] / CALM),
        });
        let mut end = Self {
            gone: below(bones, if whole { upper } else { lower }),
            // The lower half of a thigh turns on its own.
            lead: if whole { trunk } else { twist.unwrap_or(upper) },
            rim: rim.iter().map(|r| r.1).collect(),
            bent: Vec::new(),
            calm: calm.collect(),
            axis,
            height: match (is_arm, whole) {
                (true, false) => 1.20,
                (false, false) => 1.10,
                (true, true) => 0.80,
                (false, true) => 0.92,
            },
        };
        let dome = end.dome(at, axis);
        let lengths: Vec<_> = dome.lines.iter().map(|&line| length(line)).collect();
        let lost = (0u32..).zip(&skin.vertices);
        let lost = lost.filter(|(i, _)| field[place(*i)] > 0.0);
        end.bent = lost
            .map(|(vertex, v)| {
                let angle = angle(v.pos);
                let next = rim.partition_point(|r| r.0 <= angle) % rim.len();
                let at = (next + rim.len() - 1) % rim.len();
                let step = (rim[next].0 - rim[at].0).rem_euclid(TAU);
                let mix = (angle - rim[at].0).rem_euclid(TAU) / step.max(1e-4);
                let mix = mix.clamp(0.0, 1.0);
                let length = lengths[at] + (lengths[next] - lengths[at]) * mix;
                Bent {
                    vertex,
                    at: at as u32,
                    mix,
                    way: (far[place(vertex)] / length).min(1.0),
                }
            })
            .collect();
        Some(end)
    }

    /// Vertices beyond the cut.
    pub fn lost(&self) -> impl Iterator<Item = u32> + '_ {
        self.bent.iter().map(|b| b.vertex)
    }

    /// The round end over the skin as it is now.
    fn dome(&self, at: impl Fn(u32) -> Vec3, axis: Vec3) -> Dome {
        let count = self.rim.len();
        let step = |k: usize, by: usize| (k + by) % count;
        let ends: Vec<_> = self.rim.iter().map(|c| c.ends.map(&at)).collect();
        let crossed = ends.iter().zip(&self.rim);
        let rim: Vec<_> = crossed.map(|([a, b], c)| a.lerp(*b, c.share)).collect();
        // Every stretch of the cut counts by its length.
        let stretches = || (0..count).map(|k| (rim[k], rim[step(k, 1)]));
        let around: f32 = stretches().map(|(a, b)| a.distance(b)).sum();
        let centre = stretches().map(|(a, b)| 0.5 * (a + b) * a.distance(b));
        let centre = centre.sum::<Vec3>() / around.max(1e-6);
        let flat = |p: Vec3| p - axis * p.dot(axis);
        let radius =
            stretches().map(|(a, b)| flat(0.5 * (a + b) - centre).length() * a.distance(b));
        let radius = radius.sum::<f32>() / around.max(1e-6);
        let top = self.height * radius / (1.0 - LEVEL);
        let pole = centre + axis * top;
        // The skin goes on the way it came.
        let along = |k: usize| rim[step(k, 1)] - rim[step(k, count - 1)];
        let crossings: Vec<_> = (0..count)
            .map(|k| along(k).cross(ends[k][1] - ends[k][0]))
            .collect();
        let slopes: Vec<_> = (0..count)
            .map(|k| {
                let near = crossings[step(k, count - 1)] + crossings[step(k, 1)];
                let normal = 2.0 * crossings[k] + near;
                normal.cross(along(k)).normalize_or(axis)
            })
            .collect();
        let lines = (0..count).map(|k| {
            let near = slopes[step(k, count - 1)] + slopes[step(k, 1)];
            let slope = (2.0 * slopes[k] + near).normalize_or(axis);
            let reach = 0.41 * rim[k].distance(pole);
            [
                rim[k],
                rim[k] + slope * reach,
                pole + flat(rim[k] - centre) * 0.60,
                pole,
            ]
        });
        Dome {
            lines: lines.collect(),
            centre,
            axis,
            radius,
            top,
        }
    }

    /// Rounds off a posed skin and tells where its lost vertices go. `turn`
    /// is how the bone that leads stands against the bind pose.
    pub fn close(&self, turn: Quat, at: impl Fn(u32) -> Vec3) -> (Dome, Vec<(u32, Vec3)>) {
        let dome = self.dome(at, turn * self.axis);
        let bent = self.bent.iter().map(|bent| {
            let at = bent.at as usize;
            let next = (at + 1) % dome.lines.len();
            let [a, b] = [at, next].map(|k| point(dome.lines[k], bent.way));
            let p = a.lerp(b, bent.mix);
            let rise = ((p - dome.centre).dot(dome.axis) / dome.top).max(0.0);
            let down = LEVEL * rise.powi(7) * dome.top;
            (bent.vertex, p - dome.axis * down)
        });
        let bent = bent.collect();
        (dome, bent)
    }
}

impl Dome {
    /// The way out at the pole, where many faces meet in one place.
    pub fn even(&self, at: Vec3, normal: Vec3) -> Vec3 {
        let near = 0.45 * self.radius;
        let pole = self.centre + self.axis * ((1.0 - LEVEL) * self.top);
        let far = at.distance_squared(pole);
        if far >= near * near {
            return normal;
        }
        let even = smoothstep01(1.4 * (1.0 - far.sqrt() / near));
        normal.lerp(self.axis, even).normalize_or(self.axis)
    }

    /// Light falls evenly on it.
    pub fn polish(&self, skin: &mut [EvaluatedVertex]) {
        for v in skin {
            v.normal = self.even(v.pos, v.normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;
    use super::super::{
        deform_sculpted_character, EvaluatedSculptedCharacter, EvaluatedSculptedSubmesh,
        MeshDetailLevel,
    };
    use super::*;

    const SIDES: [&str; 4] = ["L", "R", "L", "R"];

    fn draft(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> EvaluatedSculptedCharacter {
        deform_sculpted_character(asset, p, MeshDetailLevel::Draft)
    }

    fn skin(ch: &EvaluatedSculptedCharacter) -> &EvaluatedSculptedSubmesh {
        let is_skin = |sm: &&EvaluatedSculptedSubmesh| {
            sm.layer == SubmeshLayer::L3Body && sm.material_id == 7
        };
        ch.submeshes.iter().find(is_skin).unwrap()
    }

    fn figure() -> CausalDeformParams {
        CausalDeformParams {
            hair_style: 0,
            outfit_style: 0,
            ..Default::default()
        }
    }

    fn without(limb: usize, state: LimbState) -> CausalDeformParams {
        let mut p = figure();
        p.limb_presence[limb] = state;
        p
    }

    /// How often the skin winds around a point: one inside, zero outside.
    fn winding(skin: &EvaluatedSculptedSubmesh, p: Vec3) -> f32 {
        let solid = skin.indices.chunks_exact(3).map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| skin.vertices[t[k] as usize].pos - p);
            let (x, y, z) = (a.length(), b.length(), c.length());
            let below = x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y;
            2.0 * a.dot(b.cross(c)).atan2(below)
        });
        solid.sum::<f32>() / (2.0 * TAU)
    }

    #[test]
    fn skin_closes_in_a_round_end_over_every_lost_limb() {
        for sex in ["female", "male"] {
            let asset = asset(sex);
            let whole = draft(asset, &figure());
            let joint = |name: &str| {
                let i = asset.bones.iter().position(|b| b.name == name).unwrap();
                whole.pose.mats[i].transform_point3(asset.bones[i].head_rest)
            };
            for limb in 0..4 {
                let (near, far) = [("UpperArm", "Hand"), ("UpperLeg", "Foot")][limb / 2];
                let [root, tip] = [near, far].map(|bone| joint(&format!("{bone}.{}", SIDES[limb])));
                assert!(winding(skin(&whole), tip.lerp(root, 0.2)) > 0.9);
                for state in [LimbState::Stump, LimbState::Absent] {
                    let p = without(limb, state);
                    let ch = draft(asset, &p);
                    let skin = skin(&ch);
                    // No face is lost, so the surface is as closed as it was.
                    assert_eq!(skin.indices, super::tests::skin(&whole).indices);
                    let all = skin.vertices.iter();
                    assert!(all
                        .clone()
                        .all(|v| v.pos.is_finite() && v.normal.is_normalized()));
                    let label = format!("{sex} {limb} {state:?}");
                    // The limb ends below the elbow or the knee, if anywhere.
                    assert!(winding(skin, tip.lerp(root, 0.2)).abs() < 0.1, "{label}");
                    if state == LimbState::Stump {
                        assert!(winding(skin, root.lerp(tip, 0.25)) > 0.9, "{label}");
                    }
                    // What is beyond the cut lies over its end, round and
                    // without a tip.
                    let (_, end) = asset.ends(p.limb_presence).next().unwrap();
                    let at = |i: u32| skin.vertices[i as usize].pos;
                    let cut = end
                        .rim
                        .iter()
                        .map(|c| at(c.ends[0]).lerp(at(c.ends[1]), c.share));
                    let centre = cut.clone().sum::<Vec3>() / end.rim.len() as f32;
                    let radius = cut.map(|p| p.distance(centre)).fold(0.0, f32::max);
                    let far = end
                        .lost()
                        .map(|i| at(i).distance(centre))
                        .fold(0.0, f32::max);
                    assert!(
                        far < 1.15 * radius,
                        "{label}: {far} m from a cut of {radius} m"
                    );
                }
            }
        }
    }

    #[test]
    fn joints_that_are_gone_no_longer_move_the_skin() {
        let asset = asset("female");
        type Edit = fn(&mut CausalDeformParams);
        let edits: [(usize, Edit); 4] = [
            (0, |p| p.elbow_flex_deg = 120.0),
            (1, |p| p.finger_curl[1] = 1.0),
            (1, |p| p.action.elbow[1] = 90.0),
            (0, |p| p.hand_size = 0.8),
        ];
        for (limb, edit) in edits {
            let mut p = without(limb, LimbState::Stump);
            // Both elbows answer to one slider.
            p.limb_presence[1] = LimbState::Stump;
            let still = draft(asset, &p);
            edit(&mut p);
            let bent = draft(asset, &p);
            let moved = skin(&still).vertices.iter().zip(&skin(&bent).vertices);
            let moved = moved
                .map(|(a, b)| a.pos.distance(b.pos))
                .fold(0.0, f32::max);
            assert!(moved < 1e-5, "{limb}: {moved}");
        }
    }

    #[test]
    fn a_figure_keeps_its_height_when_it_loses_limbs() {
        for sex in ["female", "male"] {
            let asset = asset(sex);
            let whole = draft(asset, &figure());
            for state in [LimbState::Stump, LimbState::Absent] {
                let p = CausalDeformParams {
                    limb_presence: [state; 4],
                    ..figure()
                };
                let ch = draft(asset, &p);
                assert!((ch.total_height_m - whole.total_height_m).abs() < 1e-4);
                assert!((ch.eye_world_y - whole.eye_world_y).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn nothing_of_a_lost_limb_is_left_under_the_skin() {
        let arm = [
            "Radius",
            "Ulna",
            "Metacarpals",
            "Index_01",
            "Little_03",
            "Mus_Brachioradialis",
        ];
        let leg = [
            "Patella",
            "Tibia",
            "Fibula",
            "FootBones",
            "ToeBones",
            "Mus_Soleus",
        ];
        let asset = asset("male");
        for (limb, side) in SIDES.into_iter().enumerate() {
            let (lost, stays) = if limb < 2 {
                (arm, "Humerus")
            } else {
                (leg, "Femur")
            };
            for state in [LimbState::Stump, LimbState::Absent] {
                let ch = draft(asset, &without(limb, state));
                let has = |bone: &str, side: &str| {
                    let name = format!(" {bone}.{side}:");
                    ch.submeshes.iter().any(|sm| sm.name.contains(&name))
                };
                let other = if side == "L" { "R" } else { "L" };
                for bone in lost {
                    assert!(!has(bone, side), "{limb} {state:?} {bone}");
                    assert!(has(bone, other), "{limb} {state:?} {bone}");
                }
                assert_eq!(has(stays, side), state == LimbState::Stump);
                // The shoulder and the hip belong to the trunk.
                assert!(has("Scapula", side) && has("Mus_GluteusMaximus", side));
            }
        }
    }

    #[test]
    fn light_falls_evenly_on_the_pole_of_an_end() {
        let dome = Dome {
            lines: Vec::new(),
            centre: Vec3::ZERO,
            axis: Vec3::NEG_Y,
            radius: 0.05,
            top: 0.06,
        };
        let pole = Vec3::NEG_Y * (0.06 * (1.0 - LEVEL));
        for off in [Vec3::X, Vec3::Z, Vec3::Y] {
            assert!(dome.even(pole, off).dot(Vec3::NEG_Y) > 0.999);
            // The side of the limb keeps its light.
            assert_eq!(dome.even(Vec3::new(0.05, 0.0, 0.0), off), off);
        }
    }
}
