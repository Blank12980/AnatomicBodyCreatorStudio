//! How far the locks that are already cut reach out. The next layer of hair
//! is laid on this measure, so that its points stay in sight.
use super::super::{SculptedVertex, Vec3};
use super::locks::Cut;
use super::skull::angles;

/// Degrees around the head, and down from the crown to its widest place.
const TURN: f32 = 4.0;
const COLS: usize = 90;
/// Millimetres of one row below that.
const DROP: f32 = 6.0;
const ROWS: usize = 160;

#[derive(Default)]
pub(super) struct Relief {
    far: Vec<[f32; COLS]>,
}

/// The place from which a point of the hair is seen: the middle of the head
/// for the upper half, the axis of the head below it.
pub(super) fn axis(p: Vec3) -> Vec3 {
    Vec3::Y * p.y.min(0.0)
}

fn place(p: Vec3) -> [f32; 2] {
    let (yaw, polar) = angles(p - axis(p));
    [
        yaw.rem_euclid(360.0) / TURN,
        polar / TURN + (-p.y).max(0.0) / DROP,
    ]
}

impl Relief {
    /// Measures the faces that were added from `start` on.
    pub fn add(&mut self, cut: &Cut, start: usize) {
        self.far.resize(ROWS, [0.0; COLS]);
        let local = |v: &SculptedVertex| (v.pos - cut.origin) / cut.scale;
        for t in cut.indices[start..].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| local(&cut.vertices[t[k] as usize]));
            // Only the outside of a lock counts.
            if (b - a).cross(c - a).dot(a - axis(a)) <= 0.0 {
                continue;
            }
            let size = a.distance(b).max(b.distance(c)).max(c.distance(a));
            // Samples as close as the cells they fall into.
            let fine = (size / DROP).ceil().max(1.0) as usize;
            for i in 0..=fine {
                for j in 0..=fine - i {
                    let [u, v] = [i, j].map(|k| k as f32 / fine as f32);
                    let p = a + (b - a) * u + (c - a) * v;
                    let [col, row] = place(p);
                    if let Some(cells) = self.far.get_mut(row as usize) {
                        let cell = &mut cells[col as usize % COLS];
                        *cell = cell.max((p - axis(p)).length());
                    }
                }
            }
        }
    }

    /// Takes over what another measure has found.
    pub fn merge(&mut self, other: &Self) {
        self.far.resize(ROWS, [0.0; COLS]);
        for (cells, more) in self.far.iter_mut().zip(&other.far) {
            for (cell, more) in cells.iter_mut().zip(more) {
                *cell = cell.max(*more);
            }
        }
    }

    /// Reach of the hair in the direction of a point, or zero where there is
    /// none. With a `care` of one it is the most around that place, which a
    /// thin point needs next to the edge of a lock.
    pub fn at(&self, p: Vec3, care: f32) -> f32 {
        let [col, row] = place(p).map(|v| v - 0.5);
        let [u, v] = [col, row].map(|v| v - v.floor());
        let cell = |i: f32, j: f32| {
            let col = (col.floor() + i).rem_euclid(COLS as f32) as usize % COLS;
            let row = (row.floor() + j).max(0.0) as usize;
            self.far.get(row).map_or(0.0, |cells| cells[col])
        };
        let corner = [
            cell(0.0, 0.0),
            cell(1.0, 0.0),
            cell(0.0, 1.0),
            cell(1.0, 1.0),
        ];
        // Next to an open place the hair that is there counts.
        let most = corner.iter().fold(0.0_f32, |m, &v| m.max(v));
        let [a, b, c, d] = corner.map(|v| if v > 0.0 { v } else { most });
        let (top, low) = (a + (b - a) * u, c + (d - c) * u);
        let even = top + (low - top) * v;
        even + (most - even) * care
    }
}
