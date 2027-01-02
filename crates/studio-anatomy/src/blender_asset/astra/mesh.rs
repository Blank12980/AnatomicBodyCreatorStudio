//! Shared swept surfaces in millimetres. U closes around each section.
use super::{EvaluatedSculptedSubmesh, EvaluatedVertex, SubmeshLayer, Vec2, Vec3, TAU};

pub(super) type Dye = [f32; 3];

pub(super) const INK: Dye = [0.019, 0.014, 0.035];
pub(super) const PLUM: Dye = [0.078, 0.032, 0.079];
pub(super) const ROSE: Dye = [0.44, 0.034, 0.048];
pub(super) const SILK: Dye = [0.82, 0.65, 0.52];
pub(super) const GOLD: Dye = [0.81, 0.44, 0.16];
pub(super) const JADE: Dye = [0.032, 0.55, 0.48];

#[derive(Clone, Copy)]
pub(super) enum Finish {
    Cloth,
    Leather,
    Metal,
    Lacquer,
    Stone,
}

#[derive(Default)]
pub(super) struct Piece {
    vertices: Vec<EvaluatedVertex>,
    indices: Vec<u32>,
}

impl Piece {
    fn vertex(&mut self, pos: Vec3, uv: Vec2, color: Dye, finish: Finish) {
        self.vertices.push(EvaluatedVertex {
            pos,
            normal: Vec3::ZERO,
            uv,
            color: [color[0], color[1], color[2], 1.0],
            layer_id: 4.0,
            material_id: 19,
            part_id: 20,
            tension: 0.0,
            face_mask: match finish {
                Finish::Cloth => 0.12,
                Finish::Leather => 0.32,
                Finish::Metal => 0.64,
                Finish::Lacquer => 0.99,
                Finish::Stone => 0.9,
            },
        });
    }

    // A single fan keeps the horizontal bottom closed without collapsed quads.
    pub fn sole(&mut self, count: u32, color: Dye, rim: impl Fn(f32) -> Vec3) {
        let start = self.vertices.len() as u32;
        let mut center = Vec3::ZERO;
        for i in 0..count {
            let a = TAU * i as f32 / count as f32;
            let pos = rim(a);
            center += pos;
            self.vertex(
                pos,
                Vec2::new(0.5 + 0.5 * a.sin(), 0.5 + 0.5 * a.cos()),
                color,
                Finish::Leather,
            );
            self.indices
                .extend([start + count, start + (i + 1) % count, start + i]);
        }
        self.vertex(
            center / count as f32,
            Vec2::splat(0.5),
            color,
            Finish::Leather,
        );
    }

    // U cross V points outwards. A closed section has no duplicate UV seam.
    pub fn grid(
        &mut self,
        cols: usize,
        rows: usize,
        wrap: bool,
        finish: Finish,
        sample: impl Fn(f32, f32) -> (Vec3, Dye),
    ) {
        let start = self.vertices.len();
        let stride = cols + usize::from(!wrap);
        for j in 0..=rows {
            let t = j as f32 / rows as f32;
            for i in 0..stride {
                let u = i as f32 / cols as f32;
                let (pos, color) = sample(u, t);
                self.vertex(pos, Vec2::new(u, t), color, finish);
                if j == 0 || i == cols {
                    continue;
                }
                let a = (start + (j - 1) * stride + i) as u32;
                let b = (start + (j - 1) * stride + (i + 1) % stride) as u32;
                let c = a + stride as u32;
                let d = b + stride as u32;
                self.indices.extend([a, b, c, b, d, c]);
            }
        }
    }

    pub fn loft(
        &mut self,
        cols: usize,
        rows: usize,
        finish: Finish,
        dye: Dye,
        sample: impl Fn(f32, f32) -> Vec3,
    ) {
        self.grid(cols, rows, true, finish, |u, t| (sample(TAU * u, t), dye));
    }

    pub fn bead(&mut self, center: Vec3, axes: [Vec3; 3], finish: Finish, dye: Dye) {
        let [x, y, z] = axes;
        self.loft(16, 10, finish, dye, |a, t| {
            let (s, c) = a.sin_cos();
            let (v, r) = ((t - 0.5) * 3.139).sin_cos();
            center + (x * s + z * c) * r + y * v
        });
    }

    // Sweep a raised piping or wire along a rail. The reference axis
    // follows the dress frame, so the tubing stays stable in a turn.
    pub fn cord(
        &mut self,
        rows: usize,
        axis: Vec3,
        radius: f32,
        dye: Dye,
        path: impl Fn(f32) -> Vec3,
    ) {
        let rail: Vec<_> = (0..=rows).map(|i| path(i as f32 / rows as f32)).collect();
        self.loft(8, rows, Finish::Metal, dye, |a, t| {
            let i = (t * rows as f32).round() as usize;
            let up = (rail[(i + 1).min(rows)] - rail[i.saturating_sub(1)]).normalize_or(Vec3::Y);
            let x = up.cross(axis).normalize_or(up.any_orthonormal_vector());
            let (s, c) = a.sin_cos();
            rail[i] + (x * s + x.cross(up) * c) * radius
        });
    }

    pub fn finish(mut self, scale: f32, id: u32) -> EvaluatedSculptedSubmesh {
        for tri in self.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| self.vertices[i as usize].pos);
            let normal = (b - a).cross(c - a);
            for &i in tri {
                self.vertices[i as usize].normal += normal;
            }
        }
        for v in &mut self.vertices {
            v.normal = v.normal.normalize_or(Vec3::Z);
            v.pos *= scale;
        }
        EvaluatedSculptedSubmesh {
            name: crate::blender_asset::atelier::slot(id)
                .expect("known wearable")
                .0
                .into(),
            layer: SubmeshLayer::L3OutfitTunic,
            material_id: 19,
            vertices: self.vertices,
            indices: self.indices,
        }
    }
}
