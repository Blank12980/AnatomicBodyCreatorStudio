//! The finished character as a rigged figure: a skeleton bound in the current
//! pose, joint chains for loose hair and coat tails, skin weights on every
//! surface and facial morphs. Exporters only have to write it down.
use super::{
    atelier, couture, deform_sculpted_character, hair, smoothstep01, underwear, BoneRole,
    CausalDeformParams, EvaluatedSculptedCharacter, EvaluatedSculptedSubmesh, EvaluatedVertex,
    FaceLandmarks, FacePose, Mat4, SculptedBone, SculptedCharacterAsset, SculptedSubmesh,
    SubmeshLayer, Vec3,
};
use std::collections::HashMap;
use studio_math::IVec3;
use studio_schema::{FacialExpressionPreset, MeshDetailLevel};

mod avatar;
mod faces;
mod unseen;
pub use avatar::{Avatar, Collider, Gaze, Link, Roll, Spring};
use faces::Faces;

/// Joints carry a position only, their bind orientation is the world axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub head: Vec3,
    /// Swings freely, so an engine can simulate it.
    pub loose: bool,
}

/// What hangs on a chain of loose joints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loose {
    Hair,
    Skirt,
    Coat,
}

/// Loose joints in a row, each one the parent of the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chain {
    pub kind: Loose,
    pub first: usize,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finish {
    /// Skin, multiplied by the painted face when the look is drawn.
    Skin,
    /// The same skin where it folds up below a drawing. It gets no outline.
    Fold,
    /// The painted atlas with its polished metal mask.
    Painted,
    /// The picture of the left or the right eye without lighting.
    Eye(u8),
    /// Vertex colour that covers an eye by its alpha.
    Veil,
    /// Vertex colour without lighting.
    Ink,
    /// Vertex colour with one of the wardrobe finishes, from cloth to lacquer.
    Dyed(u8),
}

impl Finish {
    #[must_use]
    pub fn is_skin(self) -> bool {
        matches!(self, Self::Skin | Self::Fold)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Morph {
    pub name: &'static str,
    /// Moved vertices in ascending order.
    pub deltas: Vec<(u32, Vec3)>,
}

#[derive(Clone, Debug)]
pub struct FigureMesh {
    pub name: String,
    pub finish: Finish,
    pub vertices: Vec<EvaluatedVertex>,
    pub indices: Vec<u32>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub morphs: Vec<Morph>,
}

#[derive(Clone, Debug)]
pub struct Figure {
    pub joints: Vec<Joint>,
    pub chains: Vec<Chain>,
    pub meshes: Vec<FigureMesh>,
    pub atlas: Option<couture::Atlas>,
    /// Square RGB multiplier of the skin colour, sRGB encoded.
    pub face: Option<couture::Atlas>,
    /// Drawn eyes, left and right.
    pub eyes: Option<[couture::Atlas; 2]>,
}

type Bind = ([u16; 4], [f32; 4]);

fn rigid(joint: usize) -> Bind {
    ([joint as u16, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
}

fn blend(parts: impl IntoIterator<Item = (u16, f32)>) -> Bind {
    let mut sums: Vec<(u16, f32)> = Vec::with_capacity(8);
    for (joint, w) in parts {
        if w > 1e-4 {
            match sums.iter_mut().find(|s| s.0 == joint) {
                Some(s) => s.1 += w,
                None => sums.push((joint, w)),
            }
        }
    }
    sums.sort_by(|a, b| b.1.total_cmp(&a.1));
    sums.truncate(4);
    let total: f32 = sums.iter().map(|s| s.1).sum();
    let mut out = rigid(0);
    for (k, (joint, w)) in sums.into_iter().enumerate() {
        out.0[k] = joint;
        out.1[k] = w / total;
    }
    out
}

/// Several ways to follow the joints at once.
fn mix(parts: impl IntoIterator<Item = (Bind, f32)>) -> Bind {
    blend(
        parts.into_iter().flat_map(|((joints, weights), share)| {
            joints.into_iter().zip(weights.map(|w| w * share))
        }),
    )
}

/// Posed control vertices of the skin, hashed for nearest neighbour queries.
struct SkinIndex<'a> {
    rest: &'a SculptedSubmesh,
    posed: &'a [EvaluatedVertex],
    cells: HashMap<IVec3, Vec<u32>>,
}

const CELL: f32 = 0.018;
/// Pixels along the picture of an eye.
const EYE_SIZE: u32 = 1024;

impl<'a> SkinIndex<'a> {
    fn new(rest: &'a SculptedSubmesh, posed: &'a [EvaluatedVertex]) -> Self {
        let mut cells: HashMap<IVec3, Vec<u32>> = HashMap::new();
        for (i, v) in posed.iter().take(rest.vertices.len()).enumerate() {
            cells
                .entry((v.pos / CELL).floor().as_ivec3())
                .or_default()
                .push(i as u32);
        }
        Self { rest, posed, cells }
    }

    /// Up to four closest vertices that face the same way and pass the filter.
    fn near(
        &self,
        at: Vec3,
        normal: Vec3,
        allowed: impl Fn(u32) -> bool,
    ) -> [Option<(u32, f32)>; 4] {
        let home = (at / CELL).floor().as_ivec3();
        let mut best = [None; 4];
        for ring in 0..12 {
            for x in -ring..=ring {
                for y in -ring..=ring {
                    for z in -ring..=ring {
                        let step = IVec3::new(x, y, z);
                        if step.abs().max_element() != ring {
                            continue;
                        }
                        for &i in self.cells.get(&(home + step)).into_iter().flatten() {
                            let v = &self.posed[i as usize];
                            if v.normal.dot(normal) < -0.2 || !allowed(i) {
                                continue;
                            }
                            let mut found = Some((i, v.pos.distance_squared(at)));
                            for slot in &mut best {
                                if slot.is_none_or(|s: (u32, f32)| found.is_some_and(|f| f.1 < s.1))
                                {
                                    std::mem::swap(slot, &mut found);
                                }
                            }
                        }
                    }
                }
            }
            // Anything in the next ring is at least this far away.
            let reach = ring as f32 * CELL;
            if best[3].is_some_and(|b: (u32, f32)| b.1 < reach * reach) {
                break;
            }
        }
        best
    }

    fn bind(&self, at: Vec3, normal: Vec3, allowed: impl Fn(u32) -> bool) -> Option<Bind> {
        let near = self.near(at, normal, allowed);
        near[0]?;
        Some(blend(near.into_iter().flatten().flat_map(|(i, d)| {
            let v = &self.rest.vertices[i as usize];
            let k = 1.0 / (d + 1e-9);
            (0..4).map(move |j| (v.joints[j], v.weights[j] * k))
        })))
    }

    fn dominant(&self, i: u32) -> usize {
        usize::from(self.rest.vertices[i as usize].joints[0])
    }
}

/// Nearest point of a chain, as the squared distance and a joint coordinate.
fn along(chain: &[Vec3], at: Vec3) -> (f32, f32) {
    let mut best = (f32::INFINITY, 0.0);
    for (i, w) in chain.windows(2).enumerate() {
        let axis = w[1] - w[0];
        let t = ((at - w[0]).dot(axis) / axis.length_squared().max(1e-9)).clamp(0.0, 1.0);
        let d = at.distance_squared(w[0] + axis * t);
        if d < best.0 {
            best = (d, i as f32 + t);
        }
    }
    best
}

struct Rigging<'a> {
    asset: &'a SculptedCharacterAsset,
    skin: Option<SkinIndex<'a>>,
    /// The same figure with other poses of its arms, and how the joints get
    /// there from the pose of now.
    examples: Vec<(Vec<Mat4>, &'a [EvaluatedSculptedSubmesh])>,
    joints: Vec<Joint>,
    chains: Vec<Chain>,
    head: usize,
    hair: Option<std::sync::Arc<hair::Tress>>,
    /// First joint and nodes of every chain of a coat or a skirt.
    tails: Vec<(usize, Vec<Vec3>)>,
    /// Joints of the legs with the left and the right one of each pair.
    pairs: HashMap<u16, [u16; 2]>,
}

/// Lines from the waist to the hem of a skirt that has no chains of its own.
fn hoop(all: &[EvaluatedSculptedSubmesh], hips: Vec3) -> Vec<[Vec3; 5]> {
    const AROUND: usize = 10;
    let skirt =
        |sm: &&EvaluatedSculptedSubmesh| sm.vertices.first().is_some_and(|v| v.part_id == 201);
    let points: Vec<Vec3> = all
        .iter()
        .filter(skirt)
        .flat_map(|sm| sm.vertices.iter().map(|v| v.pos))
        .collect();
    if points.is_empty() {
        return Vec::new();
    }
    let heights = || points.iter().map(|p| p.y);
    let (low, high) = (
        heights().fold(f32::MAX, f32::min),
        heights().fold(f32::MIN, f32::max),
    );
    let step = 0.25 * (high - low);
    let around = std::f32::consts::TAU / AROUND as f32;
    let line = |i: usize| {
        let way = Vec3::new((i as f32 * around).sin(), 0.0, (i as f32 * around).cos());
        let mut out = 0.0;
        [0.0, 1.0, 2.0, 3.0, 4.0].map(|k| {
            let at = Vec3::new(hips.x, high - k * step, hips.z);
            let near = points.iter().map(|p| *p - at).filter(|p| {
                let flat = Vec3::new(p.x, 0.0, p.z);
                p.y.abs() < 0.5 * step && flat.dot(way) > flat.length() * (0.5 * around).cos()
            });
            let (sum, count) = near.fold((0.0, 0.0), |(s, n), p| (s + p.dot(way), n + 1.0));
            // Where the cloth is open the line goes on straight down.
            if count > 0.0 {
                out = sum / count;
            }
            at + way * out
        })
    };
    (0..AROUND).map(line).collect()
}

/// Bones that a piece of the closet may follow. Neighbours that share a seam
/// must answer alike for a point on it, or the seam would open.
struct Reach {
    part: u32,
    hips: Vec3,
    /// Height where the legs part.
    fork: f32,
    shoulders: [Vec3; 2],
}

impl Reach {
    /// The cloth of a sleeve and of the trunk around an armhole.
    const SEAM: f32 = 0.115;

    fn holds(&self, at: Vec3, limb: u8, role: BoneRole) -> bool {
        use BoneRole::{FootL, FootR, Head, Jaw, ToesL, ToesR, UpperArmL, UpperArmR};
        if matches!(role, Head | Jaw) {
            return false;
        }
        match self.part {
            270..=272 => {
                let side = usize::from(at.x < self.hips.x);
                let seam = at.distance(self.shoulders[side]) < Self::SEAM;
                let own = limb == side as u8 + 1;
                if seam {
                    limb == 0 || own && matches!(role, UpperArmL | UpperArmR)
                } else if self.part == 270 {
                    !matches!(limb, 1 | 2)
                } else {
                    own
                }
            }
            // The way to the crotch belongs to both legs, below it each one
            // has its own cloth, even where wide legs overlap.
            274 | 275 if at.y < self.fork => limb == 0 || limb == self.part as u8 - 15,
            273..=275 => {
                let x = at.x - self.hips.x;
                limb == 0 || limb == 3 && x > -0.004 || limb == 4 && x < 0.004
            }
            277 | 278 => {
                let own = limb == if self.part == 277 { 3 } else { 4 };
                let high = at.y > self.hips.y * 0.16;
                own && (high || matches!(role, FootL | FootR | ToesL | ToesR))
            }
            282 | 283 => limb == if self.part == 282 { 3 } else { 4 },
            _ => !matches!(limb, 1 | 2),
        }
    }

    /// What cloth over a shoulder owes to its own rule, to the trunk and to
    /// the arm. A cape that kept to the trunk and a sleeve that kept to the arm
    /// would pass through each other when the arm goes up, so there both move
    /// alike, and slowly enough from the neck outwards not to fold.
    fn on_shoulder(&self, at: Vec3) -> [f32; 3] {
        let shoulder = self.shoulders[usize::from(at.x < self.hips.x)];
        let above = at.y - shoulder.y;
        let on = match self.part {
            200 => smoothstep01((above + 0.10) / 0.06),
            203 | 205 => smoothstep01((above + 0.03) / 0.05),
            _ => 0.0,
        };
        let out = (at.x - self.hips.x) / (shoulder.x - self.hips.x);
        let arm = 0.6 * smoothstep01((out - 0.35) / 1.05);
        [1.0 - on, on * (1.0 - arm), on * arm]
    }

    /// How much of the leg weight goes to the left one. Skin changes sides
    /// at once in the cleft, cloth is stretched across it.
    fn left(&self, at: Vec3) -> Option<f32> {
        const HALF: f32 = 0.07;
        let across = |half: f32| smoothstep01(0.5 + 0.5 * (at.x - self.hips.x) / half);
        match self.part {
            200 | 201 | 270 => Some(across(HALF)),
            273..=275 => {
                let above = smoothstep01((at.y - self.fork) / 0.06);
                let own = match self.part {
                    274 => 1.0,
                    275 => 0.0,
                    _ => across(0.004),
                };
                Some(own + (across(0.004 + HALF * above) - own) * smoothstep01(above * 4.0))
            }
            _ => None,
        }
    }
}

fn pairs(bones: &[SculptedBone]) -> HashMap<u16, [u16; 2]> {
    let mut all = HashMap::new();
    for (i, bone) in bones.iter().enumerate().filter(|(_, b)| b.limb_slot == 3) {
        let twin = bone.name.strip_suffix(".L").map(|n| format!("{n}.R"));
        if let Some(k) = bones.iter().position(|b| Some(&b.name) == twin.as_ref()) {
            let pair = [i as u16, k as u16];
            all.extend(pair.map(|joint| (joint, pair)));
        }
    }
    all
}

impl Rigging<'_> {
    /// Gives the left leg its share of what a point owes to both of them.
    fn split(&self, (joints, weights): Bind, left: f32) -> Bind {
        blend(joints.into_iter().zip(weights).flat_map(|(joint, w)| {
            let pair = self.pairs.get(&joint).copied().unwrap_or([joint; 2]);
            [(pair[0], w * left), (pair[1], w * (1.0 - left))]
        }))
    }

    fn reach(&self, part: u32) -> Reach {
        let place = |name: &str| self.joints[self.named(name)].head;
        let (hip, ankle) = (place("UpperLeg.L").y, place("Foot.L").y);
        Reach {
            part,
            hips: place("Hips"),
            fork: hip - 0.176 * (hip - ankle),
            shoulders: [place("UpperArm.L"), place("UpperArm.R")],
        }
    }

    fn chain(&mut self, kind: Loose, name: &str, parent: usize, nodes: &[Vec3]) -> usize {
        let first = self.joints.len();
        self.chains.push(Chain {
            kind,
            first,
            count: nodes.len(),
        });
        for (k, &head) in nodes.iter().enumerate() {
            self.joints.push(Joint {
                name: format!("{name}_{k}"),
                parent: Some(if k == 0 { parent } else { first + k - 1 }),
                head,
                loose: true,
            });
        }
        first
    }

    fn named(&self, name: &str) -> usize {
        let find = |b: &SculptedBone| b.name == name;
        self.asset.bones.iter().position(find).unwrap_or(self.head)
    }

    /// Loose hair swings on one chain for each lock.
    fn hair(&mut self, sm: &EvaluatedSculptedSubmesh) -> Vec<Bind> {
        let whole = |t: &std::sync::Arc<hair::Tress>| t.vertices.len() == sm.vertices.len();
        let Some(rest) = self.hair.clone().filter(whole) else {
            return vec![rigid(self.head); sm.vertices.len()];
        };
        let count = rest.vertices.iter().map(|v| v.aux[0] as usize).max();
        let mut centers = vec![[(Vec3::ZERO, 0.0f32); hair::NODES]; count.unwrap_or(0)];
        for (v, posed) in rest.vertices.iter().zip(&sm.vertices) {
            let node = v.aux[2].round();
            if v.aux[0] >= 1.0 && (v.aux[2] - node).abs() < 1e-3 {
                let slot =
                    &mut centers[v.aux[0] as usize - 1][(node as usize).min(hair::NODES - 1)];
                slot.0 += posed.pos;
                slot.1 += 1.0;
            }
        }
        let firsts: Vec<_> = centers
            .iter()
            .enumerate()
            .map(|(i, nodes)| {
                nodes.iter().all(|n| n.1 > 0.0).then(|| {
                    let nodes = nodes.map(|(sum, n)| sum / n);
                    let name = format!("Hair_{:02}", i + 1);
                    self.chain(Loose::Hair, &name, self.head, &nodes)
                })
            })
            .collect();
        rest.vertices
            .iter()
            .map(|v| {
                let first = (v.aux[0] >= 1.0)
                    .then(|| firsts[v.aux[0] as usize - 1])
                    .flatten();
                first.map_or(rigid(self.head), |first| {
                    let t = v.aux[2].clamp(0.0, (hair::NODES - 1) as f32);
                    let k = (t as usize).min(hair::NODES - 2);
                    let w = t - k as f32;
                    blend([((first + k) as u16, 1.0 - w), ((first + k + 1) as u16, w)])
                })
            })
            .collect()
    }

    /// The two nearest chains share a point. What the third one would pull is
    /// taken off, so the change from one neighbour to the next is not seen.
    fn on_tails(&self, at: Vec3) -> Bind {
        let mut near: Vec<_> = self
            .tails
            .iter()
            .map(|(first, nodes)| (*first, along(nodes, at)))
            .collect();
        near.sort_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        let pull = |d: f32| 1.0 / (d + 1e-6);
        let third = near.get(2).map_or(0.0, |(_, (d, _))| 0.99 * pull(*d));
        blend(near.into_iter().take(2).flat_map(|(first, (d, t))| {
            let k = (t as usize).min(3);
            let (w, pull) = (t - k as f32, pull(d) - third);
            [
                ((first + k) as u16, (1.0 - w) * pull),
                ((first + k + 1) as u16, w * pull),
            ]
        }))
    }

    /// A skirt hangs on its chains below the waistband, which stays on the
    /// pelvis.
    fn on_skirt(&self, at: Vec3) -> Bind {
        let near = self.tails.iter().map(|(_, nodes)| along(nodes, at));
        let (_, t) = near.fold((f32::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
        let hold = 1.0 - smoothstep01(t / 0.7);
        let (joints, weights) = self.on_tails(at);
        let hips = [(self.named("Hips") as u16, hold)];
        blend(
            joints
                .into_iter()
                .zip(weights.map(|w| w * (1.0 - hold)))
                .chain(hips),
        )
    }

    /// The lower part of a top lies on the skirt and goes where that goes.
    fn over_skirt(&self, at: Vec3, bind: Bind) -> Bind {
        let Some((_, line)) = self.tails.first() else {
            return bind;
        };
        let share = smoothstep01((line[0].y + 0.02 - at.y) / 0.04);
        if share == 0.0 {
            return bind;
        }
        let hung = self.on_skirt(at);
        let part = |(joints, weights): Bind, share: f32| {
            joints.into_iter().zip(weights.map(|w| w * share))
        };
        blend(part(bind, 1.0 - share).chain(part(hung, share)))
    }

    /// The joint that most of the skin below a small rigid piece follows.
    fn under(&self, sm: &EvaluatedSculptedSubmesh) -> usize {
        let Some(skin) = &self.skin else {
            return 0;
        };
        let mut votes: HashMap<usize, f32> = HashMap::new();
        for v in sm.vertices.iter().step_by(7) {
            for (joint, w) in skin
                .bind(v.pos, Vec3::ZERO, |_| true)
                .into_iter()
                .flat_map(|b| {
                    let (joints, weights) = b;
                    joints.into_iter().zip(weights)
                })
            {
                *votes.entry(usize::from(joint)).or_default() += w;
            }
        }
        let best = votes
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        best.map_or(0, |(joint, _)| joint)
    }

    /// Nearest skin of the trunk (0) or of one limb, without any share of the
    /// others.
    fn on_limb(&self, at: Vec3, normal: Vec3, slot: u8) -> Option<Bind> {
        let of = |joint: usize| {
            let bone = &self.asset.bones[joint];
            bone.limb_slot == slot && !matches!(bone.role, BoneRole::Head | BoneRole::Jaw)
        };
        let skin = self.skin.as_ref()?;
        let (joints, weights) = skin.bind(at, normal, |i| of(skin.dominant(i)))?;
        let kept = joints.into_iter().zip(weights);
        Some(blend(kept.filter(|(j, _)| of(usize::from(*j)))))
    }

    /// A top with its sleeves goes with the arms as far as it does in the
    /// studio. The nearest skin does not tell that: the cloth below a lowered
    /// arm has the arm on one side and the chest on the other one.
    fn in_sleeves(&self, sm: &EvaluatedSculptedSubmesh) -> Option<Vec<Bind>> {
        const REACH: f32 = 0.26;
        /// Ways shorter than this say little, in metres.
        const STILL: f32 = 0.006;
        let id = |sm: &EvaluatedSculptedSubmesh| sm.vertices.first().map_or(0, |v| v.part_id);
        let part = id(sm);
        if self.examples.is_empty() || !(270..=272).contains(&part) {
            return None;
        }
        let same = |other: &&EvaluatedSculptedSubmesh| {
            id(other) == part
                && other.vertices.len() == sm.vertices.len()
                && other.indices == sm.indices
        };
        let examples = self.examples.iter().map(|(motion, all)| {
            let cloth = all.iter().find(same)?;
            Some((motion, &cloth.vertices))
        });
        let examples: Vec<_> = examples.collect::<Option<_>>()?;
        let Reach {
            hips, shoulders, ..
        } = self.reach(part);
        let bind = |(i, v): (usize, &EvaluatedVertex)| {
            let side = usize::from(v.pos.x < hips.x);
            let trunk = self.on_limb(v.pos, Vec3::ZERO, 0);
            let near = part != 270 || v.pos.distance(shoulders[side]) < REACH;
            let arm = near.then(|| self.on_limb(v.pos, Vec3::ZERO, side as u8 + 1));
            let (trunk, arm) = match (trunk, arm.flatten()) {
                (Some(trunk), Some(arm)) => (trunk, arm),
                (one, other) => return one.or(other).unwrap_or(rigid(0)),
            };
            let (mut along, mut whole) = (0.5 * STILL * STILL, STILL * STILL);
            for (motion, cloth) in &examples {
                let moved = |(joints, weights): Bind| -> Vec3 {
                    let parts = joints.iter().zip(weights);
                    parts
                        .map(|(&j, w)| motion[usize::from(j)].transform_point3(v.pos) * w)
                        .sum()
                };
                let [from, to] = [trunk, arm].map(moved);
                along += (cloth[i].pos - from).dot(to - from);
                whole += to.distance_squared(from);
            }
            let share = ((along / whole - 0.02) / 0.96).clamp(0.0, 1.0);
            mix([(trunk, 1.0 - share), (arm, share)])
        };
        Some(sm.vertices.iter().enumerate().map(bind).collect())
    }

    fn bind(&mut self, sm: &EvaluatedSculptedSubmesh) -> Vec<Bind> {
        use SubmeshLayer::*;
        if matches!(
            sm.layer,
            L3HairShort | L3HairBob | L3HairLong | L3HairSculpted
        ) {
            return self.hair(sm);
        }
        let part = sm.vertices.first().map_or(0, |v| v.part_id);
        let fixed = match sm.layer {
            L3FaceDetail if sm.name.contains("Teeth_Lower") || sm.material_id == 17 => {
                Some(self.named("Jaw"))
            }
            L3FaceDetail => Some(self.head),
            L3Eyes if sm.name.contains("Eye.L") => Some(self.named("Eye.L")),
            L3Eyes if sm.name.contains("Eye.R") => Some(self.named("Eye.R")),
            L3Eyes => Some(self.head),
            // Jewellery and hats follow the joint of their slot.
            _ if part == 202 || (atelier::HAIR_TIES..270).contains(&part) || part == 279 => {
                atelier::slot(part).map(|(_, joint)| self.named(joint))
            }
            _ if matches!(part, 280 | 281) => Some(self.under(sm)),
            _ => None,
        };
        if let Some(joint) = fixed {
            return vec![rigid(joint); sm.vertices.len()];
        }
        let Some(skin) = &self.skin else {
            return vec![rigid(0); sm.vertices.len()];
        };
        let bones = &self.asset.bones;
        if matches!(part, 201 | 276) && !self.tails.is_empty() {
            let coat = self.chains.iter().any(|c| c.kind == Loose::Coat);
            let hang = |v: &EvaluatedVertex| {
                if coat {
                    self.on_tails(v.pos)
                } else {
                    self.on_skirt(v.pos)
                }
            };
            return sm.vertices.iter().map(hang).collect();
        }
        let reach = self.reach(part);
        let settle = |at: Vec3, bind: Bind| {
            let left = reach.left(at);
            left.map_or(bind, |left| self.split(bind, left))
        };
        if let Some(own) = self.in_sleeves(sm) {
            return sm
                .vertices
                .iter()
                .zip(own)
                .map(|(v, bind)| {
                    let bind = settle(v.pos, bind);
                    if part == 270 {
                        self.over_skirt(v.pos, bind)
                    } else {
                        bind
                    }
                })
                .collect();
        }
        if part >= 270 {
            let bind = |v: &EvaluatedVertex| {
                let bones = |i: u32| {
                    let bone = &bones[skin.dominant(i)];
                    reach.holds(v.pos, bone.limb_slot, bone.role)
                };
                let bind = skin.bind(v.pos, Vec3::ZERO, bones);
                let bind = settle(v.pos, bind.unwrap_or(rigid(0)));
                if part == 270 {
                    self.over_skirt(v.pos, bind)
                } else {
                    bind
                }
            };
            return sm.vertices.iter().map(bind).collect();
        }
        // Cloth ignores body parts that only pass close to it.
        let allowed = |i: u32| {
            let bone = &bones[skin.dominant(i)];
            let arm = matches!(bone.limb_slot, 1 | 2);
            match part {
                200 | 201 => !arm && !matches!(bone.role, BoneRole::Head | BoneRole::Jaw),
                203 | 205 => {
                    bone.limb_slot == if part == 203 { 1 } else { 2 }
                        && !matches!(
                            bone.role,
                            BoneRole::HandL | BoneRole::HandR | BoneRole::Other
                        )
                }
                204 | 206 => bone.limb_slot == if part == 204 { 3 } else { 4 },
                _ => true,
            }
        };
        let is_skin = sm.layer == L3Body && sm.material_id == 7 && sm.name == skin.rest.name;
        sm.vertices
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if is_skin && i < skin.rest.vertices.len() {
                    let v = &skin.rest.vertices[i];
                    return blend((0..4).map(|k| (v.joints[k], v.weights[k])));
                }
                let normal = if part < 200 { v.normal } else { Vec3::ZERO };
                let bind = skin
                    .bind(v.pos, normal, allowed)
                    .or_else(|| skin.bind(v.pos, Vec3::ZERO, |_| true))
                    .unwrap_or(rigid(0));
                let [own, trunk, arm] = reach.on_shoulder(v.pos);
                let side = if v.pos.x > reach.hips.x { 1 } else { 2 };
                let pure = |slot: u8, share: f32| {
                    let near = (share > 0.0).then(|| self.on_limb(v.pos, normal, slot));
                    Some((near.flatten()?, share))
                };
                let parts = [Some((bind, own)), pure(0, trunk), pure(side, arm)];
                settle(v.pos, mix(parts.into_iter().flatten()))
            })
            .collect()
    }
}

/// Finish groups of the wardrobe shader, from cloth to lacquer.
fn dyed(sm: &EvaluatedSculptedSubmesh, tri: &[u32]) -> Finish {
    let wearable = atelier::slot(sm.vertices[tri[0] as usize].part_id).is_some();
    let mask = sm.vertices[tri[0] as usize].face_mask;
    Finish::Dyed(if wearable {
        [0.22, 0.52, 0.8, 0.95].partition_point(|&edge| edge < mask) as u8
    } else {
        0
    })
}

/// No more than a few thousandths of a square millimetre.
fn is_flat(sm: &EvaluatedSculptedSubmesh, tri: &[u32]) -> bool {
    let at = |k: usize| sm.vertices[tri[k] as usize].pos;
    (at(1) - at(0)).cross(at(2) - at(0)).length_squared() < 1e-16
}

fn moves(sm: &EvaluatedSculptedSubmesh) -> bool {
    matches!(sm.layer, SubmeshLayer::L3FaceDetail | SubmeshLayer::L3Eyes)
        || (sm.layer == SubmeshLayer::L3Body && sm.material_id == 7)
}

impl Figure {
    /// Builds the figure in the pose given by `params`.
    #[must_use]
    pub fn build(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        detail: MeshDetailLevel,
    ) -> Self {
        Self::compose(asset, params, detail).0
    }

    /// The figure and the far ends of its bones.
    fn compose(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        detail: MeshDetailLevel,
    ) -> (Self, Vec<Vec3>) {
        let mut still = params.clone();
        still.expression_preset = FacialExpressionPreset::Neutral;
        (still.blink_weight, still.jaw_open) = (0.0, 0.0);
        still.face_motion = Default::default();
        still.face_pose = FacePose::default();
        still.design.layers = still.design.is_drawn();
        let ch = deform_sculpted_character(asset, &still, detail);
        let examples = [(80.0, 0.0), (0.0, -80.0)].map(|(aside, ahead)| {
            still.closet().map(|_| {
                let mut pose = still.at_ease();
                pose.shoulder_abduction_deg = aside;
                pose.action.shoulder = [ahead; 2];
                deform_sculpted_character(asset, &pose, detail)
            })
        });
        let examples: Vec<_> = examples.into_iter().flatten().collect();
        let faces = Faces::new(asset, &still, detail);
        let bones = asset.bones.iter().zip(&ch.pose.mats);
        let tips = bones.map(|(b, m)| m.transform_point3(b.tail_rest));
        let tips = tips.collect();
        (Self::assemble(asset, &still, &ch, &examples, &faces), tips)
    }

    fn assemble(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        ch: &EvaluatedSculptedCharacter,
        examples: &[EvaluatedSculptedCharacter],
        faces: &Faces,
    ) -> Self {
        let mats = &ch.pose.mats;
        let joints = asset
            .bones
            .iter()
            .zip(mats)
            .map(|(b, m)| Joint {
                name: b.name.clone(),
                parent: usize::try_from(b.parent).ok(),
                head: m.transform_point3(b.head_rest),
                loose: false,
            })
            .collect();
        let role = |r| asset.bones.iter().position(|b| b.role == r).unwrap_or(0);
        let head = role(BoneRole::Head);
        let is_skin = |l: SubmeshLayer, m: u8| l == SubmeshLayer::L3Body && m == 7;
        let rest = asset
            .submeshes
            .iter()
            .find(|s| is_skin(s.layer, s.material_id));
        let posed = ch
            .submeshes
            .iter()
            .find(|s| is_skin(s.layer, s.material_id));
        let skin = rest.zip(posed).map(|(r, p)| SkinIndex::new(r, &p.vertices));
        let poses = std::iter::once(ch).chain(examples);
        let poses: Vec<_> = poses.map(|ch| ch.submeshes.as_slice()).collect();
        let examples = examples.iter().map(|to| {
            let ways = to.pose.mats.iter().zip(mats);
            let motion = ways.map(|(to, from)| *to * from.inverse()).collect();
            (motion, to.submeshes.as_slice())
        });
        let mut rig = Rigging {
            asset,
            skin,
            examples: examples.collect(),
            joints,
            chains: Vec::new(),
            head,
            hair: asset.tress(params),
            tails: Vec::new(),
            pairs: pairs(&asset.bones),
        };
        let coat = !ch.pose.tails.is_empty() && params.closet().is_none();
        let (kind, name) = if coat {
            (Loose::Coat, "Tail")
        } else {
            (Loose::Skirt, "Skirt")
        };
        let hips = role(BoneRole::Hips);
        let lines = if ch.pose.tails.is_empty() {
            hoop(&ch.submeshes, rig.joints[hips].head)
        } else {
            ch.pose.tails.clone()
        };
        for (i, nodes) in lines.iter().enumerate() {
            let first = rig.chain(kind, &format!("{name}_{}", i + 1), hips, nodes);
            rig.tails.push((first, nodes.to_vec()));
        }

        // Skin and a base layer below other clothes are left out, so nothing
        // can surface in a wide motion.
        use atelier::Garment;
        let sleeves = [Garment::Jacket, Garment::SleeveLeft, Garment::SleeveRight];
        let sleeves = sleeves.iter().all(|&g| params.wears(g));
        let slip = params.painted_cut() && asset.slip.is_some();
        // Parents come first, so one pass marks everything below the head.
        let mut on_head: Vec<bool> = Vec::with_capacity(rig.joints.len());
        for (i, joint) in rig.joints.iter().enumerate() {
            on_head.push(i == head || joint.parent.is_some_and(|p| on_head[p]));
        }
        // The end of a limb hangs on the bone before the cut.
        let mut leads: HashMap<u16, u16> = HashMap::new();
        for (_, end) in asset.ends(params.limb_presence) {
            leads.extend(end.gone.iter().map(|&bone| (bone as u16, end.lead as u16)));
        }
        let short = !leads.is_empty();
        let drawn = params.design.is_drawn();
        let folds = drawn.then(|| couture::eyes::Folds::new(asset, params, mats[head]));
        let mut meshes = Vec::new();
        for (which, sm) in ch.submeshes.iter().enumerate() {
            use SubmeshLayer::*;
            if matches!(sm.layer, L1Skeleton | L2Muscle | L2Adipose) || sm.indices.is_empty() {
                continue;
            }
            let mut binds = rig.bind(sm);
            if short {
                for (joints, weights) in &mut binds {
                    let held = joints.map(|j| *leads.get(&j).unwrap_or(&j));
                    (*joints, *weights) = blend(held.into_iter().zip(*weights));
                }
            }
            let morphs = if moves(sm) {
                faces.morphs(sm, &binds, head, &on_head)
            } else {
                Vec::new()
            };
            let of_skin = is_skin(sm.layer, sm.material_id);
            let slip = slip && of_skin;
            let skin = rig
                .skin
                .as_ref()
                .filter(|_| (slip || sleeves) && (of_skin || sm.name == underwear::BASE));
            let below = || unseen::unseen(&poses, which);
            let covered: Vec<bool> = skin.map_or_else(below, |skin| {
                let control = &skin.rest.vertices;
                let all = sm.vertices.iter().enumerate();
                all.map(|(i, v)| {
                    let own = of_skin && i < control.len();
                    let near = || skin.near(v.pos, v.normal, |_| true)[0].map(|n| n.0 as usize);
                    let at = if own { Some(i) } else { near() };
                    at.is_some_and(|c| underwear::covered(control[c].pos * 1000.0, slip, sleeves))
                })
                .collect()
            });
            let mut groups: Vec<(Finish, Vec<u32>)> = Vec::new();
            for tri in sm.indices.chunks_exact(3) {
                if tri.iter().all(|&i| covered.get(i as usize) == Some(&true)) {
                    continue;
                }
                // The skin of a lost part lies folded up in one point.
                if short && is_flat(sm, tri) {
                    continue;
                }
                let corners = || [0, 1, 2].map(|k| sm.vertices[tri[k] as usize].pos);
                let finish = match sm.material_id {
                    7 if folds.as_ref().is_some_and(|f| f.hold(corners())) => Finish::Fold,
                    7 => Finish::Skin,
                    20 | 21 => Finish::Painted,
                    22 => Finish::Eye(u8::from(sm.name.contains("Eye.R"))),
                    couture::eyes::VEIL => Finish::Veil,
                    10 | 14 | 15 | 23 => Finish::Ink,
                    _ => dyed(sm, tri),
                };
                match groups.iter_mut().find(|g| g.0 == finish) {
                    Some(g) => g.1.extend(tri),
                    None => groups.push((finish, tri.to_vec())),
                }
            }
            for (finish, indices) in groups {
                let mut mesh = compact(sm, finish, &indices, &binds, &morphs);
                if finish.is_skin() && drawn {
                    round_face(&mut mesh, mats[head], &asset.face_landmarks);
                }
                meshes.push(mesh);
            }
        }
        let size = couture::UNITS;
        let painted = meshes.iter().any(|m| m.finish == Finish::Painted);
        Self {
            joints: rig.joints,
            chains: rig.chains,
            meshes,
            atlas: painted.then(|| couture::Atlas::render(params, size)),
            face: params
                .design
                .is_drawn()
                .then(|| couture::face::render(asset, params, size)),
            eyes: params
                .design
                .is_drawn()
                .then(|| [0, 1].map(|eye| couture::Atlas::eye(params, eye, EYE_SIZE))),
        }
    }
}

/// Drawn faces are lit as a smooth egg. Under ordinary lights the sculpted
/// lids and nose would otherwise show through the drawing.
fn round_face(mesh: &mut FigureMesh, head: Mat4, lm: &FaceLandmarks) {
    let center = Vec3::new(0.0, lm.eye_l.y - 0.012, lm.eye_l.z - 0.105);
    let inverse = head.inverse();
    for v in &mut mesh.vertices {
        let k = smoothstep01((v.face_mask - 0.10) / 0.35);
        if k > 0.0 {
            let q = (inverse.transform_point3(v.pos) - center) / Vec3::new(1.0, 1.35, 0.92);
            let egg = head.transform_vector3(q).normalize_or(v.normal);
            v.normal = v.normal.lerp(egg, k).normalize_or(egg);
        }
    }
}

/// Keeps the vertices one material uses, in their original order.
fn compact(
    sm: &EvaluatedSculptedSubmesh,
    finish: Finish,
    indices: &[u32],
    binds: &[Bind],
    morphs: &[Morph],
) -> FigureMesh {
    let mut map = vec![u32::MAX; sm.vertices.len()];
    for &i in indices {
        map[i as usize] = 0;
    }
    let mut kept = Vec::new();
    for (i, slot) in map.iter_mut().enumerate().filter(|(_, s)| **s == 0) {
        *slot = kept.len() as u32;
        kept.push(i);
    }
    let id = sm.vertices.first().map_or(0, |v| v.part_id);
    let name = if sm.name.starts_with("LINEA ") {
        sm.name.as_str()
    } else {
        atelier::slot(id).map_or(sm.name.as_str(), |(name, _)| name)
    };
    let name = name.split(':').next().unwrap_or(name).replace(" | ", ".");
    FigureMesh {
        name,
        finish,
        vertices: kept.iter().map(|&i| sm.vertices[i]).collect(),
        indices: indices.iter().map(|&i| map[i as usize]).collect(),
        joints: kept.iter().map(|&i| binds[i].0).collect(),
        weights: kept.iter().map(|&i| binds[i].1).collect(),
        morphs: morphs
            .iter()
            .map(|m| Morph {
                name: m.name,
                deltas: m
                    .deltas
                    .iter()
                    .filter(|(i, _)| map[*i as usize] != u32::MAX)
                    .map(|&(i, d)| (map[i as usize], d))
                    .collect(),
            })
            .filter(|m| !m.deltas.is_empty())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::{tests::asset, Scheme};
    use super::*;

    fn female() -> &'static SculptedCharacterAsset {
        asset("female")
    }

    fn mesh<'a>(f: &'a Figure, name: &str) -> &'a FigureMesh {
        f.meshes.iter().find(|m| m.name == name).unwrap()
    }

    /// Total weight a vertex gives to the joints that pass the test.
    fn share(m: &FigureMesh, i: usize, held: impl Fn(usize) -> bool) -> f32 {
        let pairs = m.joints[i].iter().zip(m.weights[i]);
        pairs
            .filter(|(j, _)| held(usize::from(**j)))
            .map(|(_, w)| w)
            .sum()
    }

    pub(super) fn assert_sound(f: &Figure) {
        for (i, j) in f.joints.iter().enumerate() {
            assert!(
                j.head.is_finite() && j.parent.is_none_or(|p| p < i),
                "{}",
                j.name
            );
        }
        for m in &f.meshes {
            let n = m.vertices.len();
            assert!(n > 0 && m.joints.len() == n && m.weights.len() == n);
            assert!(m.indices.iter().all(|&i| (i as usize) < n));
            for (joints, weights) in m.joints.iter().zip(&m.weights) {
                assert!(joints.iter().all(|&j| usize::from(j) < f.joints.len()));
                assert!(
                    (weights.iter().sum::<f32>() - 1.0).abs() < 1e-4,
                    "{}",
                    m.name
                );
                assert!(weights.iter().all(|w| (0.0..=1.0001).contains(w)));
            }
        }
    }

    /// Puts the arms of a figure into another pose.
    type Raise = fn(&mut CausalDeformParams);

    /// Where a vertex goes with the joints of the studio in another pose, and
    /// where it really is there. Measured around the shoulders in metres.
    fn astray(
        asset: &SculptedCharacterAsset,
        p: &CausalDeformParams,
        raise: Raise,
    ) -> Vec<(u32, f32)> {
        let rest = p.at_ease();
        let mut pose = rest.clone();
        raise(&mut pose);
        let [still, moved] =
            [&rest, &pose].map(|p| deform_sculpted_character(asset, p, MeshDetailLevel::Draft));
        let figure = Figure::build(asset, &rest, MeshDetailLevel::Draft);
        let ways = moved.pose.mats.iter().zip(&still.pose.mats);
        let motion: Vec<Mat4> = ways.map(|(to, from)| *to * from.inverse()).collect();
        let arms = figure
            .joints
            .iter()
            .filter(|j| j.name.starts_with("UpperArm."));
        let shoulders: Vec<Vec3> = arms.map(|j| j.head).collect();
        let key = |p: Vec3| p.to_array().map(f32::to_bits);
        let mut out = Vec::new();
        for (from, to) in still.submeshes.iter().zip(&moved.submeshes) {
            let id = from.vertices.first().map_or(0, |v| v.part_id);
            let places = from.vertices.iter().enumerate();
            let at: HashMap<_, usize> = places.map(|(i, v)| (key(v.pos), i)).collect();
            let own = |m: &&FigureMesh| (270..=272).contains(&id) && m.vertices[0].part_id == id;
            for m in figure.meshes.iter().filter(own) {
                for (i, v) in m.vertices.iter().enumerate() {
                    if shoulders.iter().any(|s| s.distance(v.pos) < 0.20) {
                        let binds = m.joints[i].iter().zip(m.weights[i]);
                        let now: Vec3 = binds
                            .map(|(&j, w)| motion[usize::from(j)].transform_point3(v.pos) * w)
                            .sum();
                        out.push((id, now.distance(to.vertices[at[&key(v.pos)]].pos)));
                    }
                }
            }
        }
        out
    }

    /// The cloth below a lowered arm used to follow whatever skin was nearest:
    /// the sleeve tore away from the chest and hung down as a black bag.
    #[test]
    fn a_top_goes_with_raised_arms_as_far_as_in_the_studio() {
        use super::super::couture::closet::Outfit;
        for (sex, outfit) in [
            ("female", Outfit::Casual),
            ("female", Outfit::Street),
            ("male", Outfit::Cozy),
        ] {
            let mut p = CausalDeformParams {
                hair_style: 0,
                ..Default::default()
            };
            p.choose_closet(outfit);
            let poses: [(&str, Raise); 3] = [
                ("aside", |p| p.shoulder_abduction_deg = 70.0),
                ("up", |p| p.shoulder_abduction_deg = 105.0),
                ("ahead", |p| p.action.shoulder = [-70.0; 2]),
            ];
            for (pose, raise) in poses {
                let mut astray = astray(asset(sex), &p, raise);
                assert!(astray.len() > 3000, "{}", astray.len());
                let mean = astray.iter().map(|(_, d)| d).sum::<f32>() / astray.len() as f32;
                astray.sort_by(|a, b| a.1.total_cmp(&b.1));
                // All but one of a hundred.
                let (part, far) = astray[astray.len() * 99 / 100];
                assert!(
                    mean < 0.0075 && far < 0.032,
                    "{sex} {outfit:?} {pose}: {mean} on average, {far} on {part}"
                );
            }
        }
    }

    /// A lowered arm hides its own inner side, yet that has to stay.
    #[test]
    fn only_what_a_top_hides_in_every_pose_is_left_out() {
        use super::super::couture::closet::{Outfit, Top};
        let asset = female();
        let dressed = |outfit: Outfit| {
            let mut p = CausalDeformParams {
                hair_style: 0,
                ..Default::default()
            };
            p.choose_closet(outfit);
            p
        };
        let file = |p: &CausalDeformParams| Figure::build(asset, p, MeshDetailLevel::Draft);
        // The layer below a cardigan, in the studio and in a file.
        let p = dressed(Outfit::Smart);
        let studio = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
        let mut layers = studio.submeshes.iter();
        let whole = layers.find(|sm| sm.vertices.first().is_some_and(|v| v.part_id == 284));
        let whole = whole.unwrap().indices.len();
        let left = mesh(&file(&p), "Base").indices.len();
        assert!(left < whole && left * 2 > whole, "{left} of {whole}");
        // A tank takes nothing away from the arms beside it.
        let mut p = dressed(Outfit::Active);
        let arms = |p: &CausalDeformParams| {
            let f = file(p);
            let arm = |j: usize| f.joints[j].name.to_lowercase().contains("arm");
            let skins = f.meshes.iter().filter(|m| m.finish.is_skin());
            let on_arm = |m: &FigureMesh, t: &[u32]| {
                let at = |i: &u32| m.vertices[*i as usize].pos.y < 1.25;
                t.iter().all(|i| share(m, *i as usize, arm) > 0.9 && at(i))
            };
            let count = |m: &FigureMesh| {
                let faces = m.indices.chunks_exact(3);
                faces.filter(|t| on_arm(m, t)).count()
            };
            skins.map(count).sum::<usize>()
        };
        let beside = arms(&p);
        p.closet.top = Top::None;
        assert!(beside > 500);
        assert_eq!(beside, arms(&p));
    }

    #[test]
    fn illustrated_figure_is_fully_weighted_with_loose_hair_and_tails() {
        let asset = female();
        let p = CausalDeformParams::illustrated(Scheme::Peony);
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        assert_sound(&f);
        assert!(f.atlas.is_some() && f.face.is_some());
        for bone in &asset.bones {
            assert!(f.joints.iter().any(|j| j.name == bone.name));
        }
        let loose = |start: &str| {
            let chain = f
                .joints
                .iter()
                .filter(|j| j.loose && j.name.starts_with(start));
            chain.count()
        };
        assert!(loose("Hair_") >= 20 * hair::NODES);
        assert_eq!(loose("Tail_"), 5 * 5);

        // Coat tails swing on their chains alone, so a stride cannot tear them.
        let tails = mesh(&f, "Skirt");
        let on_tail = |j: usize| f.joints[j].name.starts_with("Tail_");
        assert!((0..tails.vertices.len()).all(|i| share(tails, i, on_tail) > 0.999));
        let hat = mesh(&f, "Hat");
        let on_head = |j: usize| f.joints[j].name == "Head";
        assert!((0..hat.vertices.len()).all(|i| share(hat, i, on_head) > 0.999));
        let ties = mesh(&f, "Hair.Ties");
        assert!((0..ties.vertices.len()).all(|i| share(ties, i, on_head) > 0.999));

        // Skin under the clothes is left out of the file.
        let mut bare = p.clone();
        bare.choose_outfit(1);
        let sport = Figure::build(asset, &bare, MeshDetailLevel::Draft);
        let skin = |f: &Figure| {
            let skin = f.meshes.iter().filter(|m| m.finish.is_skin());
            skin.map(|m| m.indices.len()).sum::<usize>()
        };
        assert!(skin(&f) * 10 < skin(&sport) * 9);
    }

    #[test]
    fn expressions_become_morphs_that_leave_the_body_alone() {
        let asset = female();
        let mut p = CausalDeformParams::illustrated(Scheme::Lotus);
        // A captured frame must not leak into the resting face.
        (p.blink_weight, p.jaw_open) = (0.7, 0.4);
        p.expression_preset = FacialExpressionPreset::Happy;
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        let calm = CausalDeformParams::illustrated(Scheme::Lotus);
        let rest = Figure::build(asset, &calm, MeshDetailLevel::Draft);
        let mut seen = std::collections::BTreeSet::new();
        let neck = f.joints.iter().find(|j| j.name == "Neck").unwrap().head.y;
        for (m, same) in f.meshes.iter().zip(&rest.meshes) {
            let gap = m.vertices.iter().zip(&same.vertices);
            assert!(gap.map(|(a, b)| a.pos.distance(b.pos)).all(|d| d < 1e-5));
            for morph in &m.morphs {
                seen.insert(morph.name);
                assert!(morph.deltas.windows(2).all(|w| w[0].0 < w[1].0));
                for (i, d) in &morph.deltas {
                    let v = &m.vertices[*i as usize];
                    // The tips of the long lashes travel farthest in a blink.
                    assert!(
                        d.is_finite() && d.length() < 0.06,
                        "{} {} {}",
                        m.name,
                        morph.name,
                        d.length()
                    );
                    assert!(v.pos.y > neck - 0.05, "{} moves {}", morph.name, m.name);
                }
            }
        }
        let names = [
            "aa",
            "angry",
            "blink",
            "blinkLeft",
            "blinkRight",
            "ee",
            "happy",
            "ih",
            "oh",
            "ou",
            "relaxed",
            "sad",
            "surprised",
        ];
        assert!(seen.iter().eq(names.iter()), "{seen:?}");

        // Each lid belongs to one wink, and both together are the blink.
        let lids = mesh(&f, "Drawn.Eyelids");
        let ways = |name: &str| {
            let morph = lids.morphs.iter().find(|m| m.name == name).unwrap();
            let mut all = vec![Vec3::ZERO; lids.vertices.len()];
            for (i, d) in &morph.deltas {
                all[*i as usize] = *d;
            }
            all
        };
        let [both, left, right] = ["blink", "blinkLeft", "blinkRight"].map(ways);
        for (i, v) in lids.vertices.iter().enumerate() {
            let own = if v.pos.x > 0.0 { left[i] } else { right[i] };
            assert!(both[i].distance(left[i] + right[i]) < 1e-5);
            assert!(both[i].distance(own) < 1e-5, "{} at {}", both[i], v.pos);
        }
        assert!(both.iter().any(|d| d.length() > 0.01));
    }

    /// Points where one submesh of a garment ends and the next one goes on
    /// must follow the same joints, or a pose tears the seam open.
    fn assert_seams(f: &Figure, names: [&str; 3]) {
        let mut known: HashMap<IVec3, (Bind, &str)> = HashMap::new();
        let mut shared = 0;
        for name in names {
            for m in f.meshes.iter().filter(|m| m.name == name) {
                for (i, v) in m.vertices.iter().enumerate() {
                    let bind = (m.joints[i], m.weights[i]);
                    let place = (v.pos * 1e5).round().as_ivec3();
                    let (other, owner) = known.entry(place).or_insert((bind, name));
                    if *owner != name {
                        shared += 1;
                    }
                    for (&j, w) in bind.0.iter().zip(bind.1).filter(|(_, w)| *w > 0.0) {
                        let same = other.0.iter().zip(other.1).filter(|(k, _)| **k == j);
                        let same: f32 = same.map(|(_, w)| w).sum();
                        assert!(
                            (same - w).abs() < 1e-3,
                            "{name} against {owner} at {}",
                            v.pos
                        );
                    }
                }
            }
        }
        assert!(shared > 60, "{names:?} share {shared} points");
    }

    #[test]
    fn clothes_of_the_closet_export_with_closed_seams_and_a_swinging_skirt() {
        use super::super::couture::closet::Outfit;
        let asset = female();
        let mut p = CausalDeformParams {
            hair_style: 0,
            ..Default::default()
        };
        p.choose_closet(Outfit::Cozy);
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        assert_sound(&f);
        assert!(f.atlas.is_some());
        assert_seams(&f, ["Top", "Top.Sleeve.L", "Top.Sleeve.R"]);

        // The skirt swings from its waistband down.
        let chains = |j: usize| f.joints[j].name.starts_with("Skirt_");
        let loose = f.joints.iter().filter(|j| j.loose);
        assert_eq!(loose.count(), 8 * 5);
        let skirt = mesh(&f, "Skirt.Closet");
        let heights = || skirt.vertices.iter().map(|v| v.pos.y);
        let (low, high) = (heights().fold(9.0, f32::min), heights().fold(0.0, f32::max));
        for (i, v) in skirt.vertices.iter().enumerate() {
            let swings = share(skirt, i, chains);
            assert!(v.pos.y < high - 0.04 || swings < 0.01, "waist {swings}");
            assert!(v.pos.y > low + 0.15 || swings > 0.99, "hem {swings}");
        }
        // What is stiff follows a single joint.
        for (name, joints) in [
            ("Headwear", &["Head"][..]),
            ("Wrist.R", &["ForearmTwist.R", "Hand.R"]),
        ] {
            let m = mesh(&f, name);
            let first = usize::from(m.joints[0][0]);
            let held = |j: usize| j == first;
            assert!(
                (0..m.vertices.len()).all(|i| share(m, i, held) > 0.999),
                "{name}"
            );
            let on = &f.joints[first].name;
            assert!(joints.iter().any(|j| on.starts_with(j)), "{name} on {on}");
        }

        p.choose_closet(Outfit::Casual);
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        assert_sound(&f);
        assert!(!f.joints.iter().any(|j| j.loose));
        assert_seams(&f, ["Bottom", "Bottom.Leg.L", "Bottom.Leg.R"]);
        // A trouser leg never follows a hand beside it, nor below the crotch
        // the other leg.
        let m = mesh(&f, "Bottom.Leg.L");
        let name = |j: usize| f.joints[j].name.as_str();
        let hand = |j: usize| name(j).contains("Arm") || name(j).contains("Hand");
        for (i, v) in m.vertices.iter().enumerate() {
            assert!(share(m, i, hand) < 0.01);
            let other = share(m, i, |j| name(j).ends_with(".R"));
            assert!(v.pos.y > fork(&f) || other < 0.01, "{other} at {}", v.pos);
        }
    }

    /// Height below which every trouser leg has its own cloth.
    fn fork(f: &Figure) -> f32 {
        let y = |name: &str| f.joints.iter().find(|j| j.name == name).unwrap().head.y;
        y("UpperLeg.L") - 0.176 * (y("UpperLeg.L") - y("Foot.L"))
    }

    #[test]
    fn classic_costume_exports_without_an_atlas_and_hangs_on_lines_of_its_own() {
        let asset = female();
        let mut p = CausalDeformParams::camellia();
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        assert_sound(&f);
        assert!(f.atlas.is_some(), "the hair is painted");
        p.hair_style = 0;
        p.toggle_drawing(true);
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        assert_sound(&f);
        assert!(f.atlas.is_none() && f.face.is_none());
        let kinds = f.chains.iter().map(|c| c.kind);
        assert_eq!(kinds.collect::<Vec<_>>(), [Loose::Skirt; 10]);
        for chain in &f.chains {
            let nodes = &f.joints[chain.first..chain.first + chain.count];
            assert_eq!(f.joints[nodes[0].parent.unwrap()].name, "Hips");
            assert!(nodes.windows(2).all(|w| w[1].head.y < w[0].head.y - 0.02));
        }
        // Every layer of the skirt swings with the same lines, so none of
        // them comes through another, and the waist stays on the pelvis.
        let swings = |j: usize| f.joints[j].loose;
        let hips = |j: usize| f.joints[j].name == "Hips";
        let waist = f.joints[f.chains[0].first].head.y;
        let mut hem = 0;
        for skirt in f.meshes.iter().filter(|m| m.name == "Skirt") {
            for (i, v) in skirt.vertices.iter().enumerate() {
                let (on_lines, on_hips) = (share(skirt, i, swings), share(skirt, i, hips));
                assert!((on_lines + on_hips - 1.0).abs() < 1e-3);
                assert!(v.pos.y < waist - 0.005 || on_hips > 0.95);
                if v.pos.y < waist - 0.15 {
                    hem += 1;
                    assert!(on_lines > 0.99, "{on_lines} at {}", v.pos);
                }
            }
        }
        assert!(hem > 1000, "a long skirt expected, found {hem}");
    }

    #[test]
    fn cloth_passes_from_leg_to_leg_smoothly_and_wide_legs_stay_apart() {
        use super::super::couture::closet::Outfit;
        let asset = female();
        let mut p = CausalDeformParams::default();
        p.choose_closet(Outfit::Evening);
        let f = Figure::build(asset, &p, MeshDetailLevel::Draft);
        for (name, other) in [("Bottom.Leg.L", ".R"), ("Bottom.Leg.R", ".L")] {
            let m = mesh(&f, name);
            let foreign = |j: usize| f.joints[j].name.ends_with(other);
            for (i, v) in m.vertices.iter().enumerate() {
                let owed = share(m, i, foreign);
                assert!(
                    v.pos.y > fork(&f) || owed < 0.01,
                    "{name} {owed} at {}",
                    v.pos
                );
            }
        }
        // The seat stretches over the cleft, where the skin changes sides at
        // once.
        for name in ["Bottom", "Top"] {
            let m = mesh(&f, name);
            let left = |i: u32| share(m, i as usize, |j| f.joints[j].name.ends_with("Leg.L"));
            for t in m.indices.chunks_exact(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let way = [a, b].map(|i| m.vertices[i as usize].pos);
                    if way.iter().any(|p| p.x.abs() > 0.035 || p.z > -0.05) {
                        continue;
                    }
                    let jump = (left(a) - left(b)).abs();
                    let most = 0.02 + 14.0 * way[0].distance(way[1]);
                    assert!(jump < most, "{name} jumps by {jump} at {}", way[0]);
                }
            }
        }
    }
}
