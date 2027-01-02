//! Where something hard meets hanging cloth: arms that press into a skirt or
//! a wide top, and shoes that carry the hem of a trouser leg.
use super::super::super::astra::{Fitting, Frame};
use super::cut::Rack;
use super::hull::Hull;
use super::measure::Spot;
use super::pattern::step;
use super::Vec3;
use std::f32::consts::TAU;

/// Farthest place of the cloth from an axis that still leaves the arms
/// outside, for every direction and height.
pub(super) struct Dents {
    limit: Vec<[f32; Self::WAYS]>,
}

impl Dents {
    const WAYS: usize = 72;
    const ROWS: usize = 74;
    const LOW: f32 = -540.0;
    const STEP: f32 = 14.0;
    /// Steepness of the sides of a dent.
    const SLOPE: f32 = 1.3;
    const FREE: f32 = 1e4;

    /// `thick` is what a sleeve adds to the arm at a place of the sheet, none
    /// where the arm belongs to the shoulder.
    pub fn new(
        frame: Frame,
        rack: &Rack,
        model: &Fitting,
        thick: impl Fn(&Spot) -> Option<f32>,
    ) -> Self {
        let mut limit = vec![[Self::FREE; Self::WAYS]; Self::ROWS];
        let mut any = false;
        for (s, v) in rack.sheet.iter().zip(model.posed) {
            let Some(off) = thick(s) else { continue };
            let q = frame.local(v.pos / model.scale + v.normal * off);
            let row = (q.y - Self::LOW) / Self::STEP;
            if row < 0.0 || row >= (Self::ROWS - 1) as f32 {
                continue;
            }
            any = true;
            let way = q.x.atan2(q.z).rem_euclid(TAU) / TAU * Self::WAYS as f32;
            let r = q.x.hypot(q.z);
            for k in [row as usize, row as usize + 1] {
                for i in [way as usize, way as usize + 1] {
                    let cell = &mut limit[k][i % Self::WAYS];
                    *cell = cell.min(r);
                }
            }
        }
        if any {
            Self::slant(&mut limit);
        }
        Self { limit }
    }

    /// Cloth reaches a dent over a slope.
    fn slant(limit: &mut [[f32; Self::WAYS]]) {
        const TURN: f32 = TAU / Dents::WAYS as f32;
        let up = Self::SLOPE * Self::STEP;
        for _ in 0..2 {
            for k in 0..limit.len() {
                for i in 0..Self::WAYS {
                    let side = limit[k][(i + Self::WAYS - 1) % Self::WAYS];
                    let below = if k > 0 { limit[k - 1][i] } else { Self::FREE };
                    let near = (side * (1.0 + Self::SLOPE * TURN)).min(below + up);
                    limit[k][i] = limit[k][i].min(near);
                }
            }
            for k in (0..limit.len()).rev() {
                for i in (0..Self::WAYS).rev() {
                    let side = limit[k][(i + 1) % Self::WAYS];
                    let above = limit.get(k + 1).map_or(Self::FREE, |row| row[i]);
                    let near = (side * (1.0 + Self::SLOPE * TURN)).min(above + up);
                    limit[k][i] = limit[k][i].min(near);
                }
            }
        }
    }

    /// The farthest place at an angle and a height of the axis.
    pub fn at(&self, a: f32, y: f32) -> f32 {
        let row = ((y - Self::LOW) / Self::STEP).clamp(0.0, (Self::ROWS - 1) as f32 - 1e-3);
        let way = a.rem_euclid(TAU) / TAU * Self::WAYS as f32;
        let (k, i) = (row as usize, way as usize % Self::WAYS);
        let ring = |k: usize| {
            let (p, q) = (self.limit[k][i], self.limit[k][(i + 1) % Self::WAYS]);
            p + (q - p) * way.fract()
        };
        ring(k) + (ring(k + 1) - ring(k)) * row.fract()
    }
}

/// A finished shoe that carries the hem of a long trouser leg.
pub(super) struct Rest {
    pub hull: Hull,
    /// Both ends along the way from the heel to the toes.
    pub ends: [f32; 2],
    /// Room left above it.
    pub off: f32,
}

impl Rest {
    const WAYS: usize = 36;
    /// The cloth gives way within this height above the hem.
    const SOFT: f32 = 170.0;
    /// Only the lowest rows can meet the shoe.
    const NEAR: f32 = 70.0;

    /// Lays the lower end of a trouser leg on the shoe. Every point comes
    /// with its height above the hem and leaves with the way off the shoe.
    pub fn carry(&self, shin: &Hull, cloth: &mut [(f32, Vec3)]) -> Vec<Vec3> {
        let up = shin.frame.y;
        let mut rise = [0.0_f32; Self::WAYS];
        for (above, p) in cloth.iter().filter(|(above, _)| *above < Self::NEAR) {
            let need = self.need(*p, up) / Self::share(*above);
            let (i, _) = Self::way(shin.polar(*p)[0]);
            for i in [i, (i + 1) % Self::WAYS] {
                rise[i] = rise[i].max(need.min(100.0));
            }
        }
        for _ in 0..4 {
            let sharp = rise;
            rise = std::array::from_fn(|i| {
                let sides = sharp[(i + 1) % Self::WAYS] + sharp[(i + Self::WAYS - 1) % Self::WAYS];
                // It may rise a little more than it has to, never less.
                (0.5 * sharp[i] + 0.25 * sides).max(0.92 * sharp[i])
            });
        }
        let settle = |(above, p): &mut (f32, Vec3)| {
            let a = shin.polar(*p)[0];
            if *above < Self::SOFT {
                let (i, t) = Self::way(a);
                let rise = rise[i] + (rise[(i + 1) % Self::WAYS] - rise[i]) * t;
                let fold = (std::f32::consts::PI * above.max(0.0) / Self::SOFT)
                    .sin()
                    .powi(2);
                *p += up * (rise * Self::share(*above));
                *p += shin.frame.radial(a) * (0.16 * rise * fold);
            }
            // What still touches the shoe goes round it.
            self.around(p).unwrap_or(shin.frame.radial(a))
        };
        cloth.iter_mut().map(settle).collect()
    }

    /// Moves a point off the shoe. The way out, if the shoe is near.
    pub fn around(&self, p: &mut Vec3) -> Option<Vec3> {
        let [a, y, r] = self.hull.polar(*p);
        let deep = self.hull.radius(a, y) + self.off - r;
        let out = self.hull.frame.radial(a);
        let near = y > self.ends[0] && y < self.ends[1] && deep > -12.0;
        near.then(|| {
            *p += out * deep.max(0.0);
            out
        })
    }

    fn way(a: f32) -> (usize, f32) {
        let way = a.rem_euclid(TAU) / TAU * Self::WAYS as f32;
        (way as usize % Self::WAYS, way.fract())
    }

    fn share(above: f32) -> f32 {
        1.0 - step(above, 0.0, Self::SOFT)
    }

    fn inside(&self, p: Vec3) -> bool {
        let [a, y, r] = self.hull.polar(p);
        y > self.ends[0] && y < self.ends[1] && r < self.hull.radius(a, y) + self.off
    }

    /// How far up a point lies on the shoe. It comes down from above and
    /// stops there.
    fn need(&self, p: Vec3, up: Vec3) -> f32 {
        let inside = |far: f32| self.inside(p + up * far);
        let hit = (0..12).rfind(|k| inside(8.0 * *k as f32));
        hit.map_or(0.0, |k| {
            let from = 8.0 * k as f32;
            let fine = (1..4).rfind(|k| inside(from + 2.0 * *k as f32));
            from + 2.0 * (fine.unwrap_or(0) + 1) as f32
        })
    }
}
