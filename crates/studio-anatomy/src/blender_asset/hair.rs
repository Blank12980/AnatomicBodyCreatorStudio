//! Hair as a set of guides with locks around them. A hairstyle is cut once
//! for a head and kept. In a pose every guide hangs from the scalp: gravity,
//! the cut and the body decide where it comes to rest. The solver in
//! studio-physics adds the movement around that place.
use std::{ops::Range, sync::Arc};

use super::{
    couture::closet::Crown,
    guard::{Barrier, Room},
    recompute_welded_smooth_normals, resolve_expression,
    shelf::Shelf,
    skeleton::{Proportions, Skeleton},
    smoothstep01, BoneRole, CausalDeformParams, CharacterGender, EvaluatedSculptedSubmesh,
    EvaluatedVertex, Mat4, SculptedCharacterAsset, SculptedSubmesh, SculptedVertex, SubmeshLayer,
    TorsoPose, TorsoRotations, Vec3,
};
use crate::face_sculpt::evaluate_hair_forehead_sculpt;
use studio_math::Quat;

pub(super) mod ground;
mod locks;
mod order;
mod relief;
pub(super) mod salon;
pub(super) mod sculpted;
mod skull;
#[cfg(test)]
mod tests;

pub use order::{Lie, Order};
pub use salon::{Back, Bangs, HairDesign, HairMeasure, Haircut, Sides};
use skull::angles;
pub(super) use skull::Skull;

/// Material of the painted locks.
pub(super) const PAINTED: u8 = 21;

/// Place of the head in the figure: a point of the bind pose is moved by
/// `position + rotation * ((p - pivot) * scale)`.
#[derive(Debug, Clone, Copy)]
pub struct HairPose {
    pub pivot: Vec3,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl HairPose {
    #[must_use]
    pub fn world(&self, p: Vec3) -> Vec3 {
        self.position + self.rotation * ((p - self.pivot) * self.scale)
    }

    #[must_use]
    pub fn local(&self, p: Vec3) -> Vec3 {
        self.pivot + self.rotation.conjugate() * (p - self.position) / self.scale
    }

    /// Turn of the head around the vertical, without nod and tilt.
    fn upright(&self) -> Quat {
        let ahead = self.rotation * Vec3::Z;
        Quat::from_rotation_y(ahead.x.atan2(ahead.z))
    }
}

pub(super) fn head_rotation(p: &CausalDeformParams, pitch: f32, roll: f32) -> (Quat, Quat) {
    let yaw = p.head_yaw_deg.clamp(-38.0, 38.0).to_radians();
    let tilt = p.head_pitch_deg.clamp(-26.0, 26.0).to_radians();
    let side = p.head_roll_deg.clamp(-18.0, 18.0).to_radians();
    // The neck has done a third of the live turn already.
    let [turn, nod, lay] = p.action.head.map(|v| 0.65 * v.to_radians());
    let live = pitch.clamp(-18.0, 18.0).to_radians() - p.action.lean.to_radians() * 0.75 + nod;
    let lay = lay + roll.clamp(-18.0, 18.0).to_radians();
    (
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(tilt) * Quat::from_rotation_z(side),
        Quat::from_rotation_y(turn) * Quat::from_rotation_x(live) * Quat::from_rotation_z(lay),
    )
}

pub const NODES: usize = 7;
pub type HairChain = [Vec3; NODES];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Fringe,
    Temple,
    Back,
    /// Gathered hair below its tie.
    Tail,
    /// A lone lock that stands up from the crown.
    Crest,
}

impl Zone {
    /// How far gravity straightens the end of a long lock when the head
    /// leaves the upright position.
    fn slack(self) -> f32 {
        match self {
            Self::Fringe => 0.35,
            Self::Temple => 0.90,
            Self::Back | Self::Tail => 1.0,
            Self::Crest => 0.0,
        }
    }
}

/// Centreline of a lock in the bind pose, metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub rest: HairChain,
    /// The way out of the flat side of the lock.
    pub face: HairChain,
    pub zone: Zone,
    /// Locks of one layer lie side by side, and on all layers before it.
    pub layer: u8,
    /// Half the thickness of the lock.
    pub girth: f32,
    /// Half of its width at each node.
    pub width: [f32; NODES],
}

impl Guide {
    #[must_use]
    pub fn length(&self) -> f32 {
        self.rest.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    fn widest(&self) -> f32 {
        self.width.iter().copied().fold(0.0, f32::max)
    }
}

/// One hairstyle for one head.
#[derive(Clone, Debug)]
pub struct Tress {
    /// In the bind pose. `aux` holds the number of the guide from one, a free
    /// slot, the position on the guide and the tint.
    pub vertices: Vec<SculptedVertex>,
    pub indices: Vec<u32>,
    pub guides: Vec<Guide>,
    order: Order,
    weld: Vec<u32>,
    weld_count: u32,
    skull: Arc<Skull>,
}

/// The heads that hair is cut for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    Modelled,
    Adult,
    Doll,
}

impl Face {
    pub fn of(p: &CausalDeformParams) -> Self {
        match (p.design.drawn, p.design.adult) {
            (true, _) => Self::Doll,
            (_, true) => Self::Adult,
            _ => Self::Modelled,
        }
    }
}

type Key = (Face, Option<HairDesign>);

impl CausalDeformParams {
    /// What the hair is cut by. None for a bare head.
    fn cut_key(&self) -> Option<Key> {
        let design = match self.hair_style {
            0 => return None,
            Self::SCULPTED_HAIR => None,
            _ => Some(self.hair_design().shape()),
        };
        Some((Face::of(self), design))
    }
}

/// Cut hairstyles and the heads they are cut for.
#[derive(Clone, Debug, Default)]
pub(super) struct Tresses {
    cut: Shelf<Key, Tress>,
    skulls: [std::sync::OnceLock<Option<Arc<Skull>>>; 3],
}

impl SculptedCharacterAsset {
    /// The measure of a finished head. None for an asset without a body.
    pub(super) fn skull(&self, face: Face) -> Option<Arc<Skull>> {
        let measure = || {
            let is_body = |s: &&SculptedSubmesh| s.material_id == 7 && !s.quads.is_empty();
            let body = self.submeshes.iter().find(is_body)?;
            let modelled = || body.vertices.iter().map(|v| v.pos).collect::<Vec<_>>();
            let points = match face {
                Face::Modelled => modelled(),
                Face::Adult => self.adult().map_or_else(modelled, |v| v.clean.clone()),
                Face::Doll => self.visage().map_or_else(modelled, |v| v.clean.clone()),
            };
            let eyes = self.face_landmarks.eye_l.y;
            Some(Arc::new(Skull::measure(&points, body, eyes)))
        };
        self.tresses.skulls[face as usize]
            .get_or_init(measure)
            .clone()
    }

    /// The hairstyle a figure wears.
    #[must_use]
    pub fn tress(&self, p: &CausalDeformParams) -> Option<Arc<Tress>> {
        let key = p.cut_key()?;
        self.tresses.cut.find(&key).or_else(|| {
            let skull = self.skull(key.0)?;
            let head = self.bones.iter().position(|b| b.role == BoneRole::Head)?;
            let tress = self.cut(key.1, skull, head as u16);
            Some(self.tresses.cut.keep(key, tress))
        })
    }

    fn cut(&self, design: Option<HairDesign>, skull: Arc<Skull>, head: u16) -> Tress {
        let mut cut = locks::Cut {
            vertices: Vec::new(),
            indices: Vec::new(),
            head,
            origin: skull.centre,
            scale: Vec3::splat(0.001),
            guides: Vec::new(),
        };
        if let Some(design) = design {
            salon::cut(&mut cut, &skull, design);
        } else {
            (cut.origin, cut.scale) = match self.gender {
                CharacterGender::Female => (Vec3::new(0.0, 1.578, -0.002), Vec3::splat(0.001)),
                CharacterGender::Male => (
                    Vec3::new(0.0, 1.71, -0.006),
                    Vec3::new(0.00107, 0.00108, 0.00110),
                ),
            };
            sculpted::cut(&mut cut);
        }
        let (weld, weld_count) = weld(cut.vertices.iter().map(|v| v.pos));
        Tress {
            vertices: cut.vertices,
            indices: cut.indices,
            order: Order::of(&cut.guides),
            guides: cut.guides,
            weld,
            weld_count,
            skull,
        }
    }

    #[must_use]
    pub fn hair_pose(&self, p: &CausalDeformParams, torso: TorsoPose) -> HairPose {
        let anchor = |role| {
            self.bones
                .iter()
                .find(|b| b.role == role)
                .map_or(Vec3::ZERO, |b| b.head_rest)
        };
        let pivot = anchor(BoneRole::Head);
        let upper = anchor(BoneRole::UpperChest);
        let neck = anchor(BoneRole::Neck);
        let height = (1.0 + p.height_delta).clamp(0.75, 1.35);
        let stretch = |mut d: Vec3, scale: f32| {
            d.y *= scale;
            d * height
        };
        let length = (1.0 + p.torso_length * 0.28).clamp(0.78, 1.28);
        let r = TorsoRotations::new(p);
        let upper_rotation = (torso.chest_rot * r.upper_chest * r.upper_chest_live).normalize();
        let collar = torso.chest_anchor
            + torso.chest_rot * stretch(upper - anchor(BoneRole::Chest), length)
            + upper_rotation * stretch(neck - upper, length);
        let e = resolve_expression(p);
        let (head, live) = head_rotation(p, e.head_tilt_pitch_deg, e.head_tilt_roll_deg);
        let neck_rotation = upper_rotation * r.neck_live;
        let u = (1.0 + p.head_size * 0.28).clamp(0.72, 1.38);
        HairPose {
            pivot,
            position: collar
                + neck_rotation * stretch(pivot - neck, Proportions::new(p).neck_scale),
            rotation: (neck_rotation * head * live).normalize(),
            scale: Vec3::new(
                (u * (1.0 + p.head_width * 0.24)).clamp(0.68, 1.45),
                (u * (1.0 + p.head_elongation * 0.22)).clamp(0.68, 1.45),
                u,
            ) * height,
        }
    }

    /// The hair of a figure and the body it falls on. It stays valid while
    /// only the pose changes. None for a figure without hair.
    #[must_use]
    pub fn coiffure(&self, p: &CausalDeformParams) -> Option<Coiffure> {
        let figure = p.resolved(self.gender == CharacterGender::Female);
        Some(Coiffure {
            tress: self.tress(p)?,
            room: self.room(&figure),
        })
    }

    /// The same, unless something of it still has to be made.
    #[must_use]
    pub fn known_coiffure(&self, p: &CausalDeformParams) -> Option<Coiffure> {
        let figure = p.resolved(self.gender == CharacterGender::Female);
        Some(Coiffure {
            tress: self.tresses.cut.find(&p.cut_key()?)?,
            room: self.known_room(&figure)?,
        })
    }
}

/// Vertices at the same place share a normal.
fn weld(positions: impl Iterator<Item = Vec3>) -> (Vec<u32>, u32) {
    let mut groups = std::collections::HashMap::new();
    let ids = positions
        .map(|p| {
            let next = groups.len() as u32;
            *groups.entry((p * 1.0e6).round().as_ivec3()).or_insert(next)
        })
        .collect();
    (ids, groups.len() as u32)
}

/// Hair and body of one figure, for the solver.
#[derive(Clone, Debug)]
pub struct Coiffure {
    tress: Arc<Tress>,
    room: Arc<Room>,
}

impl Coiffure {
    #[must_use]
    pub fn guides(&self) -> &[Guide] {
        &self.tress.guides
    }

    /// True for the same cut on the same head.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.tress, &other.tress)
    }

    /// Head and body in one pose, as they move through the world.
    #[must_use]
    pub fn scene(&self, asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> Scene<'_> {
        let expr = resolve_expression(p);
        let skeleton = Skeleton::solve(asset, p, &expr, Some(&self.room)).in_world(&p.action);
        Scene::new(asset, &self.tress, &self.room, &skeleton)
    }
}

/// Where hair can be in one pose. World coordinates without the height of
/// the soles.
pub struct Scene<'a> {
    pub head: HairPose,
    upright: Quat,
    tress: &'a Tress,
    barrier: Barrier<'a>,
}

impl<'a> Scene<'a> {
    fn new(
        asset: &SculptedCharacterAsset,
        tress: &'a Tress,
        room: &'a Room,
        skeleton: &Skeleton,
    ) -> Self {
        let bone = asset.bones.iter().position(|b| b.role == BoneRole::Head);
        let bone = bone.unwrap_or_default();
        let head = HairPose {
            pivot: asset.bones[bone].head_rest,
            position: skeleton.joints[bone],
            rotation: skeleton.turns[bone],
            scale: skeleton.scales(bone),
        };
        Self {
            head,
            upright: head.upright(),
            tress,
            barrier: room.barrier(skeleton),
        }
    }

    /// Moves a point out of the head and the body. `air` is the distance to
    /// keep and `rest` the place on the untouched head.
    #[must_use]
    pub fn clear(&self, mut p: Vec3, air: f32, rest: Vec3) -> Vec3 {
        let skull = &self.tress.skull;
        let local = self.head.local(p) - skull.centre;
        let far = local.length() * 1000.0;
        if far < 170.0 {
            let (yaw, polar) = angles(local);
            // The cut itself may lie closer to the scalp than a loose lock.
            let own = (rest - skull.centre).length() * 1000.0;
            let limit = (skull.at(yaw, polar) + air * 1000.0).min(own);
            if polar < 118.0 && far < limit && far > 1.0 {
                p = self.head.world(skull.centre + local * (limit / far));
            }
        }
        self.barrier.clear(p, air)
    }

    /// Where a guide comes to rest.
    #[must_use]
    pub fn hang(&self, guide: &Guide) -> HairChain {
        let slack = guide.zone.slack() * smoothstep01((guide.length() - 0.05) / 0.20);
        let mut chain = [self.head.world(guide.rest[0]); NODES];
        for i in 1..NODES {
            let t = i as f32 / (NODES - 1) as f32;
            let step = (guide.rest[i] - guide.rest[i - 1]) * self.head.scale;
            let long = step.length();
            // Close to the root the lock follows the scalp, further down it
            // hangs the way it does under an upright head.
            let free = slack * smoothstep01(1.3 * t);
            let way = (self.head.rotation * step).lerp(self.upright * step, free);
            (chain[i], _) = self.follow(guide, i, chain[i - 1], chain[i - 1] + way, long);
        }
        chain
    }

    /// The node `i` of a chain at a fixed distance from the one before, as
    /// close to `to` as the body allows. A lock slides instead of growing.
    /// The second value tells if it touches anything.
    #[must_use]
    pub fn follow(&self, g: &Guide, i: usize, from: Vec3, to: Vec3, long: f32) -> (Vec3, bool) {
        let reach = |to: Vec3| from + (to - from).normalize_or(Vec3::NEG_Y) * long;
        let mut at = reach(to);
        let mut touched = false;
        for _ in 0..3 {
            // The middle of the way must not cut through a shoulder either.
            let half = 0.5 * (from + at);
            let push = self.clear(half, g.girth, 0.5 * (g.rest[i - 1] + g.rest[i])) - half;
            let out = self.clear(at + push * 1.5, g.girth, g.rest[i]);
            if out == at {
                break;
            }
            touched = true;
            at = reach(out);
        }
        (at, touched)
    }

    /// Where all guides come to rest, each lock on the ones below it, and how
    /// they lie there.
    #[must_use]
    pub fn rest(&self) -> (Vec<HairChain>, Lie) {
        let Tress { guides, order, .. } = self.tress;
        let mut chains: Vec<_> = guides.iter().map(|g| self.hang(g)).collect();
        let lie = order.lie(guides, &chains, self.head.rotation);
        for (i, g) in guides.iter().enumerate() {
            let (below, rest) = chains.split_at_mut(i);
            let chain = &mut rest[0];
            for k in 1..NODES {
                let was = chain[k];
                let to = order.on_top((i, k), chain, below, &lie, self.head.scale.y);
                let long = ((g.rest[k] - g.rest[k - 1]) * self.head.scale).length();
                if to != was || (was.distance(chain[k - 1]) - long).abs() > 1e-5 {
                    (chain[k], _) = self.follow(g, k, chain[k - 1], to, long);
                    // What hangs from a place that was lifted comes along.
                    let shift = chain[k] - was;
                    chain[k + 1..].iter_mut().for_each(|p| *p += shift);
                }
            }
        }
        (chains, lie)
    }

    /// The order the locks keep.
    #[must_use]
    pub fn order(&self) -> &Order {
        &self.tress.order
    }

    /// Displacements of all guides at rest, in the bind pose.
    #[must_use]
    pub fn settle(&self) -> Vec<HairChain> {
        let (chains, _) = self.rest();
        let all = chains.iter().zip(&self.tress.guides);
        all.map(|(chain, g)| std::array::from_fn(|i| self.head.local(chain[i]) - g.rest[i]))
            .collect()
    }
}

// Cubic Hermite interpolation of the solver displacement field. Zero
// derivative at the attachment prevents a hinge against the rigid crown.
fn displacement(chain: &HairChain, t: f32) -> Vec3 {
    let i = (t as usize).min(NODES - 2);
    let u = t - i as f32;
    let a = chain[i];
    let b = chain[i + 1];
    let m = if i == 0 {
        Vec3::ZERO
    } else {
        (b - chain[i - 1]) * 0.5
    };
    let n = if i == NODES - 2 {
        b - a
    } else {
        (chain[i + 2] - a) * 0.5
    };
    a.lerp(b, smoothstep01(u)) + (m * (1.0 - u) - n * u) * (u * (1.0 - u))
}

/// Carries the locks along with their guides. Each section turns with the
/// guide and keeps its own shape. Pure translation would shear a lock that
/// bends across a shoulder. About itself a lock turns with its neighbours.
pub(super) fn bend(positions: &mut [Vec3], tress: &Tress, offsets: &[HairChain]) {
    let (guides, vertices) = (&tress.guides, &tress.vertices);
    let places = |(g, d): (&Guide, &HairChain)| std::array::from_fn(|k| g.rest[k] + d[k]);
    let chains: Vec<HairChain> = guides.iter().zip(offsets).map(places).collect();
    let turns: Vec<[Quat; NODES]> = guides
        .iter()
        .zip(offsets)
        .enumerate()
        .map(|(i, (g, d))| {
            let twist = tress.order.twist((i, g), &chains, Quat::IDENTITY);
            // A wide lock turns as a whole. Sections that followed every bend
            // of the guide would run into each other at its edges.
            let step = g.length() / (NODES - 1) as f32;
            let width = g.widest();
            let reach = (0.7 * width / step).max(1.0);
            let at = |chain: &HairChain, way: f32| {
                let way = way.clamp(0.0, (NODES - 1) as f32);
                let i = (way as usize).min(NODES - 2);
                chain[i].lerp(chain[i + 1], way - i as f32)
            };
            std::array::from_fn(|k| {
                let (a, b) = (k as f32 - reach, k as f32 + reach);
                let rest = at(&g.rest, b) - at(&g.rest, a);
                let moved = rest + at(d, b) - at(d, a);
                let way = moved.normalize_or(Vec3::NEG_Y);
                let turn = Quat::from_axis_angle(way, twist[k])
                    * Quat::from_rotation_arc(rest.normalize_or(Vec3::NEG_Y), way);
                // The root does not turn at all.
                let free = (k as f32 * step / (1.5 * width).max(step)).min(1.0);
                Quat::IDENTITY.slerp(turn, free)
            })
        })
        .collect();
    // Neighbours in the list mostly share their section.
    let mut last = (0.0, 0.0);
    let mut section = (Vec3::ZERO, Vec3::ZERO, Quat::IDENTITY);
    for (p, v) in positions.iter_mut().zip(vertices) {
        let [id, _, t, _] = v.aux;
        if id < 1.0 || t == 0.0 {
            continue;
        }
        let k = id as usize - 1;
        let (Some(chain), Some(turn)) = (offsets.get(k), turns.get(k)) else {
            continue;
        };
        if last != (id, t) {
            last = (id, t);
            let i = (t as usize).min(NODES - 2);
            let u = t - i as f32;
            section = (
                guides[k].rest[i].lerp(guides[k].rest[i + 1], u),
                displacement(chain, t),
                turn[i].slerp(turn[i + 1], smoothstep01(u)),
            );
        }
        let (origin, shift, turn) = section;
        *p = origin + shift + turn * (*p - origin);
    }
}

/// Brings the sections of a lock out of the body, each as a whole. A lock that
/// comes down on its edge turns over and lies flat, and the sections before it
/// begin to turn in time.
fn land(lock: &mut [[Vec3; locks::RING]], clear: impl Fn(Vec3) -> Vec3) {
    const HALF: usize = locks::RING / 2;
    /// What a section takes over from the next one.
    const SHARE: f32 = 0.6;
    let middle = |ring: &[Vec3; locks::RING]| ring.iter().sum::<Vec3>() / locks::RING as f32;
    let across = |ring: &[Vec3; locks::RING]| (ring[0] - ring[HALF]).try_normalize();
    let place = |ring: &[Vec3; locks::RING], (turn, way): (Quat, Vec3)| {
        let centre = middle(ring);
        ring.map(|p| centre + way + turn * (p - centre))
    };
    let mut moves = vec![(Quat::IDENTITY, Vec3::ZERO); lock.len()];
    let mut free = true;
    for (ring, (turn, way)) in lock.iter().zip(&mut moves) {
        for _ in 0..4 {
            let now = place(ring, (*turn, *way));
            let out = now.map(&clear);
            if out == now {
                break;
            }
            free = false;
            *way += 1.4 * (middle(&out) - middle(&now));
            if let Some((a, b)) = across(&now).zip(across(&out)) {
                *turn = (Quat::from_rotation_arc(a, b) * *turn).normalize();
            }
        }
    }
    if free {
        return;
    }
    let mut spread = |to: usize, from: usize| {
        let (turn, way) = moves[from];
        let (turn, way) = (Quat::IDENTITY.slerp(turn, SHARE), SHARE * way);
        let own = &mut moves[to];
        if turn.w.abs() < own.0.w.abs() {
            own.0 = turn;
        }
        if way.length_squared() > own.1.length_squared() {
            own.1 = way;
        }
    };
    for i in 1..lock.len() {
        spread(i, i - 1);
    }
    for i in (1..lock.len()).rev() {
        spread(i - 1, i);
    }
    for (ring, by) in lock.iter_mut().zip(moves) {
        *ring = place(ring, by).map(&clear);
    }
}

/// Hair in a pose, before it is laid on the finished skin.
pub(super) struct Growth<'a> {
    tress: Arc<Tress>,
    room: &'a Room,
    vertices: Vec<EvaluatedVertex>,
    /// Loose vertices below this height can touch the body.
    jaw: f32,
}

/// Grows the hair of a pose. `lift` is the height of the soles.
pub(super) fn grow<'a>(
    asset: &SculptedCharacterAsset,
    params: &CausalDeformParams,
    skeleton: &Skeleton,
    (tress, room): (&Arc<Tress>, &'a Room),
    head: Mat4,
    lift: f32,
) -> Growth<'a> {
    let scene = Scene::new(asset, tress, room, skeleton);
    let settled;
    let offsets = if params.hair_offsets.len() == tress.guides.len() {
        &params.hair_offsets
    } else {
        settled = scene.settle();
        &settled
    };
    let mut positions: Vec<_> = tress.vertices.iter().map(|v| v.pos).collect();
    bend(&mut positions, tress, offsets);
    if !params.face.is_neutral() {
        for p in &mut positions {
            *p += evaluate_hair_forehead_sculpt(*p, &asset.face_landmarks, &params.face);
        }
    }
    if let Some(hat) = Crown::worn(asset, params) {
        for p in &mut positions {
            *p = hat.press(*p);
        }
    }
    for p in &mut positions {
        *p = head.transform_point3(*p);
    }
    // The guides keep clear of the body, wide locks still have edges.
    let jaw = head.transform_point3(tress.skull.centre).y - 0.10 * scene.head.scale.y;
    let sole = Vec3::Y * lift;
    let clear = |p: Vec3| scene.barrier.clear(p - sole, 0.002) + sole;
    for loose in tress.loose(|i| positions[i].y < jaw) {
        let (rings, _) = positions[loose].as_chunks_mut();
        land(rings, clear);
    }
    let vertex = |(v, pos): (&SculptedVertex, Vec3)| {
        let shade = v.aux[3];
        EvaluatedVertex {
            pos,
            normal: Vec3::Y,
            uv: v.uv,
            // The atlas holds the colour of the hair, this is its shade.
            color: [shade, shade, shade, 1.0],
            layer_id: super::layer_to_shader_id(SubmeshLayer::L3HairSculpted),
            material_id: PAINTED,
            face_mask: v.aux[1],
            tension: 0.0,
            part_id: super::part_id_for_layer(SubmeshLayer::L3HairSculpted, 0),
        }
    };
    Growth {
        vertices: tress.vertices.iter().zip(positions).map(vertex).collect(),
        tress: tress.clone(),
        room,
        jaw,
    }
}

impl Tress {
    /// The parts of locks that hang free and `low`, each in whole rings.
    fn loose(&self, low: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        let mut at = 0;
        while at < self.vertices.len() {
            let [id, _, node, _] = self.vertices[at].aux;
            // Only locks have a guide.
            if id < 1.0 {
                at += 1;
                continue;
            }
            let ring = at..at + locks::RING;
            at = ring.end;
            if node <= 0.5 || !ring.clone().any(&low) {
                continue;
            }
            // Along one lock the place on the guide only grows.
            let goes_on = |last: &Range<usize>| {
                let before = self.vertices[last.end - 1].aux;
                last.end == ring.start && before[0] == id && before[2] < node
            };
            match found.last_mut().filter(|last| goes_on(last)) {
                Some(last) => last.end = ring.end,
                None => found.push(ring),
            }
        }
        found
    }
}

impl Growth<'_> {
    /// Lays the hair on the skin of the same pose. `skin` starts with the
    /// points of the control mesh.
    pub fn lie_on(self, skin: &[EvaluatedVertex], name: String) -> EvaluatedSculptedSubmesh {
        let Self {
            tress,
            room,
            mut vertices,
            jaw,
        } = self;
        let loose = |(v, rest): (&EvaluatedVertex, &SculptedVertex)| {
            (rest.aux[2] > 0.5 && v.pos.y < jaw).then_some(v.pos)
        };
        let below = || vertices.iter().zip(&tress.vertices).filter_map(loose);
        let low = below().fold(Vec3::MAX, Vec3::min);
        let high = below().fold(Vec3::MIN, Vec3::max);
        if low.y < high.y {
            let cover = room.cover();
            let skin = &skin[..cover.len().min(skin.len())];
            let ground = ground::Ground::new(skin, low, high, 0.022);
            for (v, rest) in vertices.iter_mut().zip(&tress.vertices) {
                if rest.aux[2] > 0.5 && v.pos.y < jaw {
                    v.pos = ground.lift(v.pos, cover, 0.0015);
                }
            }
        }
        recompute_welded_smooth_normals(
            &mut vertices,
            &tress.indices,
            &tress.weld,
            tress.weld_count,
        );
        EvaluatedSculptedSubmesh {
            name,
            layer: SubmeshLayer::L3HairSculpted,
            material_id: PAINTED,
            vertices,
            indices: tress.indices.clone(),
        }
    }
}
