//! Builder for painted garments, in posed millimetres. Every sheet carries its
//! own atlas coordinates. Normals are welded inside one sheet only, so hems
//! and plates keep crisp edges.
use super::super::astra::Frame;
use super::super::underwear::Panel;
use super::super::{smoothstep01, EvaluatedSculptedSubmesh, EvaluatedVertex, SubmeshLayer};
use super::{Dab, Tile, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) struct Stitch {
    pub pos: Vec3,
    pub uv: Vec2,
    /// One faces the light freely, lower values sit in permanent shade.
    pub open: f32,
}

impl Stitch {
    pub fn new(pos: Vec3, uv: Vec2) -> Self {
        Self { pos, uv, open: 1.0 }
    }
}

/// Which borders of a shell are free edges: left, right, top and bottom.
pub(super) type Edges = [bool; 4];

#[derive(Default)]
pub(super) struct Cloth {
    pub vertices: Vec<EvaluatedVertex>,
    pub indices: Vec<u32>,
    /// Paint of turned edges, the deep colour of the costume by default.
    pub turned: Option<Vec2>,
}

impl Cloth {
    /// Adds a single vertex and returns its index.
    pub fn put(&mut self, pos: Vec3, normal: Vec3, uv: Vec2, open: f32) -> u32 {
        self.vertices.push(EvaluatedVertex {
            pos,
            normal,
            uv,
            color: [1.0, 1.0, 1.0, open],
            layer_id: 4.0,
            material_id: 20,
            face_mask: 0.0,
            tension: 0.0,
            part_id: 20,
        });
        self.vertices.len() as u32 - 1
    }

    /// An empty piece whose turned edges have a colour of their own.
    pub fn with_edges(paint: impl Into<Vec2>) -> Self {
        Self {
            turned: Some(paint.into()),
            ..Self::default()
        }
    }

    /// Takes in another piece.
    pub fn add(&mut self, other: Self) {
        let base = self.vertices.len() as u32;
        self.vertices.extend(other.vertices);
        self.indices
            .extend(other.indices.into_iter().map(|i| base + i));
    }

    /// U runs counter-clockwise seen from above and V runs down, so the front
    /// of the sheet faces away from the body.
    pub fn sheet(&mut self, [cols, rows]: [usize; 2], f: impl Fn(f32, f32) -> Stitch) {
        let base = self.vertices.len();
        let mut welded = HashMap::new();
        let mut group = Vec::with_capacity((cols + 1) * (rows + 1));
        for j in 0..=rows {
            for i in 0..=cols {
                let s = f(i as f32 / cols as f32, j as f32 / rows as f32);
                let next = welded.len();
                let id = *welded
                    .entry((s.pos * 100.0).round().as_ivec3())
                    .or_insert(next);
                group.push(id);
                self.put(s.pos, Vec3::ZERO, s.uv, s.open);
            }
        }
        let mut normals = vec![Vec3::ZERO; welded.len()];
        let row = cols + 1;
        for j in 0..rows {
            for i in 0..cols {
                let a = j * row + i;
                for tri in [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]] {
                    let [p, q, r] = tri.map(|k| self.vertices[base + k].pos);
                    let n = (q - p).cross(r - p);
                    for k in tri {
                        normals[group[k]] += n;
                    }
                    self.indices.extend(tri.map(|k| (base + k) as u32));
                }
            }
        }
        for (v, id) in self.vertices[base..].iter_mut().zip(group) {
            v.normal = normals[id].normalize_or(Vec3::Z);
        }
    }

    /// Cloth with a thickness, a lining and turned edges.
    pub fn shell(
        &mut self,
        size: [usize; 2],
        thick: f32,
        edges: Edges,
        lining: impl Fn(f32, f32) -> Vec2,
        f: impl Fn(f32, f32, f32) -> Stitch,
    ) {
        self.sheet(size, |u, v| f(u, v, 0.0));
        self.sheet(size, |u, v| {
            let s = f(1.0 - u, v, -thick);
            Stitch {
                uv: lining(1.0 - u, v),
                open: 0.72 * s.open,
                ..s
            }
        });
        let paint = self.turned.unwrap_or_else(|| Dab::Deep.uv());
        let rim = |s: Stitch| Stitch { uv: paint, ..s };
        let [cols, rows] = size;
        for (side, _) in edges[..2].iter().enumerate().filter(|(_, on)| **on) {
            let u = side as f32;
            self.sheet([1, rows], |w, v| {
                rim(f(u, v, -thick * if side == 1 { w } else { 1.0 - w }))
            });
        }
        for (side, _) in edges[2..].iter().enumerate().filter(|(_, on)| **on) {
            let v = side as f32;
            self.sheet([cols, 1], |u, w| {
                rim(f(u, v, -thick * if side == 1 { w } else { 1.0 - w }))
            });
        }
    }

    /// Round piping along a rail. The reference axis keeps it from twisting.
    pub fn cord(
        &mut self,
        rows: usize,
        axis: Vec3,
        radius: f32,
        dab: impl Into<Vec2>,
        path: impl Fn(f32) -> Vec3,
    ) {
        let dab = dab.into();
        let rail: Vec<_> = (0..=rows).map(|i| path(i as f32 / rows as f32)).collect();
        let closed = rail[0].distance(rail[rows]) < 0.05;
        self.sheet([8, rows + 2], |u, v| {
            let k = (v * (rows + 2) as f32).round() as usize;
            let i = k.saturating_sub(1).min(rows);
            let (before, after) = match (closed, i) {
                (true, 0) => (rows - 1, 1),
                (true, i) if i == rows => (rows - 1, 1),
                _ => (i.saturating_sub(1), (i + 1).min(rows)),
            };
            let along = (rail[after] - rail[before]).normalize_or(Vec3::Y);
            let x = along
                .cross(axis)
                .normalize_or(along.any_orthonormal_vector());
            let (s, c) = (-TAU * u).sin_cos();
            // The first and last rings close open ends.
            let r = if k == i + 1 { radius } else { 0.0 };
            Stitch::new(rail[i] + (x * s + x.cross(along) * c) * r, dab)
        });
    }

    pub fn bead(&mut self, center: Vec3, [x, y, z]: [Vec3; 3], dab: impl Into<Vec2>) {
        let dab = dab.into();
        self.sheet([14, 8], |u, v| {
            let (s, c) = (TAU * u).sin_cos();
            let (r, h) = (PI * v).sin_cos();
            Stitch::new(center + (x * s + z * c) * r + y * h, dab)
        });
    }

    /// Bevelled plate over a star-shaped outline, given counter-clockwise in
    /// the X and Y axes of the frame. `face` maps the outline to the atlas.
    pub fn plate(
        &mut self,
        frame: Frame,
        outline: &[Vec2],
        [thick, bevel, dome]: [f32; 3],
        rim: Dab,
        face: impl Fn(Vec2) -> Vec2,
    ) {
        let n = outline.len();
        let center = outline.iter().sum::<Vec2>() / n as f32;
        let at = |u: f32| outline[(u * n as f32).round() as usize % n];
        let inner = |u: f32| {
            let q = at(u) - center;
            center + q * (1.0 - bevel / q.length().max(bevel * 1.5))
        };
        self.sheet([n, 2], |u, v| {
            let q = center.lerp(inner(u), v);
            let z = thick + dome * (1.0 - v * v);
            Stitch::new(frame.at(q.x, q.y, z), face(q))
        });
        self.sheet([n, 1], |u, v| {
            let q = inner(u).lerp(at(u), v);
            Stitch::new(frame.at(q.x, q.y, thick - v * bevel * 0.7), rim.uv())
        });
        self.sheet([n, 1], |u, v| {
            let q = at(u);
            let z = (thick - bevel * 0.7) * (1.0 - v);
            Stitch::new(frame.at(q.x, q.y, z), Dab::MetalDark.uv())
        });
        self.sheet([n, 1], |u, v| {
            let q = at(u).lerp(center, v);
            Stitch::new(frame.at(q.x, q.y, 0.0), Dab::MetalDark.uv())
        });
    }

    /// Five painted petals. The frame's Z axis points out of the flower.
    pub fn bloom(&mut self, frame: Frame, size: f32, cup: f32) {
        self.sheet([40, 5], |u, v| {
            let a = TAU * u;
            // Round petals that overlap at the base and dip at the tip.
            let s = (2.5 * a).sin().abs();
            let petal = s.powf(0.42) - 0.10 * smoothstep01((s - 0.93) / 0.07);
            let r = size * v * (0.46 + 0.54 * petal);
            let z = size * cup * v * v * (0.7 + 0.3 * petal);
            Stitch::new(
                frame.at(r * a.cos(), r * a.sin(), z),
                Tile::Bloom.uv(u, 0.06 + 0.94 * v),
            )
        });
        self.bead(
            frame.origin,
            frame.axes(0.13 * size, 0.13 * size, 0.10 * size),
            Dab::Metal,
        );
    }

    /// A flower seen from the outside of a bud or half open.
    pub fn bud(&mut self, frame: Frame, size: f32) {
        self.bead(
            frame.origin,
            frame.axes(size, size * 1.15, size),
            Dab::Bloom,
        );
        self.bead(
            frame.origin - frame.y * (size * 0.72),
            frame.axes(size * 0.66, size * 0.5, size * 0.66),
            Dab::Twig,
        );
    }

    /// Hanging tassel with a metal cap. The frame's Y axis points up.
    pub fn tassel(&mut self, frame: Frame, length: f32, radius: f32) {
        self.bead(
            frame.origin,
            frame.axes(radius * 0.42, radius * 0.46, radius * 0.42),
            Dab::MetalLight,
        );
        let profile = |v: f32| {
            let cap = smoothstep01(v / 0.10);
            let skirt = smoothstep01((v - 0.14) / 0.75);
            radius * (0.30 + 0.24 * cap + 0.46 * skirt)
        };
        let top = -radius * 0.30;
        self.sheet([20, 9], |u, v| {
            let r = profile(v) * (1.0 + 0.05 * v * (TAU * 5.0 * u).cos());
            let p = frame.radial(TAU * u) * r;
            Stitch::new(
                frame.origin + p + frame.y * (top - length * v),
                Tile::Tassel.uv(u, v),
            )
        });
        self.sheet([20, 1], |u, v| {
            let p = frame.radial(TAU * u) * (radius * (1.0 - v));
            Stitch {
                pos: frame.origin + p + frame.y * (top - length * (1.0 - 0.10 * v)),
                uv: Tile::Tassel.uv(u, 0.9),
                open: 0.6,
            }
        });
    }

    /// Band with a thickness. The path returns the centre and half width.
    pub fn band(
        &mut self,
        rows: usize,
        paint: impl Fn(f32, f32) -> Vec2,
        thick: f32,
        path: impl Fn(f32) -> (Vec3, Vec3),
    ) {
        let normal = |t: f32| {
            let (a, _) = path((t - 0.02).max(0.0));
            let (b, _) = path((t + 0.02).min(1.0));
            (a - b).cross(path(t).1).normalize_or(Vec3::Z) * -1.0
        };
        self.shell(
            [2, rows],
            thick,
            [true; 4],
            |u, v| paint(1.0 - u, v),
            |u, v, lift| {
                let (center, half) = path(v);
                Stitch::new(
                    center + half * (2.0 * u - 1.0) + normal(v) * lift,
                    paint(u, v),
                )
            },
        );
    }

    /// Adds a stocking cut from the skin and returns the point for its bow.
    pub fn hose(&mut self, panel: &Panel, body: &[EvaluatedVertex], scale: f32) -> EvaluatedVertex {
        let piece = panel.paint(body);
        let base = self.vertices.len() as u32;
        self.indices.extend(piece.indices.iter().map(|i| base + i));
        self.vertices
            .extend(piece.vertices.into_iter().map(|v| EvaluatedVertex {
                pos: v.pos / scale,
                ..v
            }));
        self.vertices[base as usize + panel.mark]
    }

    pub fn finish(mut self, scale: f32, id: u32) -> EvaluatedSculptedSubmesh {
        for v in &mut self.vertices {
            v.pos *= scale;
            v.part_id = id;
        }
        EvaluatedSculptedSubmesh {
            name: super::super::atelier::slot(id)
                .expect("known wearable")
                .0
                .into(),
            layer: SubmeshLayer::L3OutfitTunic,
            material_id: 20,
            vertices: self.vertices,
            indices: self.indices,
        }
    }
}
