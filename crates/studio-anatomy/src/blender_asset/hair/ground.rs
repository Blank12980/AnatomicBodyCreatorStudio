//! What loose hair lies on in a frame: the finished skin in any pose, with the
//! clothes over it. The columns in `guard` lead whole locks around the body.
//! This takes care of the last millimetres.
use super::super::{EvaluatedVertex, Vec3};

const EMPTY: u32 = u32::MAX;

/// Points of a skin, sorted into the cells of a box.
pub(in crate::blender_asset) struct Ground<'a> {
    skin: &'a [EvaluatedVertex],
    cell: f32,
    low: Vec3,
    size: [usize; 3],
    /// The last point put into each cell and the one before each point.
    last: Vec<u32>,
    before: Vec<u32>,
}

impl<'a> Ground<'a> {
    /// The part of `skin` between two corners. Points are found up to one
    /// cell away.
    pub fn new(skin: &'a [EvaluatedVertex], low: Vec3, high: Vec3, cell: f32) -> Self {
        let low = low - Vec3::splat(cell);
        let span = (high + Vec3::splat(cell) - low).max(Vec3::ZERO);
        let size = span.to_array().map(|v| (v / cell) as usize + 1);
        let mut ground = Self {
            skin,
            cell,
            low,
            size,
            last: vec![EMPTY; size.iter().product()],
            before: vec![EMPTY; skin.len()],
        };
        for (i, v) in (0u32..).zip(skin) {
            if let Some([x, y, z]) = ground.place(v.pos) {
                let cell = ground.index(x, y, z);
                ground.before[i as usize] = std::mem::replace(&mut ground.last[cell], i);
            }
        }
        ground
    }

    fn place(&self, p: Vec3) -> Option<[usize; 3]> {
        let at = ((p - self.low) / self.cell).to_array();
        let inside = at
            .iter()
            .zip(self.size)
            .all(|(v, n)| *v >= 0.0 && *v < n as f32);
        inside.then(|| at.map(|v| v as usize))
    }

    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (x * self.size[1] + y) * self.size[2] + z
    }

    /// The closest point of the skin, if one is near.
    pub fn nearest(&self, p: Vec3) -> Option<usize> {
        let at = self.place(p)?;
        let around = |k: usize| at[k].saturating_sub(1)..=(at[k] + 1).min(self.size[k] - 1);
        let mut best = (self.cell * self.cell, None);
        for x in around(0) {
            for y in around(1) {
                for z in around(2) {
                    let mut i = self.last[self.index(x, y, z)];
                    while i != EMPTY {
                        let far = self.skin[i as usize].pos.distance_squared(p);
                        if far < best.0 {
                            best = (far, Some(i as usize));
                        }
                        i = self.before[i as usize];
                    }
                }
            }
        }
        best.1
    }

    /// Height of a point over the skin at one of its points.
    pub fn height(&self, i: usize, p: Vec3) -> f32 {
        let v = &self.skin[i];
        (p - v.pos).dot(v.normal)
    }

    /// Brings a point to the outside. `cover` is the thickness of the clothes
    /// at every point of the skin.
    pub fn lift(&self, p: Vec3, cover: &[f32], air: f32) -> Vec3 {
        let Some(i) = self.nearest(p) else {
            return p;
        };
        let least = cover.get(i).copied().unwrap_or_default() + air;
        p + self.skin[i].normal * (least - self.height(i, p)).max(0.0)
    }
}

/// How far the clothes stand off at every point of the skin, metres.
pub(in crate::blender_asset) fn cover(
    skin: &[EvaluatedVertex],
    quads: &[[u32; 4]],
    cloth: impl Iterator<Item = Vec3>,
) -> Vec<f32> {
    let corners = |f: fn(Vec3, Vec3) -> Vec3, from| skin.iter().map(|v| v.pos).fold(from, f);
    let (low, high) = (corners(Vec3::min, Vec3::MAX), corners(Vec3::max, Vec3::MIN));
    let mut cover = vec![0.0_f32; skin.len()];
    let ground = Ground::new(skin, low, high, 0.045);
    for p in cloth {
        if let Some(i) = ground.nearest(p) {
            cover[i] = cover[i].max(ground.height(i, p));
        }
    }
    // Threads lie further apart than the points of the skin.
    for _ in 0..2 {
        let known = cover.clone();
        for q in quads {
            let q = q.map(|i| i as usize);
            let most = q.iter().map(|&i| known[i]).fold(0.0, f32::max);
            for i in q {
                cover[i] = cover[i].max(0.92 * most);
            }
        }
    }
    cover
}
