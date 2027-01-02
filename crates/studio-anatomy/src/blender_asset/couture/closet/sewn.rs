//! A draped garment and what is sewn onto it: turned edges, a lining that
//! shows in the openings, pockets and bands that lie on the cloth.
use super::super::sewing::Cloth;
use super::cut::{Cut, TURNED};
use super::measure::Spot;
use super::{Part, Vec2, Vec3};
use std::collections::HashMap;

/// Cloth of every submesh, by the part of the body it covers.
pub(super) type Parts = HashMap<Part, Cloth>;

/// A draped garment before it is finished, in posed millimetres.
pub(super) struct Sewn {
    pub at: Vec<Vec3>,
    pub normals: Vec<Vec3>,
}

/// How the edges of a garment are finished.
pub(super) struct Finish {
    pub thick: f32,
    pub rim: Vec2,
    pub lining: Vec2,
}

/// A place on a garment that keeps to its cloth.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pin {
    ids: [u32; 3],
    share: Vec3,
}

/// The design of something that lies on the cloth like a pocket.
pub(super) struct Patchwork<S, U, L> {
    /// Distance inside the outline on the pattern sheet.
    pub shape: S,
    pub uv: U,
    /// Way off the cloth: along its normal, and up along the trunk.
    pub lift: L,
    /// Paint of the turned edge and its height.
    pub edge: Option<(Vec2, f32)>,
    /// Rounds of smoothing, for shapes that stand off the cloth.
    pub soft: usize,
}

/// A piece of cloth that lies on a garment. It is cut once and follows the
/// garment from then on.
#[derive(Clone, Debug)]
pub(super) struct Laid {
    corners: Vec<Corner>,
    tris: Vec<[u32; 3]>,
    edges: Vec<[u32; 2]>,
    edge: Option<(Vec2, f32)>,
    soft: usize,
    /// Neighbours for the smoothing. The border slides along itself only.
    links: Vec<Vec<u32>>,
}

/// A corner lies between two places, and each of them halfway between two
/// points of the garment.
#[derive(Clone, Debug)]
struct Corner {
    ends: [[u32; 2]; 2],
    share: f32,
    uv: Vec2,
    lift: [f32; 2],
}

impl<S, U, L> Patchwork<S, U, L>
where
    S: Fn(&Spot) -> f32,
    U: Fn(&Spot) -> Vec2,
    L: Fn(&Spot) -> [f32; 2],
{
    /// Cuts the shape out of a garment. Every triangle is quartered first, so
    /// that the shape can swell.
    pub fn on(&self, cut: &Cut) -> Laid {
        let spot = |[i, j]: [u32; 2]| {
            let (a, b) = (&cut.points[i as usize].spot, &cut.points[j as usize].spot);
            a.lerp(b, 0.5)
        };
        let depth: Vec<_> = cut.points.iter().map(|p| (self.shape)(&p.spot)).collect();
        let mut grid: Vec<([u32; 2], Spot, f32)> = Vec::new();
        let mut known: HashMap<[u32; 2], u32> = HashMap::new();
        let mut small = Vec::new();
        for piece in &cut.pieces {
            for t in &piece.tris {
                let t = t.map(|i| piece.corners[i as usize].0);
                if t.iter().all(|&i| depth[i as usize] < -9.0) {
                    continue;
                }
                let mut point = |a: u32, b: u32| {
                    let ends = [a.min(b), a.max(b)];
                    *known.entry(ends).or_insert_with(|| {
                        let spot = spot(ends);
                        grid.push((ends, spot, (self.shape)(&spot)));
                        grid.len() as u32 - 1
                    })
                };
                let [a, b, c] = t.map(|i| point(i, i));
                let [ab, bc, ca] = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| point(t[i], t[j]));
                small.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
            }
        }
        let mut out = Laid {
            corners: Vec::new(),
            tris: Vec::new(),
            edges: Vec::new(),
            edge: self.edge,
            soft: self.soft,
            links: Vec::new(),
        };
        let mut cornered: HashMap<[u32; 2], u32> = HashMap::new();
        for t in small {
            // Corners of the part inside, crossings carry both ends.
            let mut path: Vec<([u32; 2], f32)> = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (da, db) = (grid[a as usize].2, grid[b as usize].2);
                if da >= 0.0 {
                    path.push(([a, a], 0.0));
                }
                if (da >= 0.0) != (db >= 0.0) {
                    let (a, b, da, db) = if a < b {
                        (a, b, da, db)
                    } else {
                        (b, a, db, da)
                    };
                    path.push(([a, b], da / (da - db)));
                }
            }
            let ids: Vec<_> = path
                .iter()
                .map(|&([a, b], share)| {
                    let id = *cornered.entry([a, b]).or_insert_with(|| {
                        let (p, q) = (&grid[a as usize], &grid[b as usize]);
                        let spot = p.1.lerp(&q.1, share);
                        out.corners.push(Corner {
                            ends: [p.0, q.0],
                            share,
                            uv: (self.uv)(&spot),
                            lift: (self.lift)(&spot),
                        });
                        out.corners.len() as u32 - 1
                    });
                    (id, a != b)
                })
                .collect();
            for i in 2..ids.len() {
                out.tris.push([ids[0].0, ids[i - 1].0, ids[i].0]);
            }
            for i in 0..ids.len() {
                let (a, b) = (ids[i], ids[(i + 1) % ids.len()]);
                if a.1 && b.1 {
                    out.edges.push([a.0, b.0]);
                }
            }
        }
        if self.soft > 0 {
            out.link();
        }
        out
    }
}

impl Laid {
    fn link(&mut self) {
        let mut sides: HashMap<[u32; 2], u32> = HashMap::new();
        for t in &self.tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
            }
        }
        let mut sides: Vec<_> = sides.into_iter().collect();
        sides.sort_unstable();
        let mut links = vec![(Vec::new(), Vec::new()); self.corners.len()];
        for ([a, b], n) in sides {
            for (from, to) in [(a, b), (b, a)] {
                let (all, border) = &mut links[from as usize];
                all.push(to);
                if n == 1 {
                    border.push(to);
                }
            }
        }
        let near =
            |(all, border): (Vec<u32>, Vec<u32>)| if border.is_empty() { all } else { border };
        self.links = links.into_iter().map(near).collect();
    }

    /// Evens out a shape that stands off the cloth.
    fn soften(&self, at: &mut Vec<Vec3>) {
        for _ in 0..self.soft {
            let even = |(p, near): (&Vec3, &Vec<u32>)| {
                let sum: Vec3 = near.iter().map(|&j| at[j as usize]).sum();
                p.lerp(sum / near.len().max(1) as f32, 0.5)
            };
            *at = at.iter().zip(&self.links).map(even).collect();
        }
    }
}

impl Sewn {
    pub fn new(cut: &Cut, at: Vec<Vec3>) -> Self {
        let mut normals = vec![Vec3::ZERO; at.len()];
        for piece in &cut.pieces {
            for t in &piece.tris {
                let ids = t.map(|i| piece.corners[i as usize].0 as usize);
                let [a, b, c] = ids.map(|i| at[i]);
                let n = (b - a).cross(c - a);
                for i in ids {
                    normals[i] += n;
                }
            }
        }
        for n in &mut normals {
            *n = n.normalize_or(Vec3::Z);
        }
        Self { at, normals }
    }

    /// Points of the open edges at some places of the sheet.
    pub fn edge<'a>(
        &'a self,
        cut: &'a Cut,
        keep: impl Fn(&Spot) -> bool + 'a,
    ) -> impl Iterator<Item = Vec3> + 'a {
        let all = cut.points.iter().zip(&self.at);
        let on = all.filter(move |(p, _)| p.rim.is_some() && keep(&p.spot));
        on.map(|(_, at)| *at)
    }

    /// The cloth with turned edges, by the parts it belongs to.
    pub fn finish(&self, cut: &Cut, by: &Finish) -> Parts {
        let mut out = Parts::new();
        for piece in &cut.pieces {
            let m = out.entry(piece.part).or_default();
            let base = m.vertices.len() as u32;
            for &(i, uv) in &piece.corners {
                let i = i as usize;
                m.put(self.at[i], self.normals[i], uv, 1.0);
            }
            m.indices
                .extend(piece.tris.iter().flatten().map(|&i| base + i));
            // The inside shows as far as one can look into an opening.
            let mut turned: HashMap<u32, u32> = HashMap::new();
            for t in &piece.tris {
                let deep = |&i: &u32| cut.points[piece.corners[i as usize].0 as usize].hem;
                if t.iter().map(deep).fold(0.0, f32::max) >= TURNED - 1.0 {
                    continue;
                }
                let [a, b, c] = t.map(|i| {
                    *turned.entry(i).or_insert_with(|| {
                        let k = piece.corners[i as usize].0 as usize;
                        let n = self.normals[k];
                        let open = 0.78 - 0.35 * (cut.points[k].hem / TURNED);
                        m.put(self.at[k] - n * by.thick, -n, by.lining, open)
                    })
                });
                m.indices.extend([a, c, b]);
            }
            for e in &piece.open {
                let [a, b] = e.map(|i| piece.corners[i as usize].0 as usize);
                let along = self.at[b] - self.at[a];
                let edge = [a, b].map(|k| (self.at[k], self.normals[k]));
                rim(m, edge, along, by.thick, by.rim);
            }
        }
        out
    }

    /// Lays a piece of cloth on the draped garment. `up` runs along the trunk.
    pub fn lay_on(&self, laid: &Laid, up: Vec3, m: &mut Cloth) {
        let middle = |[i, j]: [u32; 2]| {
            let (i, j) = (i as usize, j as usize);
            let n = (self.normals[i] + self.normals[j]).normalize_or(Vec3::Z);
            ((self.at[i] + self.at[j]) * 0.5, n)
        };
        let place = |c: &Corner| {
            let [(p, n), (q, k)] = c.ends.map(middle);
            let n = n.lerp(k, c.share).normalize_or(Vec3::Z);
            (p.lerp(q, c.share) + n * c.lift[0] + up * c.lift[1], n)
        };
        let (mut at, skin): (Vec<_>, Vec<_>) = laid.corners.iter().map(place).unzip();
        laid.soften(&mut at);
        // The shape has its own relief.
        let mut normals = vec![Vec3::ZERO; at.len()];
        for t in &laid.tris {
            let [a, b, c] = t.map(|i| at[i as usize]);
            let n = (b - a).cross(c - a);
            for i in t {
                normals[*i as usize] += n;
            }
        }
        for (n, skin) in normals.iter_mut().zip(skin) {
            *n = n.normalize_or(skin);
        }
        let base = m.vertices.len() as u32;
        for ((at, n), corner) in at.iter().zip(&normals).zip(&laid.corners) {
            m.put(*at, *n, corner.uv, 1.0);
        }
        m.indices
            .extend(laid.tris.iter().flatten().map(|i| base + i));
        if let Some((paint, high)) = laid.edge {
            for e in &laid.edges {
                let [a, b] = e.map(|i| (at[i as usize], normals[i as usize]));
                rim(m, [a, b], b.0 - a.0, high, paint);
            }
        }
    }

    /// The place on the garment where a drawing on the pattern has `target`.
    pub fn pin(
        cut: &Cut,
        target: Vec2,
        keep: impl Fn(&Spot) -> bool,
        drawing: impl Fn(&Spot) -> Vec2,
    ) -> Option<Pin> {
        let place = |i: u32| {
            let spot = &cut.points[i as usize].spot;
            keep(spot).then(|| drawing(spot))
        };
        cut.pieces.iter().find_map(|piece| {
            piece.tris.iter().find_map(|t| {
                let ids = t.map(|i| piece.corners[i as usize].0);
                let [a, b, c] = ids.map(place);
                let (a, b, c) = (a?, b?, c?);
                let area = (b - a).perp_dot(c - a);
                let u = (b - target).perp_dot(c - target) / area;
                let v = (c - target).perp_dot(a - target) / area;
                let share = Vec3::new(u, v, 1.0 - u - v);
                (area.abs() > 1e-6 && share.min_element() >= -1e-4).then_some(Pin { ids, share })
            })
        })
    }

    /// Point and normal at a pin.
    pub fn at_pin(&self, pin: Pin) -> (Vec3, Vec3) {
        let sum = |of: &[Vec3]| {
            let [a, b, c] = pin.ids.map(|i| of[i as usize]);
            a * pin.share.x + b * pin.share.y + c * pin.share.z
        };
        (sum(&self.at), sum(&self.normals).normalize_or(Vec3::Z))
    }
}

/// Turned edge between two points with their normals. The cloth lies to the
/// left of the way from the first to the second.
fn rim(m: &mut Cloth, edge: [(Vec3, Vec3); 2], along: Vec3, thick: f32, paint: Vec2) {
    let [[ao, ai], [bo, bi]] = edge.map(|(p, n)| {
        let out = along.cross(n).normalize_or(n);
        let round = (n * 0.35 + out).normalize_or(out);
        let low = (out - n * 0.35).normalize_or(out);
        [
            m.put(p, round, paint, 0.96),
            m.put(p - n * thick, low, paint, 0.86),
        ]
    });
    m.indices.extend([ai, bi, bo, ai, bo, ao]);
}
