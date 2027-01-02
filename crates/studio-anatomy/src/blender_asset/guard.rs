//! Room for the arms. A figure standing still, garments included, is measured
//! once as a few columns of cross sections: the trunk, both thighs, the head
//! and the arms themselves. In a pose each arm is then turned about its
//! shoulder by the smallest angle that leaves all of it outside the body. The
//! answer depends on the pose alone, so it is the same at any frame rate.
use std::f32::consts::TAU;
use std::sync::Arc;

use super::couture::closet::{Closet, Headwear};
use super::couture::Design;
use super::shelf::Shelf;
use super::{
    atelier::Region, evaluate, hair, joined, resolve_expression, skeleton::below,
    skeleton::Skeleton, smoothstep01, ActionPose, BoneRole, CausalDeformParams,
    EvaluatedSculptedCharacter, FaceDetailParams, FaceMotion, FacePose, FacialExpressionPreset,
    LimbState, MeshDetailLevel, Quat, SculptedCharacterAsset, SoftTissueFrameOffsets, SubmeshLayer,
    Vec3,
};
use BoneRole::*;

/// Directions around a cross section.
const WAYS: usize = 32;
/// Air left between an arm and the body, metres.
const AIR: f32 = 0.006;
/// A loose sleeve gives way. No more than this much of it is kept clear.
const SLEEVE: f32 = 0.018;
/// The same for loose cloth on the trunk, which the arm then presses in.
const DRAPE: f32 = 0.010;

/// One cross section. Two bones carry it, as they would carry a skin vertex.
#[derive(Clone, Debug)]
struct Row {
    bones: [usize; 2],
    /// Share of the second bone.
    mix: f32,
    /// Centre and orientation in the frame of each bone. Y runs along the
    /// column, Z looks to the front.
    at: [Vec3; 2],
    turn: [Quat; 2],
    /// Distance to the surface, from the front towards the left. Zero where
    /// there is nothing.
    radius: [f32; WAYS],
}

/// A row in a pose.
#[derive(Clone, Copy)]
struct Slice<'a> {
    at: Vec3,
    turn: Quat,
    radius: &'a [f32; WAYS],
}

impl Row {
    fn new(s: &Skeleton, bones: [usize; 2], mix: f32, at: Vec3, turn: Quat) -> Self {
        Self {
            bones,
            mix,
            at: bones.map(|b| s.turns[b].inverse() * (at - s.joints[b])),
            turn: bones.map(|b| s.turns[b].inverse() * turn),
            radius: [0.0; WAYS],
        }
    }

    fn pose(&self, s: &Skeleton) -> Slice<'_> {
        let [a, b] = self.bones;
        let at = |i: usize, b: usize| s.joints[b] + s.turns[b] * self.at[i];
        Slice {
            at: at(0, a).lerp(at(1, b), self.mix),
            turn: (s.turns[a] * self.turn[0]).slerp(s.turns[b] * self.turn[1], self.mix),
            radius: &self.radius,
        }
    }
}

impl Slice<'_> {
    /// Distance from the axis and the direction, in steps of a sector.
    fn polar(&self, p: Vec3) -> (f32, f32) {
        let q = self.turn.inverse() * (p - self.at);
        (
            q.x.hypot(q.z),
            q.x.atan2(q.z).rem_euclid(TAU) * (WAYS as f32 / TAU),
        )
    }

    /// Radius in a direction, and how fast it changes per radian.
    fn radius(&self, way: f32) -> (f32, f32) {
        let i = way as usize % WAYS;
        let (a, b) = (self.radius[i], self.radius[(i + 1) % WAYS]);
        let t = way.fract();
        (a + (b - a) * t, (b - a) * (WAYS as f32 / TAU))
    }
}

/// Cross sections from the bottom to the top.
#[derive(Clone, Debug, Default)]
struct Column(Vec<Row>);

impl Column {
    /// Lays the surface over the rows and closes what the mesh left open.
    fn wrap(&mut self, s: &Skeleton, step: f32, points: impl Iterator<Item = Vec3>) {
        let slices: Vec<_> = self.0.iter().map(|r| r.pose(s)).collect();
        let mut sizes = vec![[0.0_f32; WAYS]; slices.len()];
        // The rows of a figure standing still are parallel and evenly spaced.
        let Some(first) = slices.first() else { return };
        let up = first.turn * Vec3::Y;
        let gap = slices
            .get(1)
            .map_or(step, |s| up.dot(s.at - first.at))
            .max(1e-4);
        for p in points {
            let height = up.dot(p - first.at) / gap;
            // Each point counts for the rows on both sides of it.
            let from = (height - 0.8 * step / gap).ceil().max(0.0) as usize;
            let to = (height + 0.8 * step / gap).floor();
            for k in from..slices.len().min((to + 1.0).max(0.0) as usize) {
                let (r, way) = slices[k].polar(p);
                let i = (way + 0.5) as usize % WAYS;
                sizes[k][i] = sizes[k][i].max(r);
            }
        }
        for size in &mut sizes {
            let known = *size;
            for i in (0..WAYS).filter(|&i| known[i] == 0.0) {
                let next = |dir: usize| {
                    (1..WAYS / 4).find_map(|k| {
                        let r = known[(i + k * dir) % WAYS];
                        (r > 0.0).then_some((k as f32, r))
                    })
                };
                if let (Some((a, near)), Some((b, far))) = (next(1), next(WAYS - 1)) {
                    size[i] = (near * b + far * a) / (a + b);
                }
            }
            // Round off single high points without losing any of their height.
            let sharp = *size;
            for i in 0..WAYS {
                let sides = [sharp[(i + 1) % WAYS], sharp[(i + WAYS - 1) % WAYS]];
                if sharp[i] > 0.0 && sides.iter().all(|&r| r > 0.0) {
                    size[i] = sharp[i].max(0.5 * sharp[i] + 0.25 * (sides[0] + sides[1]));
                }
            }
        }
        // The same along the column, so that a shelf starts gently.
        for k in 0..sizes.len() {
            for i in 0..WAYS {
                let at = |k: usize| sizes.get(k).map_or(0.0, |s| s[i]);
                let below = k.checked_sub(1).map_or(0.0, at);
                let (here, above) = (at(k), at(k + 1));
                self.0[k].radius[i] = if here > 0.0 && below > 0.0 && above > 0.0 {
                    here.max(0.5 * here + 0.25 * (below + above))
                } else {
                    here
                };
            }
        }
    }

    /// Adds cloth measured on the same rows, up to a thickness.
    fn put_on(&mut self, cloth: &Self, thick: f32) {
        for (row, cloth) in self.0.iter_mut().zip(&cloth.0) {
            for (r, c) in row.radius.iter_mut().zip(cloth.radius) {
                *r = r.max(c.min(*r + thick));
            }
        }
    }

    fn pose(&self, s: &Skeleton) -> Stand<'_> {
        let slices: Vec<_> = self.0.iter().map(|r| r.pose(s)).collect();
        let ups = slices.iter().map(|s| s.turn * Vec3::Y).collect();
        let widest = |r: &Row| r.radius.iter().fold(0.0_f32, |a, &b| a.max(b));
        let reach = self.0.iter().map(widest).fold(0.0, f32::max);
        let ends = |f: fn(Vec3, Vec3) -> Vec3, from| slices.iter().map(|s| s.at).fold(from, f);
        let room = Vec3::splat(reach + 0.12);
        let gap = slices.windows(2).map(|w| w[0].at.distance(w[1].at));
        let gap = gap.sum::<f32>() / slices.len().max(2) as f32;
        Stand {
            low: ends(Vec3::min, Vec3::MAX) - room,
            high: ends(Vec3::max, Vec3::MIN) + room,
            gap: gap.max(1e-4),
            slices,
            ups,
            reach,
        }
    }
}

/// A column in a pose.
struct Stand<'a> {
    slices: Vec<Slice<'a>>,
    ups: Vec<Vec3>,
    reach: f32,
    /// Way between two rows.
    gap: f32,
    /// Corners of the space the column can answer for.
    low: Vec3,
    high: Vec3,
}

impl Stand<'_> {
    /// Distance from the surface, negative inside, and the way out.
    fn probe(&self, p: Vec3) -> Option<(f32, Vec3)> {
        if p.cmplt(self.low).any() || p.cmpgt(self.high).any() {
            return None;
        }
        let height = |k: usize| self.ups[k].dot(p - self.slices[k].at);
        let last = self.slices.len().checked_sub(2)?;
        // The rows lie at nearly even distances, so the first guess is close.
        let mut k = ((height(0) / self.gap).max(0.0) as usize).min(last);
        while k > 0 && height(k) < 0.0 {
            k -= 1;
        }
        while k < last && height(k + 1) >= 0.0 {
            k += 1;
        }
        // Beyond the ends the claim of the column fades quickly.
        let (low, high) = (height(k), height(k + 1));
        let (t, beyond) = if low < 0.0 {
            (0.0, -low)
        } else if high >= 0.0 {
            (1.0, high)
        } else {
            (low / (low - high), 0.0)
        };
        if beyond > 0.04 {
            return None;
        }
        let [a, b] = [k, k + 1].map(|k| {
            let s = &self.slices[k];
            let (far, way) = s.polar(p);
            (far, way, s.radius(way))
        });
        if a.0.min(b.0) > self.reach + 0.12 {
            return None;
        }
        // An open edge of cloth belongs to the row that has it.
        let t = match (a.2 .0 > 0.0, b.2 .0 > 0.0) {
            (true, true) => t,
            (true, false) => 0.0,
            (false, true) => 1.0,
            (false, false) => return None,
        };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let far = mix(a.0, b.0);
        let (radius, turn) = (mix(a.2 .0, b.2 .0), mix(a.2 .1, b.2 .1));
        let gap = self.slices[k].at.distance(self.slices[k + 1].at);
        let rise = if a.2 .0 > 0.0 && b.2 .0 > 0.0 {
            ((b.2 .0 - a.2 .0) / gap.max(1e-4)).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let twist = (turn / far.max(0.02)).clamp(-1.0, 1.0);
        let (sin, cos) = (a.1 * (TAU / WAYS as f32)).sin_cos();
        let out = Vec3::new(sin - twist * cos, -rise, cos + twist * sin);
        let slope = out.length();
        let frame = self.slices[k].turn.slerp(self.slices[k + 1].turn, t);
        Some(((far - radius) / slope + 4.0 * beyond, frame * (out / slope)))
    }
}

/// One arm with everything that hangs on it.
#[derive(Clone, Debug)]
struct Arm {
    root: usize,
    bones: Vec<usize>,
    /// Sections of the upper arm and of the forearm, with the share of their
    /// girth that must stay outside. Close to the armpit flesh meets flesh.
    rows: Vec<(Row, f32)>,
    /// Sections of the upper arm come first, this many.
    upper: usize,
    /// Points of the hand: bone, place in its frame and radius.
    beads: Vec<(usize, Vec3, f32)>,
}

impl Arm {
    /// The turn about the shoulder that frees the arm.
    fn clearance(&self, s: &Skeleton, stands: &[Stand], high: &[Stand]) -> Quat {
        let root = s.joints[self.root];
        let rows: Vec<_> = self.rows.iter().map(|(r, k)| (r.pose(s), *k)).collect();
        let beads: Vec<_> = self
            .beads
            .iter()
            .map(|&(b, at, r)| (s.joints[b] + s.turns[b] * at, r))
            .collect();
        let mut turn = Quat::IDENTITY;
        for _ in 0..24 {
            let (mut push, mut total, mut worst) = (Vec3::ZERO, 0.0, 0.0_f32);
            let mut press = |p: Vec3, low: bool, girth: &dyn Fn(Vec3) -> f32| {
                let around = stands.iter().chain(high.iter().filter(|_| low));
                for (gap, out) in around.filter_map(|c| c.probe(p)) {
                    let deep = girth(out) + AIR - gap;
                    let axis = (p - root).cross(out);
                    let lever = axis.length_squared();
                    if deep > 0.0 && lever > 1e-4 {
                        // Deeper points decide.
                        let w = deep * deep;
                        push += axis * (w * deep / lever);
                        total += w;
                        worst = worst.max(deep);
                    }
                }
            };
            for (i, (slice, share)) in rows.iter().enumerate() {
                let p = root + turn * (slice.at - root);
                let turned = Slice {
                    at: p,
                    turn: turn * slice.turn,
                    ..*slice
                };
                press(p, i >= self.upper, &|out| {
                    let (_, way) = turned.polar(p - out);
                    share * turned.radius(way).0
                });
            }
            for &(at, r) in &beads {
                press(root + turn * (at - root), true, &|_| r);
            }
            if worst < 2e-4 {
                break;
            }
            turn = (Quat::from_scaled_axis(1.2 * push / total) * turn).normalize();
        }
        turn
    }
}

/// A figure measured for its arms.
#[derive(Clone, Debug, Default)]
pub(super) struct Room {
    columns: Vec<Column>,
    /// The trunk with all of its clothes, as hair finds it.
    dressed: Option<Column>,
    /// What stands in the way of forearms and hands alone.
    collars: Vec<Column>,
    /// Shoulders, upper arms and forearms, for the hair that falls on them.
    sleeves: Vec<Column>,
    arms: Vec<Arm>,
    /// Thickness of the clothes over every point of the control mesh.
    cover: Vec<f32>,
}

/// What hair falls on in a pose: the trunk, the shoulders and the arms, with
/// everything worn on them.
pub(super) struct Barrier<'a>(Vec<Stand<'a>>);

impl Barrier<'_> {
    /// Moves a point out of the body, at least `air` away from it.
    pub fn clear(&self, mut p: Vec3, air: f32) -> Vec3 {
        for _ in 0..3 {
            let mut free = true;
            for stand in &self.0 {
                if let Some((gap, out)) = stand.probe(p).filter(|(gap, _)| *gap < air) {
                    p += out * (air - gap);
                    free = false;
                }
            }
            if free {
                break;
            }
        }
        p
    }
}

impl Room {
    pub fn cover(&self) -> &[f32] {
        &self.cover
    }

    pub fn barrier(&self, s: &Skeleton) -> Barrier<'_> {
        // The thighs come after the trunk, the head is measured on its own.
        let trunk = self
            .dressed
            .iter()
            .chain(self.columns.iter().take(1))
            .take(1);
        let all = trunk.chain(&self.collars).chain(&self.sleeves);
        Barrier(all.map(|c| c.pose(s)).collect())
    }

    /// Turns both arms out of the body, and nothing else.
    pub fn clear_arms(&self, s: &mut Skeleton) {
        let [stands, high] = [&self.columns, &self.collars]
            .map(|all| all.iter().map(|c| c.pose(s)).collect::<Vec<_>>());
        let clear = |a: &Arm| a.clearance(s, &stands, &high);
        let turns: Vec<_> = self.arms.iter().map(clear).collect();
        for (arm, turn) in self.arms.iter().zip(turns) {
            if turn == Quat::IDENTITY {
                continue;
            }
            let root = s.joints[arm.root];
            for &b in &arm.bones {
                s.joints[b] = root + turn * (s.joints[b] - root);
                s.turns[b] = (turn * s.turns[b]).normalize();
            }
        }
    }

    fn measure(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        still: &EvaluatedSculptedCharacter,
    ) -> Self {
        let bones = &asset.bones;
        let find = |role| bones.iter().position(|b| b.role == role);
        let mut s = Skeleton::solve(asset, params, &resolve_expression(params), None);
        s.shorten(asset, params);
        let (Some(hips), Some(head)) = (find(Hips), find(Head)) else {
            return Self::default();
        };
        let lift = still.pose.mats[hips].transform_point3(bones[hips].head_rest) - s.joints[hips];
        let cloud = Cloud::read(asset, still, lift);
        let scale = (1.0 + params.height_delta).clamp(0.75, 1.35);
        let step = 0.020 * scale;

        let spine: Vec<_> = [Hips, Spine, UpperSpine, Chest, UpperChest, Neck]
            .into_iter()
            .filter_map(find)
            .collect();
        let (s, cloud, spine) = (&s, &cloud, &spine[..]);
        // The trunk as arms find it, the same with all of its clothes, and
        // the collarbones with the neck.
        let torso = || {
            let (shoulder, knee) = (find(UpperArmL)?, find(LowerLegL)?);
            let top = s.joints[shoulder].y - 0.05 * scale;
            let bottom = cloud.lowest(Region::Trunk).max(s.joints[knee].y);
            let mut trunk = Column::default();
            let count = ((top - bottom) / step).max(1.0) as usize;
            for k in 0..=count {
                let y = bottom + step * k as f32;
                trunk.0.push(level(s, spine, y));
            }
            let mut cloth = trunk.clone();
            trunk.wrap(s, step, cloud.of(Region::Trunk));
            cloth.wrap(s, step, cloud.of(Region::Drape));
            let mut full = trunk.clone();
            full.put_on(&cloth, f32::MAX);
            trunk.put_on(&cloth, DRAPE);

            // The shoulders are a part of the collar, so only forearms and
            // hands keep away.
            let chin = s.joints[head].y;
            let mut collar = Column::default();
            // It overlaps the trunk, so nothing slips in between the two.
            let start = top - 2.0 * step;
            let count = ((chin - start) / step).max(1.0) as usize;
            for k in 0..=count {
                let y = start + step * k as f32;
                collar.0.push(level(s, spine, y));
            }
            let around = cloud.of(Region::Trunk).chain(cloud.of(Region::Drape));
            collar.wrap(s, step, around);
            Some([trunk, full, collar])
        };
        let thigh = |side: usize| {
            let (hip, knee) = [(UpperLegL, LowerLegL), (UpperLegR, LowerLegR)][side];
            let (hip, knee) = (find(hip)?, find(knee)?);
            let mut thigh = Column(along(s, hip, s.joints[knee], step, 0.05, 1.0));
            // From the knee upwards.
            thigh.0.reverse();
            thigh.wrap(s, step, cloud.of(Region::Leg(side)));
            Some(thigh)
        };
        let dome = || {
            let skull: Vec<_> = cloud.of(Region::Head).collect();
            if skull.is_empty() {
                return None;
            }
            let (lo, hi) = skull
                .iter()
                .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let axis = (lo + hi) * 0.5;
            let count = ((hi.y - lo.y) / step).max(1.0) as usize;
            let rows = (0..=count).map(|k| {
                let at = Vec3::new(axis.x, lo.y + step * k as f32, axis.z);
                Row::new(s, [head; 2], 0.0, at, Quat::IDENTITY)
            });
            let mut dome = Column(rows.collect());
            dome.wrap(s, step, skull.iter().copied());
            Some(dome)
        };
        let limb = |side: usize| {
            let roles = [[UpperArmL, LowerArmL, HandL], [UpperArmR, LowerArmR, HandR]][side];
            let [Some(upper), Some(lower), Some(hand)] = roles.map(find) else {
                return None;
            };
            Some([upper, lower, hand])
        };
        let arm = |side: usize| {
            let state = params.limb_presence[side];
            let bones = limb(side).filter(|_| state != LimbState::Absent)?;
            let whole = state == LimbState::Full;
            Some(Arm::measure(asset, s, cloud, bones, side, whole))
        };
        let sleeves = |side: usize| {
            let Some([upper, lower, hand]) =
                limb(side).filter(|_| params.limb_presence[side] == LimbState::Full)
            else {
                return Vec::new();
            };
            let mut out: Vec<_> = shoulder(s, spine, upper, cloud, step, scale)
                .into_iter()
                .collect();
            for (bone, end, from) in [(upper, lower, -0.12), (lower, hand, 0.0)] {
                let mut sleeve = Column(along(s, bone, s.joints[end], step, from, 1.0));
                sleeve.0.reverse();
                let skin = cloud.of(Region::Arm(side));
                sleeve.wrap(s, step, skin.chain(cloud.of(Region::Sleeve(side))));
                out.push(sleeve);
            }
            out
        };
        // Every part is measured on its own.
        std::thread::scope(|threads| {
            let (thigh, arm, sleeves) = (&thigh, &arm, &sleeves);
            let thighs = [0, 1].map(|side| threads.spawn(move || thigh(side)));
            let arms = [0, 1].map(|side| threads.spawn(move || arm(side)));
            let sleeves = [0, 1].map(|side| threads.spawn(move || sleeves(side)));
            let dome = threads.spawn(dome);
            let cover = threads.spawn(|| clothes(asset, still));
            let (mut columns, mut dressed, mut collars) = (Vec::new(), None, Vec::new());
            if let Some([trunk, full, collar]) = torso() {
                columns.push(trunk);
                dressed = Some(full);
                collars.push(collar);
            }
            columns.extend(thighs.into_iter().filter_map(joined));
            columns.extend(joined(dome));
            Self {
                columns,
                dressed,
                collars,
                sleeves: sleeves.into_iter().flat_map(joined).collect(),
                arms: arms.into_iter().filter_map(joined).collect(),
                cover: joined(cover),
            }
        })
    }
}

/// How far everything worn stands off the skin.
fn clothes(asset: &SculptedCharacterAsset, still: &EvaluatedSculptedCharacter) -> Vec<f32> {
    let is_skin = |layer, material| layer == SubmeshLayer::L3Body && material == 7;
    let drawn = still
        .submeshes
        .iter()
        .find(|s| is_skin(s.layer, s.material_id));
    let rest = drawn.and_then(|s| asset.submeshes.iter().find(|r| r.name == s.name));
    let (Some(drawn), Some(rest)) = (drawn, rest) else {
        return Vec::new();
    };
    let worn = still.submeshes.iter().filter(|s| {
        let part = s.vertices.first().and_then(|v| Region::of_part(v.part_id));
        !matches!(part, None | Some(Region::Head | Region::Nowhere))
    });
    let threads = worn.flat_map(|s| {
        let every = (s.vertices.len() / 5000).max(1);
        s.vertices.iter().step_by(every).map(|v| v.pos)
    });
    let skin = &drawn.vertices[..rest.vertices.len().min(drawn.vertices.len())];
    hair::ground::cover(skin, &rest.quads, threads)
}

/// The section of the trunk at a height, carried by the nearest vertebrae.
fn level(s: &Skeleton, spine: &[usize], y: f32) -> Row {
    let last = spine.len() - 1;
    let above = spine.iter().position(|&b| s.joints[b].y > y);
    let i = above.unwrap_or(last).saturating_sub(1).min(last - 1);
    let (a, b) = (s.joints[spine[i]], s.joints[spine[i + 1]]);
    let t = ((y - a.y) / (b.y - a.y).max(1e-3)).clamp(0.0, 1.0);
    let at = a.lerp(b, t).with_y(y);
    // In the middle of a bone it leads alone, at a joint both share.
    let (other, mix) = if t >= 0.5 {
        (spine[i + 1], t - 0.5)
    } else if i > 0 {
        (spine[i - 1], 0.5 - t)
    } else {
        (spine[i], 0.0)
    };
    Row::new(s, [spine[i], other], mix, at, Quat::IDENTITY)
}

/// The slope from the neck to the arm, in sections along the collarbone. Only
/// its upper side counts, below it lies the trunk.
fn shoulder(
    s: &Skeleton,
    spine: &[usize],
    arm: usize,
    cloud: &Cloud,
    step: f32,
    scale: f32,
) -> Option<Column> {
    const REACH: f32 = 0.105;
    let chest = *spine.get(spine.len().checked_sub(2)?)?;
    let joint = s.joints[arm];
    let from = Vec3::new(
        0.18 * joint.x,
        joint.y + 0.004 * scale,
        joint.z - 0.016 * scale,
    );
    let to = joint + Vec3::new(0.036 * scale * joint.x.signum(), -0.012 * scale, 0.0);
    let line = to - from;
    let turn = Quat::from_rotation_arc(Vec3::Y, line.normalize_or(Vec3::Y));
    let count = (line.length() / step).max(1.0) as usize;
    let rows = (0..=count).map(|k| {
        let t = k as f32 / count as f32;
        // The end moves with the arm, the start with the chest.
        let mix = 0.75 * smoothstep01((t - 0.35) / 0.65);
        Row::new(s, [chest, arm], mix, from + line * t, turn)
    });
    let mut column = Column(rows.collect());
    let parts = [
        Region::Trunk,
        Region::Drape,
        Region::Arm(0),
        Region::Arm(1),
        Region::Sleeve(0),
        Region::Sleeve(1),
    ];
    let near = parts.into_iter().flat_map(|r| cloud.of(r)).filter(|p| {
        let t = (*p - from).dot(line) / line.length_squared();
        let axis = from + line * t.clamp(0.0, 1.0);
        p.y > axis.y - 0.01 * scale && p.distance(axis) < REACH * scale
    });
    column.wrap(s, step, near);
    Some(column)
}

/// Sections of a limb between two shares of the way from a joint to `end`.
fn along(s: &Skeleton, bone: usize, end: Vec3, step: f32, from: f32, to: f32) -> Vec<Row> {
    let start = s.joints[bone];
    let line = start - end;
    let turn = Quat::from_rotation_arc(Vec3::Y, line.normalize_or(Vec3::Y));
    let count = (line.length() * (to - from) / step).max(1.0) as usize;
    (0..=count)
        .map(|k| {
            let t = from + (to - from) * k as f32 / count as f32;
            Row::new(s, [bone; 2], 0.0, start.lerp(end, t), turn)
        })
        .collect()
}

impl Arm {
    fn measure(
        asset: &SculptedCharacterAsset,
        s: &Skeleton,
        cloud: &Cloud,
        [upper, lower, hand]: [usize; 3],
        side: usize,
        whole: bool,
    ) -> Self {
        let bones = asset.below(upper);
        let step = 0.034;
        let mut parts = vec![(along(s, upper, s.joints[lower], step, 0.36, 1.0), true)];
        if whole {
            parts.push((along(s, lower, s.joints[hand], step, 0.08, 1.0), false));
        }
        let mut rows = Vec::new();
        let count = parts[0].0.len();
        for (sections, near) in parts {
            let mut skin = Column(sections);
            let mut dressed = skin.clone();
            skin.wrap(s, step, cloud.of(Region::Arm(side)));
            dressed.wrap(s, step, cloud.of(Region::Sleeve(side)));
            let count = skin.0.len();
            skin.put_on(&dressed, SLEEVE);
            for (k, row) in skin.0.into_iter().enumerate() {
                let t = 0.36 + 0.64 * k as f32 / (count - 1).max(1) as f32;
                let share = if near {
                    0.45 + 0.55 * smoothstep01((t - 0.36) / 0.34)
                } else {
                    1.0
                };
                rows.push((row, share));
            }
        }
        let mut beads = Vec::new();
        for &b in bones.iter().filter(|_| whole) {
            let bone = &asset.bones[b];
            let finger = ["Thumb_", "Index_", "Middle_", "Ring_", "Little_"]
                .iter()
                .any(|f| bone.name.starts_with(f));
            if !finger {
                continue;
            }
            let girth = cloud.girth(asset, b);
            beads.push((b, Vec3::ZERO, girth));
            if bone.name.contains("_03") {
                let tip = (bone.tail_rest - bone.head_rest) * s.size(b);
                beads.push((b, tip, 0.8 * girth));
            }
        }
        Self {
            root: upper,
            bones,
            rows,
            upper: count,
            beads,
        }
    }
}

/// Points of the finished surface, sorted by the part of the body.
struct Cloud {
    points: Vec<(Region, Vec3)>,
    /// Mean distance of the skin from each bone, metres.
    girths: Vec<f32>,
}

impl Cloud {
    fn read(
        asset: &SculptedCharacterAsset,
        still: &EvaluatedSculptedCharacter,
        lift: Vec3,
    ) -> Self {
        let bones = &asset.bones;
        let region: Vec<_> = {
            let mut region = vec![Region::Trunk; bones.len()];
            let limbs = [
                (Head, Region::Head),
                (UpperArmL, Region::Arm(0)),
                (UpperArmR, Region::Arm(1)),
                (UpperLegL, Region::Leg(0)),
                (UpperLegR, Region::Leg(1)),
                (LowerLegL, Region::Nowhere),
                (LowerLegR, Region::Nowhere),
            ];
            for (root, part) in limbs {
                if let Some(root) = bones.iter().position(|b| b.role == root) {
                    for b in asset.below(root) {
                        region[b] = part;
                    }
                }
            }
            region
        };
        let mut points = Vec::new();
        let mut girths = vec![(0.0_f32, 0.0_f32); bones.len()];
        let skin = |m: &str| asset.submeshes.iter().find(|sm| sm.name == m);
        for sm in &still.submeshes {
            let at = |i: u32| sm.vertices[i as usize].pos - lift;
            if sm.layer == SubmeshLayer::L3Body && sm.material_id == 7 {
                let Some(rest) = skin(&sm.name) else { continue };
                // The heaviest bone owns a vertex.
                let owner: Vec<_> = rest
                    .vertices
                    .iter()
                    .map(|v| {
                        let k = (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]));
                        usize::from(v.joints[k.unwrap_or(0)]).min(bones.len() - 1)
                    })
                    .collect();
                for (v, &b) in rest.vertices.iter().zip(&owner) {
                    let bone = &bones[b];
                    let line = bone.tail_rest - bone.head_rest;
                    let t = (v.pos - bone.head_rest).dot(line) / line.length_squared().max(1e-8);
                    let far = v.pos.distance(bone.head_rest + line * t.clamp(0.0, 1.0));
                    girths[b].0 += far;
                    girths[b].1 += 1.0;
                }
                for t in sm.indices.chunks_exact(3) {
                    let parts = [0, 1, 2].map(|k| region[owner[t[k] as usize]]);
                    // Middles of the edges halve the distance between points.
                    for (i, j) in [(0, 0), (0, 1), (1, 1), (1, 2), (2, 2), (2, 0)] {
                        let p = (at(t[i]) + at(t[j])) * 0.5;
                        if parts[i] == parts[j] {
                            points.push((parts[i], p));
                            // The upper thigh also shapes the hips.
                            if matches!(parts[i], Region::Leg(_)) {
                                points.push((Region::Hip, p));
                            }
                        }
                    }
                }
            } else if let Some((id, part)) = sm
                .vertices
                .first()
                .and_then(|v| Some((v.part_id, Region::of_part(v.part_id)?)))
            {
                let part = match part {
                    Region::Trunk if Region::is_soft(id) => Region::Drape,
                    Region::Leg(_) if Region::is_soft(id) => continue,
                    part => part,
                };
                // Cloth is woven much finer than the rows lie.
                let every = (sm.vertices.len() / 4000).max(1);
                let thread = sm.vertices.iter().step_by(every);
                points.extend(thread.map(|v| (part, v.pos - lift)));
            }
        }
        let girths = girths.iter().map(|&(sum, n)| sum / f32::max(n, 1.0));
        Self {
            points,
            girths: girths.collect(),
        }
    }

    fn lowest(&self, region: Region) -> f32 {
        let heights = self.points.iter().filter(|(r, _)| *r == region);
        heights.map(|(_, p)| p.y).fold(f32::MAX, f32::min)
    }

    fn of(&self, region: Region) -> impl Iterator<Item = Vec3> + '_ {
        let floor = match region {
            Region::Trunk => self.lowest(Region::Trunk),
            _ => f32::MIN,
        };
        self.points.iter().filter_map(move |&(r, p)| {
            let hip = region == Region::Trunk && r == Region::Hip && p.y > floor - 0.01;
            (r == region || hip).then_some(p)
        })
    }

    /// Half the thickness of a finger, from the bind pose.
    fn girth(&self, asset: &SculptedCharacterAsset, bone: usize) -> f32 {
        let own = self.girths[bone];
        if own > 0.0 {
            own
        } else {
            0.2 * asset.bones[bone].rest_len
        }
    }
}

impl SculptedCharacterAsset {
    /// A bone and everything below it.
    pub(super) fn below(&self, root: usize) -> Vec<usize> {
        below(&self.bones, root)
    }

    /// The figure measured for its arms. `params` must be resolved.
    pub(super) fn room(&self, params: &CausalDeformParams) -> Arc<Room> {
        let figure = params.standing();
        self.rooms.find(&figure).unwrap_or_else(|| {
            let still = evaluate(self, &figure, MeshDetailLevel::Draft, None);
            let room = Room::measure(self, &figure, &still);
            self.rooms.keep(figure, room)
        })
    }

    /// The same, unless the figure still has to be measured.
    pub(super) fn known_room(&self, params: &CausalDeformParams) -> Option<Arc<Room>> {
        self.rooms.find(&params.standing())
    }
}

/// Measured figures.
pub(super) type Rooms = Shelf<CausalDeformParams, Room>;

impl CausalDeformParams {
    /// The character without motion, gesture and mood.
    pub(super) fn at_ease(&self) -> Self {
        Self {
            shoulder_abduction_deg: 0.0,
            elbow_flex_deg: 0.0,
            finger_curl: [0.0; 2],
            head_yaw_deg: 0.0,
            head_pitch_deg: 0.0,
            head_roll_deg: 0.0,
            torso_lean_deg: 0.0,
            linea: super::linea::Fitting {
                look: super::linea::Look {
                    pull: 0.,
                    ..self.linea.look
                },
                offsets: Default::default(),
                cloth: Vec3::ZERO,
                ..self.linea.clone()
            },
            soft_offsets: SoftTissueFrameOffsets::default(),
            action: ActionPose::default(),
            reach: Default::default(),
            motion_offset_y: 0.0,
            motion_sway_x: 0.0,
            motion_twist_deg: 0.0,
            breath_phase: 0.0,
            hair_offsets: Vec::new(),
            face_motion: FaceMotion::default(),
            face_pose: FacePose::default(),
            expression_preset: FacialExpressionPreset::Neutral,
            expression_intensity: 0.0,
            blink_weight: 0.0,
            jaw_open: 0.0,
            eye_yaw_deg: 0.0,
            eye_pitch_deg: 0.0,
            ..self.clone()
        }
    }

    /// The same figure and clothes, with nothing in them that a motion, a
    /// gesture, a mood, a hairdresser or a colour could change.
    fn standing(&self) -> Self {
        let plain = Self::default();
        Self {
            eye_hue_deg: 0.0,
            motif: Default::default(),
            hair_style: 0,
            hair: plain.hair,
            linea: super::linea::Fitting {
                look: super::linea::Look {
                    pull: 0.,
                    tint: Default::default(),
                    ..self.linea.look
                },
                ..Default::default()
            },
            design: Design {
                drawn: self.design.drawn,
                adult: self.design.adult,
                layers: self.design.layers,
                ..plain.design
            },
            closet: Closet {
                hat: Headwear::None,
                dyes: Default::default(),
                prints: Default::default(),
                ..self.closet
            },
            skin_color_linear: plain.skin_color_linear,
            hair_color_linear: plain.hair_color_linear,
            outfit_color_linear: plain.outfit_color_linear,
            face_detail: FaceDetailParams::default(),
            ..self.at_ease()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;
    use super::super::{deform_sculpted_character, Reach};
    use super::*;
    use studio_schema::BustPreset;

    type Edit = fn(&mut CausalDeformParams);

    /// Figures whose arms have the least room.
    const FIGURES: [(&str, Edit); 5] = [
        ("canon", |_| ()),
        ("curves", |p| {
            p.set_bust(BustPreset::Large);
            (p.bust_size, p.glute_volume, p.glute_width) = (1.6, 1.2, 0.8);
            (p.pelvis_width, p.shoulder_width) = (0.8, -0.6);
        }),
        ("heavy", |p| {
            (p.body_fat, p.belly_size, p.waist_fat) = (1.0, 1.0, 1.0);
            (p.thigh_fat, p.arm_fat) = (1.0, 0.8);
        }),
        ("strong", |p| {
            (p.muscle_mass, p.shoulder_width) = (1.0, 0.6);
            (p.arm_length, p.hand_size) = (-0.4, 0.6);
        }),
        ("dressed", |p| {
            *p = CausalDeformParams {
                bust_size: p.bust_size,
                ..CausalDeformParams::astra()
            }
        }),
    ];

    fn reach(wrist: [f32; 3], elbow: [f32; 3], turn_deg: f32) -> [Reach; 2] {
        [Reach {
            weight: 1.0,
            wrist: wrist.into(),
            elbow: elbow.into(),
            turn_deg,
            bend_deg: 10.0,
        }; 2]
    }

    /// Poses that would lead the arms through the body.
    const POSES: [(&str, Edit); 9] = [
        ("pressed", |p| p.shoulder_abduction_deg = -35.0),
        ("drawn in", |p| {
            (p.action.arm_in, p.shoulder_abduction_deg) = (24.0, -10.0);
        }),
        ("stride", |p| {
            (p.action.shoulder, p.action.elbow) = ([46.0, -46.0], [70.0, 40.0]);
            p.action.arm_in = 18.0;
        }),
        ("twist", |p| {
            (p.motion_twist_deg, p.torso_lean_deg, p.hip_tilt_deg) = (28.0, 12.0, 7.0);
            p.shoulder_abduction_deg = -20.0;
        }),
        ("seat", |p| {
            (p.action.thigh, p.action.knee) = ([80.0; 2], [80.0; 2]);
            (p.action.shoulder, p.action.elbow) = ([25.0; 2], [30.0; 2]);
        }),
        ("hips", |p| {
            p.reach = reach([0.10, -0.62, 0.10], [1.0, 0.0, -0.3], 40.0);
        }),
        ("behind", |p| {
            p.reach = reach([-0.12, -0.72, -0.30], [0.9, -0.2, -0.3], 30.0);
        }),
        ("heart", |p| {
            p.reach = reach([-0.20, -0.18, 0.22], [0.7, -0.7, 0.0], 0.0);
        }),
        ("cheek", |p| {
            p.reach = reach([-0.20, 0.18, 0.24], [0.4, -0.9, 0.0], 0.0);
        }),
    ];

    #[test]
    fn no_pose_leads_an_arm_through_the_body() {
        for name in ["female", "male"] {
            let asset = asset(name);
            std::thread::scope(|threads| {
                for (figure, shape) in FIGURES {
                    let asset = &asset;
                    threads.spawn(move || {
                        for (pose, bend) in POSES {
                            let mut p = CausalDeformParams::default();
                            shape(&mut p);
                            bend(&mut p);
                            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
                            let deep = ch.arm_overlap(asset) * 1000.0;
                            assert!(deep < 0.5, "{name} {figure} {pose}: {deep:.1} mm");
                        }
                    });
                }
            });
        }
    }

    #[test]
    fn a_free_arm_is_left_alone_and_a_pressed_one_keeps_its_length() {
        let asset = asset("female");
        let expr = resolve_expression(&CausalDeformParams::default());
        let joints = |abduction: f32, arm_in: f32, guarded: bool| {
            let mut p = CausalDeformParams {
                shoulder_abduction_deg: abduction,
                ..Default::default()
            };
            p.action.arm_in = arm_in;
            let room = asset.room(&p);
            Skeleton::solve(asset, &p, &expr, guarded.then_some(&*room)).joints
        };
        assert_eq!(joints(35.0, 0.0, true), joints(35.0, 0.0, false));

        let [held, free] = [true, false].map(|guarded| joints(-30.0, 30.0, guarded));
        let at = |role| asset.bones.iter().position(|b| b.role == role).unwrap();
        let [shoulder, elbow, hand] = [UpperArmL, LowerArmL, HandL].map(at);
        assert!(held[hand].x > free[hand].x + 0.05);
        assert_eq!(held[shoulder], free[shoulder]);
        for (a, b) in [(shoulder, elbow), (elbow, hand), (shoulder, hand)] {
            let long = |j: &[Vec3]| j[a].distance(j[b]);
            assert!((long(&held) - long(&free)).abs() < 1e-5);
        }
    }

    #[test]
    fn a_figure_is_measured_once_for_all_of_its_motion() {
        // A copy remembers nothing of what other tests have asked for.
        let asset = asset("female").clone();
        let still = CausalDeformParams::default();
        let room = asset.room(&still);
        let mut moved = still.clone();
        moved.action.shoulder = [30.0, -30.0];
        moved.soft_offsets.glute_l.disp_m.y = 0.01;
        moved.hair_offsets = vec![[Vec3::X; 7]];
        (
            moved.blink_weight,
            moved.breath_phase,
            moved.motion_twist_deg,
        ) = (1.0, 0.4, 12.0);
        moved.reach = reach([0.1, -0.6, 0.1], [1.0, 0.0, 0.0], 0.0);
        assert!(Arc::ptr_eq(&room, &asset.room(&moved)));
        // Neither hair and its colour nor a hat takes room from the arms.
        for hair_style in 0..=CausalDeformParams::DESIGNED_HAIR {
            moved.hair_style = hair_style;
            moved.hair.volume = 0.1 * f32::from(hair_style);
            moved.design.tips = moved.hair.volume;
            moved.closet.hat = Headwear::ALL[usize::from(hair_style) % 5];
            assert!(Arc::ptr_eq(&room, &asset.room(&moved)));
        }
        // Another body needs another measure.
        let mut other = still.clone();
        other.waist_fat = 0.1;
        assert!(asset.known_room(&other).is_none());
        let wider = asset.room(&other);
        assert!(!Arc::ptr_eq(&room, &wider));
        assert!(Arc::ptr_eq(&wider, &asset.known_room(&other).unwrap()));
        assert!(Arc::ptr_eq(&room, &asset.known_room(&moved).unwrap()));
    }
}
