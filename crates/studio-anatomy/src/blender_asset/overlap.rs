//! How deep one part of a finished figure lies inside another. Checks for
//! tests and tools: they count the triangles of the drawn skin and know
//! nothing of the columns that keep arms and hair outside.
use std::collections::HashMap;

use super::couture::closet::{Bottom, Closet};
use super::{
    BoneRole::{self, *},
    EvaluatedSculptedCharacter, SculptedCharacterAsset, SubmeshLayer, Vec3,
};

const CELL: f32 = 0.015;
/// Clothes of the closet that lie close to the body.
const WORN: fn(u32) -> bool = |id| matches!(id, 270..=278 | 282..=284);
const HAT: u32 = 279;
/// Darker faces are linings and turned edges.
const OUTSIDE: f32 = 0.85;

fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

/// A closed skin, sorted by the cells its triangles cover from two sides.
struct Solid {
    faces: Vec<[Vec3; 3]>,
    /// Seen along X, then along Z.
    grids: [HashMap<(i32, i32), Vec<u32>>; 2],
}

impl Solid {
    fn new(faces: Vec<[Vec3; 3]>) -> Self {
        let grid = |axis: usize| {
            let mut map: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
            for (i, t) in faces.iter().enumerate() {
                let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                for y in cell(lo.y)..=cell(hi.y) {
                    for z in cell(lo[axis])..=cell(hi[axis]) {
                        map.entry((y, z)).or_default().push(i as u32);
                    }
                }
            }
            map
        };
        let grids = [grid(2), grid(0)];
        Self { faces, grids }
    }

    /// Distances along an axis at which a line through the point meets the
    /// skin.
    fn hits(&self, p: Vec3, along: usize) -> Vec<f32> {
        let (map, across) = if along == 0 {
            (&self.grids[0], 2)
        } else {
            (&self.grids[1], 0)
        };
        let near = map.get(&(cell(p.y), cell(p[across])));
        near.into_iter()
            .flatten()
            .filter_map(|&i| {
                let t = self.faces[i as usize].map(|v| v - p);
                let edge = |a: Vec3, b: Vec3| a.y * b[across] - a[across] * b.y;
                let w = [edge(t[1], t[2]), edge(t[2], t[0]), edge(t[0], t[1])];
                let inside = w.iter().all(|&v| v > 0.0) || w.iter().all(|&v| v < 0.0);
                let sum: f32 = w.iter().sum();
                inside.then(|| (0..3).map(|k| t[k][along] * w[k]).sum::<f32>() / sum)
            })
            .collect()
    }

    /// Depth of a point under the skin, zero outside.
    fn depth(&self, p: Vec3) -> f32 {
        let (x, z) = (self.hits(p, 0), self.hits(p, 2));
        let odd = |h: &[f32], way: f32| h.iter().filter(|d| **d * way > 0.0).count() % 2 == 1;
        let votes = [odd(&x, 1.0), odd(&x, -1.0), odd(&z, 1.0), odd(&z, -1.0)];
        if votes.iter().filter(|v| **v).count() < 3 {
            return 0.0;
        }
        x.iter().chain(&z).map(|d| d.abs()).fold(f32::MAX, f32::min)
    }
}

/// A triangle of the skin or of a garment.
pub(super) struct Face {
    at: [Vec3; 3],
    normal: Vec3,
    /// Id of the garment, zero for the skin.
    part: u32,
    /// Linings and turned edges sit in permanent shade.
    shade: f32,
}

/// Faces that a short ray can meet, sorted into the cells of a grid.
pub(super) struct Faces {
    all: Vec<Face>,
    low: Vec3,
    size: [usize; 3],
    /// The faces of a cell lie between two entries of `start`.
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Faces {
    pub fn new(faces: impl Iterator<Item = ([Vec3; 3], u32, f32)>) -> Self {
        let face = |(at, part, shade): ([Vec3; 3], u32, f32)| Face {
            at,
            normal: (at[1] - at[0]).cross(at[2] - at[0]).normalize_or_zero(),
            part,
            shade,
        };
        let all: Vec<_> = faces.map(face).collect();
        let corners = || all.iter().flat_map(|f| f.at);
        let low = corners().fold(Vec3::MAX, Vec3::min).min(Vec3::ZERO);
        let high = corners().fold(Vec3::MIN, Vec3::max).max(Vec3::ZERO);
        let size = ((high - low) / CELL).to_array().map(|v| v as usize + 1);
        let mut out = Self {
            all,
            low,
            size,
            start: vec![0; size[0] * size[1] * size[2] + 1],
            list: Vec::new(),
        };
        // Count the faces of every cell, then put them there.
        for i in 0..out.all.len() {
            for c in out.cells(i) {
                out.start[c + 1] += 1;
            }
        }
        for c in 1..out.start.len() {
            out.start[c] += out.start[c - 1];
        }
        out.list = vec![0; out.start[out.start.len() - 1] as usize];
        let mut next = out.start.clone();
        for i in 0..out.all.len() {
            for c in out.cells(i) {
                out.list[next[c] as usize] = i as u32;
                next[c] += 1;
            }
        }
        out
    }

    fn place(&self, p: Vec3) -> [usize; 3] {
        let q = ((p - self.low) / CELL).to_array();
        std::array::from_fn(|k| (q[k].max(0.0) as usize).min(self.size[k] - 1))
    }

    fn cell(&self, [x, y, z]: [usize; 3]) -> usize {
        x + self.size[0] * (y + self.size[1] * z)
    }

    /// Cells that a face touches with its bounds.
    fn cells(&self, face: usize) -> Vec<usize> {
        let [a, b, c] = self.all[face].at;
        let low = self.place(a.min(b).min(c));
        let high = self.place(a.max(b).max(c));
        let mut out = Vec::with_capacity(8);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                out.extend((low[0]..=high[0]).map(|x| self.cell([x, y, z])));
            }
        }
        out
    }

    /// Way along a ray to the first of the asked faces that looks the asked
    /// way: along with the ray for a positive `side`, against it for a
    /// negative one. A way out must be clear, while a way in counts at any
    /// slant.
    pub fn hit(
        &self,
        ray: Ray,
        reach: f32,
        side: f32,
        keep: impl Fn(&Face) -> bool,
    ) -> Option<f32> {
        let Ray { from, way } = ray;
        let steps = (reach / (0.5 * CELL)).ceil() as usize;
        let mut last = None;
        let mut best = reach;
        for k in 0..=steps {
            let far = reach * k as f32 / steps as f32;
            // A cell farther away cannot hold anything nearer.
            if far > best + CELL {
                break;
            }
            let cell = self.cell(self.place(from + way * far));
            if last.replace(cell) == Some(cell) {
                continue;
            }
            let [a, b] = [cell, cell + 1].map(|c| self.start[c] as usize);
            for &i in &self.list[a..b] {
                let face = &self.all[i as usize];
                let slope = face.normal.dot(way);
                if slope * side < if side > 0.0 { 0.25 } else { 0.01 } || !keep(face) {
                    continue;
                }
                let t = &face.at;
                let far = (t[0] - from).dot(face.normal) / slope;
                if !(0.0..best).contains(&far) {
                    continue;
                }
                let q = from + way * far;
                let inside = (0..3).all(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    (b - a).cross(q - a).dot(face.normal) >= 0.0
                });
                if inside {
                    best = far;
                }
            }
        }
        (best < reach).then_some(best)
    }

    /// True when most of the ways out of a point end at the asked faces, in a
    /// fold or below another garment.
    fn hides(&self, ray: Ray, reach: f32, keep: impl Fn(&Face) -> bool) -> bool {
        let shut = ray.fan().into_iter().filter(|way| {
            let ray = Ray::new(ray.from + *way * 1e-4, *way);
            [1.0, -1.0]
                .iter()
                .any(|side| self.hit(ray, reach, *side, &keep).is_some())
        });
        shut.count() >= 3
    }

    /// The shortest way out for a point that lies inside, with its direction,
    /// where the ray leads out of its own surface. None for a point outside.
    /// Clothes are open at their ends, so most of the rays have to agree.
    fn within(&self, ray: Ray, reach: f32, keep: impl Fn(&Face) -> bool) -> Option<(f32, Vec3)> {
        let out = |way: Vec3| {
            let ray = Ray { way, ..ray };
            let out = self.hit(ray, reach, 1.0, &keep)?;
            self.hit(ray, out, -1.0, &keep)
                .is_none()
                .then_some((out, way))
        };
        let ways = ray.fan();
        out(ways[0])?;
        let found: Vec<_> = ways.into_iter().filter_map(out).collect();
        let nearest = found.iter().min_by(|a, b| a.0.total_cmp(&b.0)).copied();
        nearest.filter(|_| found.len() >= 3)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Ray {
    from: Vec3,
    way: Vec3,
}

impl Ray {
    pub fn new(from: Vec3, way: Vec3) -> Self {
        Self { from, way }
    }

    /// The way itself and four others around it, halfway to the side.
    fn fan(&self) -> [Vec3; 5] {
        let side = self.way.any_orthonormal_vector();
        let up = self.way.cross(side);
        [Vec3::ZERO, side, -side, up, -up].map(|w| (self.way + w).normalize_or(self.way))
    }
}

/// Where one surface lies wrong against another, and by how much.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Clash {
    /// Metres.
    pub deep: f32,
    pub at: Vec3,
    /// Id of the garment.
    pub part: u32,
}

impl Clash {
    fn worse(self, other: Self) -> Self {
        if other.deep > self.deep {
            other
        } else {
            self
        }
    }
}

impl EvaluatedSculptedCharacter {
    /// The skin that is drawn, and the clothes of the closet.
    fn layers(&self) -> Faces {
        let worn = |part| WORN(part) || part == HAT;
        let layers = self.submeshes.iter().filter_map(|sm| {
            let part = sm.vertices.first()?.part_id;
            match sm.layer {
                SubmeshLayer::L3Body if sm.material_id == 7 => Some((sm, 0)),
                _ => worn(part).then_some((sm, part)),
            }
        });
        Faces::new(layers.flat_map(|(sm, part)| {
            sm.indices.chunks_exact(3).map(move |t| {
                let v = [0, 1, 2].map(|k| &sm.vertices[t[k] as usize]);
                let shade = if part == 0 {
                    1.0
                } else {
                    v.iter().map(|v| v.color[3]).fold(1.0, f32::min)
                };
                (v.map(|v| v.pos), part, shade)
            })
        }))
    }

    /// Middles and normals of the outer faces of the clothes from the closet.
    fn cloth<'a>(
        &'a self,
        parts: impl Fn(u32) -> bool + 'a,
    ) -> impl Iterator<Item = (Clash, Vec3)> + 'a {
        let worn = self.submeshes.iter().filter_map(move |sm| {
            let part = sm.vertices.first()?.part_id;
            parts(part).then_some((sm, part))
        });
        worn.flat_map(|(sm, part)| {
            sm.indices.chunks_exact(3).filter_map(move |t| {
                let v = [0, 1, 2].map(|k| &sm.vertices[t[k] as usize]);
                let outer = v.iter().all(|v| v.color[3] > OUTSIDE);
                let normal = v.iter().map(|v| v.normal).sum::<Vec3>().normalize_or_zero();
                let at = v.iter().map(|v| v.pos).sum::<Vec3>() / 3.0;
                outer.then_some((
                    Clash {
                        deep: 0.0,
                        at,
                        part,
                    },
                    normal,
                ))
            })
        })
    }

    /// The deepest places of clothes that go wrong: where the skin stands out
    /// through the closet, and where a lower garment stands out through the
    /// one that is worn over it.
    #[must_use]
    pub fn cloth_clashes(&self, asset: &SculptedCharacterAsset, closet: &Closet) -> [Clash; 2] {
        let layers = self.layers();
        [
            self.skin_through_cloth(asset, &layers),
            self.cloth_through_cloth(closet, &layers),
        ]
    }

    /// An arm pressed to the side and a thigh on the calf may lie on the
    /// cloth.
    fn skin_through_cloth(&self, asset: &SculptedCharacterAsset, layers: &Faces) -> Clash {
        let Some(sm) = self.skin() else {
            return Clash::default();
        };
        let Some(rest) = asset.submeshes.iter().find(|r| r.name == sm.name) else {
            return Clash::default();
        };
        let limb = |roots: [BoneRole; 2]| {
            let mut own = vec![false; asset.bones.len()];
            for root in roots {
                let root = asset.bones.iter().position(|b| b.role == root);
                for b in root.into_iter().flat_map(|root| asset.below(root)) {
                    own[b] = true;
                }
            }
            own
        };
        let arms = limb([UpperArmL, UpperArmR]);
        let mut thighs = limb([UpperLegL, UpperLegR]);
        for (own, shin) in thighs.iter_mut().zip(limb([LowerLegL, LowerLegR])) {
            *own &= !shin;
        }
        // Arm and thigh of the skin next to a point.
        let next = |p: Vec3| {
            let all = rest.vertices.iter().zip(&sm.vertices);
            let near = all.min_by(|a, b| {
                let [a, b] = [a, b].map(|(_, v)| v.pos.distance_squared(p));
                a.total_cmp(&b)
            });
            near.map_or([false; 2], |(r, _)| {
                let on = |k: usize, own: &[bool]| own[usize::from(r.joints[k])];
                // The fold of the knee belongs to both parts of the leg.
                let thigh = (0..4).filter(|&k| on(k, &thighs)).map(|k| r.weights[k]);
                [on(0, &arms), thigh.sum::<f32>() > 0.01]
            })
        };
        let skin = |f: &Face| f.part == 0;
        let mut worst = Clash::default();
        for (spot, n) in self.cloth(WORN) {
            let Some((deep, way)) = layers.within(Ray::new(spot.at, n), 0.040, skin) else {
                continue;
            };
            if deep <= worst.deep {
                continue;
            }
            // Nobody sees it below another piece or between the legs.
            let out = Ray::new(spot.at + n * deep, n);
            if layers.hides(out, 0.12, |_| true) {
                continue;
            }
            let [arm, thigh] = next(spot.at + way * deep);
            let pressed = match spot.part {
                270 | 273 | 276 | 284 => arm,
                282 | 283 => thigh,
                _ => false,
            };
            if !pressed {
                worst = Clash { deep, ..spot };
            }
        }
        worst
    }

    /// A tucked top belongs below the waistband, and leggings into the shoes.
    fn cloth_through_cloth(&self, closet: &Closet, layers: &Faces) -> Clash {
        let tucked = closet.tucked;
        let slim = closet.bottom == Bottom::Leggings;
        let below = |over: u32, under: u32| match under {
            284 => matches!(over, 270..=276),
            282 | 283 => matches!(over, 273..=278),
            277 | 278 => matches!(over, 274 | 275) && !slim,
            274 | 275 if slim && matches!(over, 277 | 278) => true,
            273..=276 => over == 270 && !tucked,
            270 => matches!(over, 273 | 276) && tucked,
            _ => false,
        };
        let mut worst = Clash::default();
        for (spot, n) in self.cloth(|id| matches!(id, 270 | 273..=278)) {
            let ray = Ray::new(spot.at, n);
            let under = |f: &Face| f.shade > OUTSIDE && below(spot.part, f.part);
            let Some((deep, _)) = layers.within(ray, 0.030, under) else {
                continue;
            };
            // A hem may hang into the opening of a shoe.
            let shoe = |f: &Face| matches!(f.part, 277 | 278) && below(spot.part, f.part);
            if deep <= worst.deep || layers.hit(ray, deep, -1.0, shoe).is_some() {
                continue;
            }
            // A flap, a strap or a shoe may cover it.
            let out = Ray::new(spot.at + n * deep, n);
            if !layers.hides(out, 0.05, |f| WORN(f.part) && !below(spot.part, f.part)) {
                worst = Clash { deep, ..spot };
            }
        }
        worst
    }

    /// The place where a bare arm or hand lies deepest in the clothes on the
    /// trunk and the legs.
    #[must_use]
    pub fn arm_in_cloth(&self, asset: &SculptedCharacterAsset) -> Clash {
        let Some(sm) = self.skin() else {
            return Clash::default();
        };
        let Some(rest) = asset.submeshes.iter().find(|r| r.name == sm.name) else {
            return Clash::default();
        };
        let mut arm = vec![false; asset.bones.len()];
        for root in [LowerArmL, LowerArmR] {
            let root = asset.bones.iter().position(|b| b.role == root);
            for b in root.into_iter().flat_map(|root| asset.below(root)) {
                arm[b] = true;
            }
        }
        let on_arm = |i: &u32| arm[usize::from(rest.vertices[*i as usize].joints[0])];
        let quads = rest.quads.iter().filter(|q| q.iter().all(on_arm));
        let arms = Faces::new(quads.flat_map(|q| {
            let p = q.map(|i| sm.vertices[i as usize].pos);
            [[p[0], p[1], p[2]], [p[0], p[2], p[3]]].map(|t| (t, 0, 1.0))
        }));
        let hips = asset.bones.iter().position(|b| b.role == Hips);
        let axis = hips.map_or(Vec3::ZERO, |b| {
            self.pose.mats[b].transform_point3(asset.bones[b].head_rest)
        });
        self.cloth(|id| matches!(id, 270 | 273..=276))
            .filter_map(|(spot, n)| {
                // The sides of a pleat look along the skirt.
                let out = (spot.at - axis).with_y(0.0).normalize_or_zero();
                if n.dot(out) < 0.6 {
                    return None;
                }
                // The cloth runs through the arm where the next skin below it
                // is the side of the arm that looks at the body.
                let deep = arms.hit(Ray::new(spot.at, -n), 0.06, 1.0, |_| true)?;
                Some(Clash { deep, ..spot })
            })
            .fold(Clash::default(), Clash::worse)
    }

    /// The place where a lock of hair stands out farthest through a hat from
    /// the closet.
    #[must_use]
    pub fn hair_through_hat(&self) -> Clash {
        let hair = self.submeshes.iter();
        let hair = hair.filter(|s| s.layer == SubmeshLayer::L3HairSculpted);
        let locks = Faces::new(hair.flat_map(|s| {
            let corner = |i: u32| s.vertices[i as usize].pos;
            let faces = s.indices.chunks_exact(3);
            faces.map(move |t| ([0, 1, 2].map(|k| corner(t[k])), 0, 1.0))
        }));
        self.cloth(|id| id == HAT)
            .filter_map(|(spot, n)| {
                let (deep, _) = locks.within(Ray::new(spot.at, n), 0.03, |_| true)?;
                Some(Clash { deep, ..spot })
            })
            .fold(Clash::default(), Clash::worse)
    }

    fn skin(&self) -> Option<&super::EvaluatedSculptedSubmesh> {
        let mut all = self.submeshes.iter();
        all.find(|sm| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7)
    }

    /// How deep the deepest point of an arm lies inside the rest of the
    /// skin, metres. The last third of the way to the armpit is left out:
    /// flesh meets flesh there on every body.
    #[must_use]
    pub fn arm_overlap(&self, asset: &SculptedCharacterAsset) -> f32 {
        let Some(sm) = self.skin() else {
            return 0.0;
        };
        let Some(rest) = asset.submeshes.iter().find(|r| r.name == sm.name) else {
            return 0.0;
        };
        let find = |role| asset.bones.iter().position(|b| b.role == role);
        let mut arm = vec![false; asset.bones.len()];
        let mut upper = arm.clone();
        for root in [UpperArmL, UpperArmR].into_iter().filter_map(find) {
            for b in asset.below(root) {
                arm[b] = true;
                upper[b] = matches!(
                    asset.bones[b].role,
                    UpperArmL | UpperArmR | UpperArmTwistL | UpperArmTwistR
                );
            }
        }
        let share = |i: usize, of: &[bool]| -> f32 {
            let Some(v) = rest.vertices.get(i) else {
                return 1.0;
            };
            let on = |k: &usize| of.get(usize::from(v.joints[*k])) == Some(&true);
            (0..4).filter(on).map(|k| v.weights[k]).sum()
        };
        // Refined skin keeps the control vertices first. Their triangles are
        // enough for the outline.
        let corners = |t: &[u32; 4]| t.map(|i| i as usize);
        let trunk = rest
            .quads
            .iter()
            .map(corners)
            .filter(|q| q.iter().all(|&i| share(i, &arm) < 0.5))
            .flat_map(|q| {
                let p = q.map(|i| sm.vertices[i].pos);
                [[p[0], p[1], p[2]], [p[0], p[2], p[3]]]
            });
        let trunk = Solid::new(trunk.collect());
        let mut deepest = 0.0_f32;
        for (i, r) in rest.vertices.iter().enumerate() {
            if share(i, &arm) < 0.95 {
                continue;
            }
            let bone = &asset.bones[usize::from(r.joints[0])];
            if share(i, &upper) > 0.5 {
                let root = if r.pos.x > 0.0 { UpperArmL } else { UpperArmR };
                let ends = asset.bones.iter().find(|b| b.role == root);
                let line = ends.map_or(bone.tail_rest - bone.head_rest, |b| {
                    b.tail_rest - b.head_rest
                });
                let from = ends.map_or(bone.head_rest, |b| b.head_rest);
                if (r.pos - from).dot(line) < 0.66 * line.length_squared() {
                    continue;
                }
            }
            deepest = deepest.max(trunk.depth(sm.vertices[i].pos));
        }
        deepest
    }

    /// How deep the deepest point of the hair lies inside the skin below the
    /// chin, metres, and where this is.
    #[must_use]
    pub fn hair_overlap(&self) -> (f32, Vec3) {
        let Some(sm) = self.skin() else {
            return Default::default();
        };
        let corner = |i: &u32| sm.vertices[*i as usize].pos;
        let faces = sm.indices.chunks_exact(3);
        let skin = Solid::new(faces.map(|t| [0, 1, 2].map(|k| corner(&t[k]))).collect());
        let chin = self.eye_world_y - 0.12;
        let hair = self
            .submeshes
            .iter()
            .filter(|s| s.layer == SubmeshLayer::L3HairSculpted);
        hair.flat_map(|s| &s.vertices)
            .filter(|v| v.pos.y < chin)
            .map(|v| (skin.depth(v.pos), v.pos))
            .fold(Default::default(), |a, b| if b.0 > a.0 { b } else { a })
    }
}
