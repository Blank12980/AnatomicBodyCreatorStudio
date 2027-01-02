//! Outline of a body as cloth feels it. Every slice across an axis is a
//! convex ring, so hollows are bridged. Along the axis the cloth can be drawn
//! taut from one high point to the next.
use super::super::super::astra::Frame;
use super::{Vec2, Vec3};
use std::f32::consts::TAU;

const WAYS: usize = 48;

#[derive(Clone)]
pub(super) struct Hull {
    pub frame: Frame,
    low: f32,
    step: f32,
    radii: Vec<[f32; WAYS]>,
}

impl Hull {
    /// Rings between two heights along the Y axis of the frame, around the
    /// places where the edges of the skin cross them.
    pub fn wrap(
        frame: Frame,
        [low, high]: [f32; 2],
        step: f32,
        edges: impl Iterator<Item = [Vec3; 2]>,
    ) -> Self {
        let ways: [Vec2; WAYS] = std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f32 / WAYS as f32).sin_cos();
            Vec2::new(s, c)
        });
        let rows = ((high - low) / step).ceil().max(3.0) as usize + 1;
        let mut support = vec![[f32::MIN; WAYS]; rows];
        for ends in edges {
            let [a, b] = ends.map(|p| frame.local(p));
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            let [from, to] = [a, b].map(|p| (p.y - low) / step);
            if to < 0.0 || from > (rows - 1) as f32 {
                continue;
            }
            let first = from.max(0.0).ceil() as usize;
            let last = (to.floor() as usize).min(rows - 1);
            for (k, ring) in support.iter_mut().enumerate().take(last + 1).skip(first) {
                let p = a.lerp(b, (k as f32 - from) / (to - from).max(1e-6));
                let flat = Vec2::new(p.x, p.z);
                for (r, way) in ring.iter_mut().zip(&ways) {
                    *r = r.max(flat.dot(*way));
                }
            }
        }
        // Slices without a point repeat the nearest one that has some.
        let known: Vec<_> = (0..rows).filter(|&k| support[k][0] > f32::MIN).collect();
        // The ring meets a way at the nearest of its sides. Halfway between
        // two ways it is measured again, or a knee would cut its corner.
        const FINE: usize = 2 * WAYS;
        let slant: [f32; FINE] = std::array::from_fn(|i| {
            let dot = (TAU * i as f32 / FINE as f32).cos();
            // A side that looks elsewhere never cuts the way off.
            if dot > 0.12 {
                1.0 / dot
            } else {
                f32::INFINITY
            }
        });
        let radii = (0..rows)
            .map(|k| {
                let near = known.iter().min_by_key(|&&j| j.abs_diff(k));
                near.map_or([1.0; WAYS], |&j| {
                    let fine: [f32; FINE] = std::array::from_fn(|i| {
                        let caps = support[j].iter().enumerate();
                        caps.map(|(way, r)| r.max(1.0) * slant[(i + FINE - 2 * way) % FINE])
                            .fold(f32::INFINITY, f32::min)
                    });
                    std::array::from_fn(|i| {
                        let sides = [fine[(2 * i + FINE - 1) % FINE], fine[2 * i + 1]];
                        fine[2 * i].max(sides[0]).max(sides[1])
                    })
                })
            })
            .collect();
        Self {
            frame,
            low,
            step,
            radii,
        }
    }

    /// The same around the points of a dense mesh. Each of them counts for the
    /// ring next to it.
    pub fn around(
        frame: Frame,
        ends: [f32; 2],
        step: f32,
        points: impl Iterator<Item = Vec3>,
    ) -> Self {
        let half = frame.y * (0.5 * step + 0.01);
        Self::wrap(frame, ends, step, points.map(|p| [p - half, p + half]))
    }

    /// Cloth that hangs from a height downwards. It never returns to the body
    /// and widens by `slope` on its way.
    pub fn fall(&self, from: f32, slope: f32) -> Self {
        let mut out = self.clone();
        let start = (((from - self.low) / self.step) as usize).min(self.radii.len() - 1);
        for k in (0..start).rev() {
            for way in 0..WAYS {
                let above = out.radii[k + 1][way] + slope * self.step;
                out.radii[k][way] = out.radii[k][way].max(above);
            }
        }
        out
    }

    /// The same body with the cloth stretched straight over the hollows
    /// between two heights. A share of zero leaves it on the body.
    pub fn taut(&self, share: f32, [low, high]: [f32; 2]) -> Self {
        let mut out = self.clone();
        let last = self.radii.len() - 1;
        let row = |y: f32| ((y - self.low) / self.step).round().clamp(0.0, last as f32) as usize;
        let (from, to) = (row(low), row(high));
        for way in 0..WAYS {
            let mut chain: Vec<usize> = Vec::new();
            let r = |k: usize| self.radii[k][way];
            for k in from..=to {
                while let [.., a, b] = chain[..] {
                    let over = (r(b) - r(a)) * (k - a) as f32 - (r(k) - r(a)) * (b - a) as f32;
                    if over > 0.0 {
                        break;
                    }
                    chain.pop();
                }
                chain.push(k);
            }
            for ends in chain.windows(2) {
                let (a, b) = (ends[0], ends[1]);
                for k in a..=b {
                    let line = r(a) + (r(b) - r(a)) * (k - a) as f32 / (b - a) as f32;
                    out.radii[k][way] = r(k) + (line - r(k)) * share;
                }
            }
        }
        out
    }

    /// Angle from the front towards the left, height and distance.
    pub fn polar(&self, p: Vec3) -> [f32; 3] {
        let q = self.frame.local(p);
        [q.x.atan2(q.z), q.y, q.x.hypot(q.z)]
    }

    pub fn radius(&self, a: f32, y: f32) -> f32 {
        let u = a.rem_euclid(TAU) * WAYS as f32 / TAU;
        let i = u as usize % WAYS;
        let last = self.radii.len() as f32 - 2.01;
        let v = ((y - self.low) / self.step).clamp(1.0, last.max(1.0));
        let j = v as usize;
        // Even curves, but never below a knee that stands out.
        const SINK: f32 = 1.0;
        let r = |k: usize| {
            let ring = &self.radii[k];
            let at = |i: usize| {
                let own = ring[i % WAYS];
                let sides = ring[(i + WAYS - 1) % WAYS] + ring[(i + 1) % WAYS];
                ((4.0 * own + sides) / 6.0).max(own - SINK)
            };
            at(i) + (at(i + 1) - at(i)) * u.fract()
        };
        let smooth = |k: usize| {
            let own = r(k);
            ((r(k - 1) + 2.0 * own + r(k + 1)) * 0.25).max(own - SINK)
        };
        smooth(j) + (smooth(j + 1) - smooth(j)) * v.fract()
    }

    /// Radius at which cloth lies `ease` off this body. Where the surface
    /// leans, over a raised thigh, the way out from the axis is longer.
    pub fn eased(&self, a: f32, y: f32, ease: f32) -> f32 {
        const D: f32 = 12.0;
        let r = self.radius(a, y);
        let rise = self.radius(a, y - D) - self.radius(a, y + D);
        let turn = D / r;
        let around = self.radius(a + turn, y) - self.radius(a - turn, y);
        r + ease * Vec3::new(2.0 * D, rise, around).length().min(8.0 * D) / (2.0 * D)
    }

    /// Two ends of a strip that runs straight down the slope from an angle.
    pub fn down(&self, a: f32, [high, low]: [f32; 2], extra: f32) -> [Vec3; 2] {
        const D: f32 = 0.12;
        let from = self.at(a, high, extra);
        let side = self.at(a + D, high, extra) - self.at(a - D, high, extra);
        let out = side.cross(self.frame.y).normalize_or_zero();
        let mut to = self.at(a, low, extra);
        for _ in 0..4 {
            let below = from + self.frame.y * (low - high) + out * (to - from).dot(out);
            to = self.at(self.polar(below)[0], low, extra);
        }
        [from, to]
    }

    pub fn at(&self, a: f32, y: f32, extra: f32) -> Vec3 {
        let f = self.frame;
        f.origin + f.y * y + f.radial(a) * (self.radius(a, y) + extra)
    }
}
