//! Lens-shaped locks for the painted atlas. The silhouette of a hairstyle
//! comes from a few overlapping masses. Strands and highlights are drawn on
//! them.
use super::super::couture::Tile;
use super::super::{smoothstep01, SculptedVertex, Vec2, Vec3};
use super::{Guide, Zone, NODES};
use std::f32::consts::TAU;

/// Points around a lock.
pub(super) const RING: usize = 12;

/// Places along a lock where its lean is given.
pub(super) const STEPS: usize = 24;

/// Radius of a head with its hair, millimetres.
pub(super) const HEAD: f32 = 105.0;

#[derive(Clone, Copy)]
struct Section {
    center: Vec3,
    outward: Vec3,
    width: f32,
    depth: f32,
    /// How far each side stands out from the line, the first one across.
    sides: [f32; 2],
}

/// The way across each section and the way out of the lock.
fn frames(path: &[Section]) -> Vec<[Vec3; 2]> {
    let last = path.len() - 1;
    let step = path[0].center.distance(path[1].center).max(1e-3);
    let at = |way: f32| {
        let way = way.clamp(0.0, last as f32);
        let k = (way as usize).min(last - 1);
        path[k].center.lerp(path[k + 1].center, way - k as f32)
    };
    let along = |share: f32| -> Vec<[Vec3; 2]> {
        let all = path.iter().enumerate().map(|(i, section)| {
            let (i, reach) = (i as f32, (share * section.width / step).max(1.0));
            let dir = (at(i + reach) - at(i - reach)).normalize_or(Vec3::NEG_Y);
            let across = section.outward.cross(dir).normalize_or(Vec3::X);
            [across, dir.cross(across)]
        });
        all.collect()
    };
    let edges = |s: &Section, [across, out]: [Vec3; 2]| {
        let [first, second] = s.sides;
        [
            s.center + across * s.width + out * first,
            s.center - across * s.width + out * second,
        ]
    };
    let folds = |frames: &[[Vec3; 2]]| {
        path.windows(2).zip(frames.windows(2)).any(|(s, f)| {
            let way = s[1].center - s[0].center;
            let (from, to) = (edges(&s[0], f[0]), edges(&s[1], f[1]));
            let least = 0.15 * way.length_squared();
            (0..2).any(|k| (to[k] - from[k]).dot(way) < least)
        })
    };
    // In a sharp bend the rings of a wide lock would run into each other.
    // There they take their direction from a longer way.
    let mut frames = along(0.7);
    for share in [1.0, 1.4, 2.0, 2.8] {
        if !folds(&frames) {
            break;
        }
        frames = along(share);
    }
    frames
}

/// What carries a lock.
#[derive(Clone, Copy)]
pub(super) enum Hold {
    /// The head alone.
    Still,
    /// A guide of its own, pinned to the scalp over a share of the length.
    Loose(Zone, f32),
    /// The guide of an earlier lock, with the same meaning of the share.
    With(usize, f32),
}

#[derive(Clone, Copy)]
pub(super) struct Clump {
    pub width: f32,
    pub depth: f32,
    /// Width at the root, and the shares of the length at which the lock is
    /// full and at which its point begins.
    pub root: f32,
    pub full: f32,
    pub taper: f32,
    /// Width of the cut end.
    pub blunt: f32,
    /// Shares of the length between which the lock draws together, and what is
    /// left of its width.
    pub narrow: [f32; 3],
    /// Radius of the surface the lock lies on, close to the head and where it
    /// hangs free.
    pub wrap: [f32; 2],
    /// How much one side lies higher than the other, by the way across, at
    /// even steps along the length. Locks overlap with it like tiles.
    pub lean: [f32; STEPS],
    pub tile: Tile,
    /// Share of the painted lock in use. Gathered hair stops before the tips.
    pub span: f32,
    pub flip: bool,
    pub shade: f32,
    /// Rings between two nodes of the guide, or zero to choose by length.
    pub samples: usize,
    /// Number of the layer, from the scalp outwards.
    pub layer: u8,
    /// Way from the root to the painted ring of light, or zero to leave it
    /// where the drawing has it. Rings of neighbours meet in one line.
    pub shine: f32,
    /// Height below which the lock turns its flat side to where it hangs, and
    /// the way this takes.
    pub face: (f32, f32),
}

impl Clump {
    pub const fn new(tile: Tile, width: f32) -> Self {
        Self {
            width,
            depth: 0.30 * width,
            root: 0.35,
            full: 0.30,
            taper: 0.42,
            blunt: 0.0,
            narrow: [1.0, 2.0, 1.0],
            wrap: [HEAD; 2],
            lean: [0.0; STEPS],
            tile,
            span: 1.0,
            flip: false,
            shade: 1.0,
            samples: 0,
            layer: 0,
            shine: 0.0,
            face: (-20.0, 110.0),
        }
    }

    /// Row of the drawing for a share of a lock with a given length.
    fn row(&self, v: f32, length: f32) -> f32 {
        if self.shine == 0.0 {
            return v * self.span;
        }
        let ring = self.tile.ring();
        let at = (self.shine / length).clamp(0.05, 0.6);
        let row = if v < at {
            ring * v / at
        } else {
            ring + (1.0 - ring) * (v - at) / (1.0 - at)
        };
        row * self.span
    }

    /// Half of the width and half of the thickness at a share of the length.
    pub fn half(&self, v: f32) -> [f32; 2] {
        let rise = self.root + (1.0 - self.root) * smoothstep01(v / self.full);
        // Full sides that meet in a crisp point.
        let u = ((v - self.taper) / (1.0 - self.taper)).max(0.0);
        let end = 1.0 - (1.0 - self.blunt) * u.powf(1.8);
        let [from, to, left] = self.narrow;
        let drawn = 1.0 - (1.0 - left) * smoothstep01((v - from) / (to - from));
        let share = (rise * end * drawn).max(0.012);
        [self.width * share, self.depth * share.powf(0.8)]
    }

    /// How far a lock hangs free at a height, from zero on the head to one.
    fn free(&self, y: f32) -> f32 {
        smoothstep01((self.face.0 - y) / self.face.1)
    }

    /// Height of a lock to the side of its line, at the height `y`. It bends
    /// back around what it lies on.
    pub fn bow(&self, aside: f32, y: f32) -> f32 {
        let [near, far] = self.wrap.map(f32::recip);
        let bend = near + (far - near) * self.free(y);
        -0.5 * bend * aside * aside
    }

    /// Sections along a line. Below the head a lock turns its flat side to
    /// where it hangs.
    fn sections(&self, line: &[Vec3], hang: Vec3) -> Vec<Section> {
        let last = (line.len() - 1) as f32;
        let all = line.iter().enumerate().map(|(i, &center)| {
            let skull = Vec3::new(center.x / 95.0, center.y.max(0.0) / 112.0, center.z / 108.0)
                .normalize_or(Vec3::Z);
            let v = i as f32 / last;
            let [width, depth] = self.half(v);
            let (lean, bow) = (self.lean_at(v) * width, self.bow(width, center.y));
            Section {
                center,
                outward: skull.lerp(hang, self.free(center.y)).normalize_or(Vec3::Z),
                width,
                depth,
                sides: [bow + lean, bow - lean],
            }
        });
        all.collect()
    }

    /// The way across the lock and the way out of it at the points of a line.
    pub fn axes(&self, line: &[Vec3], hang: Vec3) -> Vec<[Vec3; 2]> {
        frames(&self.sections(line, hang))
    }

    fn lean_at(&self, v: f32) -> f32 {
        let way = v.clamp(0.0, 1.0) * (STEPS - 1) as f32;
        let k = (way as usize).min(STEPS - 2);
        self.lean[k] + (self.lean[k + 1] - self.lean[k]) * (way - k as f32)
    }
}

/// Smooth centreline at a constant speed, so painted strands keep an even
/// scale and every simulated segment has the same length.
pub(super) fn centreline(points: &[Vec3], count: usize) -> Vec<Vec3> {
    const FINE: usize = 24;
    let last = points.len() - 1;
    let at = |i: isize| points[i.clamp(0, last as isize) as usize];
    let mut dense = vec![points[0]];
    for i in 0..last as isize {
        let (a, b) = (at(i), at(i + 1));
        // A tangent longer than its own span would throw a loop at the root.
        let reach = 1.25 * a.distance(b);
        let tangent = |from: Vec3, to: Vec3| ((to - from) * 0.5).clamp_length_max(reach);
        let (m, n) = (tangent(at(i - 1), b), tangent(a, at(i + 2)));
        for k in 1..=FINE {
            let t = k as f32 / FINE as f32;
            let u = 1.0 - t;
            dense.push(a.lerp(b, smoothstep01(t)) + (m * u - n * t) * (t * u));
        }
    }
    let mut length = vec![0.0];
    for w in dense.windows(2) {
        length.push(length[length.len() - 1] + w[0].distance(w[1]));
    }
    let total = length[length.len() - 1];
    (0..count)
        .map(|i| {
            let s = total * i as f32 / (count - 1) as f32;
            let k = length.partition_point(|&l| l < s).clamp(1, dense.len() - 1);
            let t = (s - length[k - 1]) / (length[k] - length[k - 1]).max(1e-6);
            dense[k - 1].lerp(dense[k], t)
        })
        .collect()
}

/// A hairstyle in the making. Points are millimetres from `origin`.
pub(super) struct Cut {
    pub vertices: Vec<SculptedVertex>,
    pub indices: Vec<u32>,
    pub head: u16,
    pub origin: Vec3,
    pub scale: Vec3,
    pub guides: Vec<Guide>,
}

impl Cut {
    pub fn point(&self, local: Vec3) -> Vec3 {
        self.origin + local * self.scale
    }

    /// `aux` stores the number of the guide from one, a free slot, the
    /// position on the guide and the tint. Zero denotes a rigid root.
    pub fn vertex(&mut self, p: Vec3, uv: Vec2, aux: [f32; 4]) -> u32 {
        self.vertices.push(SculptedVertex {
            pos: self.point(p),
            normal: Vec3::Y,
            uv,
            joints: [self.head, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            aux,
        });
        self.vertices.len() as u32 - 1
    }

    pub fn quad(&mut self, face: [u32; 4]) {
        let [i, j, k, l] = face;
        self.indices.extend([i, j, k, i, k, l]);
    }

    /// A shell of rows and columns. `at` gives a point, its texture
    /// coordinate and its shade.
    pub fn sheet(&mut self, rows: u32, cols: u32, at: impl Fn(u32, u32) -> (Vec3, Vec2, f32)) {
        let base = self.vertices.len() as u32;
        for j in 0..=rows {
            for i in 0..=cols {
                let (p, uv, shade) = at(j, i);
                self.vertex(p, uv, [0.0, 0.0, 0.0, shade]);
                if j > 0 && i < cols {
                    let row = cols + 1;
                    let a = base + (j - 1) * row + i;
                    self.quad([a + row, a + row + 1, a + 1, a]);
                }
            }
        }
    }

    /// Sweeps a lock along `points`. Returns the number of its guide.
    pub fn clump(&mut self, hold: Hold, points: &[Vec3], hang: Vec3, shape: Clump) -> usize {
        let span: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        let samples = match shape.samples {
            0 if span > 420.0 => 5,
            0 => 3,
            n => n,
        };
        let steps = (NODES - 1) * samples;
        let pinned = match hold {
            Hold::Still => 0.0,
            Hold::Loose(_, share) | Hold::With(_, share) => share.clamp(0.0, 0.9),
        };
        let fixed = ((steps as f32 * pinned / (1.0 - pinned)).round() as usize).max(2);
        let count = fixed + steps + 1;
        let line = centreline(points, count);
        let path = shape.sections(&line, hang);
        let frames = frames(&path);
        let id = match hold {
            Hold::Still => 0,
            Hold::With(guide, _) => guide,
            Hold::Loose(zone, _) => {
                let node = |i: usize| fixed + i * samples;
                self.guides.push(Guide {
                    rest: std::array::from_fn(|i| self.point(path[node(i)].center)),
                    face: std::array::from_fn(|i| frames[node(i)][1]),
                    zone,
                    layer: shape.layer,
                    girth: 0.7 * shape.depth * self.scale.y,
                    width: std::array::from_fn(|i| path[node(i)].width * self.scale.x),
                });
                self.guides.len()
            }
        };
        let base = self.vertices.len() as u32;
        for (i, sec) in path.iter().enumerate() {
            let [across, normal] = frames[i];
            let v = i as f32 / (count - 1) as f32;
            let lean = shape.lean_at(v);
            let node = if id > 0 {
                i.saturating_sub(fixed) as f32 / samples as f32
            } else {
                0.0
            };
            for j in 0..RING {
                let (s, c) = (TAU * j as f32 / RING as f32).sin_cos();
                let x = c * sec.width;
                let side = lean * x + shape.bow(x, sec.center.y);
                let p = sec.center + across * x + normal * (s * sec.depth + side);
                let u = 0.5 + if shape.flip { -0.5 } else { 0.5 } * c;
                let under = 0.80 + 0.20 * smoothstep01(0.6 + s);
                let uv = shape.tile.uv(u, shape.row(v, span));
                self.vertex(p, uv, [id as f32, 0.0, node, shape.shade * under]);
            }
            if i > 0 {
                let start = base + ((i - 1) * RING) as u32;
                let n = RING as u32;
                for k in 0..n {
                    let (a, b) = (start + k, start + (k + 1) % n);
                    self.quad([a, b, b + n, a + n]);
                }
            }
        }
        // End caps keep the cut ends opaque when viewed from below.
        let end = base + ((path.len() - 1) * RING) as u32;
        for j in 1..RING as u32 - 1 {
            let caps = [base, base + j + 1, base + j, end, end + j, end + j + 1];
            self.indices.extend(caps);
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centrelines_keep_their_ends_and_an_even_speed() {
        let points = [
            Vec3::ZERO,
            Vec3::new(3.0, -4.0, 0.0),
            Vec3::new(30.0, -70.0, 12.0),
            Vec3::new(10.0, -200.0, -20.0),
        ];
        let line = centreline(&points, 41);
        assert!(line[0].distance(points[0]) < 1e-3);
        assert!(line[40].distance(points[3]) < 1e-2);
        let steps: Vec<_> = line.windows(2).map(|w| w[0].distance(w[1])).collect();
        let mean = steps.iter().sum::<f32>() / steps.len() as f32;
        assert!(steps.iter().all(|s| (s / mean - 1.0).abs() < 0.04));
    }
}
