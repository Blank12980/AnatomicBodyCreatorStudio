//! A closed surface to lay things on: the nearest place on it, and how deep
//! a point lies under it. Millimetres.
use super::Vec3;

const CELL: f32 = 24.0;

/// A place on the surface.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    /// Corners of the face it lies on, with the share of each.
    pub corners: [u32; 3],
    pub share: [f32; 3],
    /// Smoother than the flat face itself.
    pub at: Vec3,
    pub out: Vec3,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Shell {
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
    /// Faces around every point.
    around: Vec<Vec<u32>>,
    grid: Grid,
}

/// Points sorted into the cells of a box, those of one row of cells in line.
#[derive(Clone, Debug, Default)]
struct Grid {
    low: Vec3,
    size: [usize; 3],
    /// Where the points of every cell begin, and the end of the last one.
    starts: Vec<u32>,
    points: Vec<(u32, Vec3)>,
}

impl Grid {
    fn new(points: &[Vec3], is_used: impl Fn(usize) -> bool) -> Self {
        let used = || points.iter().enumerate().filter(|(i, _)| is_used(*i));
        if used().next().is_none() {
            return Self::default();
        }
        let ends = [Vec3::MAX, Vec3::MIN];
        let [low, high] = used().fold(ends, |[lo, hi], (_, p)| [lo.min(*p), hi.max(*p)]);
        let size = ((high - low) / CELL).to_array().map(|n| n as usize + 1);
        let mut grid = Self {
            low,
            size,
            starts: vec![0; size.iter().product::<usize>() + 1],
            points: vec![(0, Vec3::ZERO); used().count()],
        };
        let cells: Vec<_> = used().map(|(i, p)| (grid.cell(*p), i as u32, *p)).collect();
        for (cell, ..) in &cells {
            grid.starts[cell + 1] += 1;
        }
        for k in 1..grid.starts.len() {
            grid.starts[k] += grid.starts[k - 1];
        }
        let mut next = grid.starts.clone();
        for (cell, i, p) in cells {
            grid.points[next[cell] as usize] = (i, p);
            next[cell] += 1;
        }
        grid
    }

    /// Column, row and layer of a place, drawn into the box.
    fn place(&self, p: Vec3) -> [usize; 3] {
        let at = ((p - self.low) / CELL).to_array();
        std::array::from_fn(|k| (at[k].max(0.0) as usize).min(self.size[k].saturating_sub(1)))
    }

    fn cell(&self, p: Vec3) -> usize {
        let [x, y, z] = self.place(p);
        (z * self.size[1] + y) * self.size[0] + x
    }

    fn near(&self, p: Vec3, reach: f32, mut found: impl FnMut(u32, Vec3, f32)) {
        if self.points.is_empty() {
            return;
        }
        let [lo, hi] = [p - Vec3::splat(reach), p + Vec3::splat(reach)].map(|p| self.place(p));
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                let row = (z * self.size[1] + y) * self.size[0];
                let [from, to] = [row + lo[0], row + hi[0] + 1].map(|c| self.starts[c] as usize);
                for &(i, q) in &self.points[from..to] {
                    let far = q.distance_squared(p);
                    if far <= reach * reach {
                        found(i, q, far);
                    }
                }
            }
        }
    }
}

/// Shares of the corners for the point of a triangle nearest to `p`.
pub(super) fn nearest([a, b, c]: [Vec3; 3], p: Vec3) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let sum = 1.0 / (va + vb + vc);
    [1.0 - (vb + vc) * sum, vb * sum, vc * sum]
}

impl Shell {
    /// Every point of `points` stands for one place, seams are closed.
    pub fn new(points: Vec<Vec3>, faces: Vec<[u32; 3]>) -> Self {
        let mut shell = Self {
            normals: vec![Vec3::ZERO; points.len()],
            around: vec![Vec::with_capacity(6); points.len()],
            points,
            faces,
            grid: Grid::default(),
        };
        for (i, face) in (0u32..).zip(&shell.faces) {
            for &corner in face {
                shell.around[corner as usize].push(i);
            }
        }
        shell.grid = Grid::new(&shell.points, |i| !shell.around[i].is_empty());
        shell.settle();
        shell
    }

    /// Area-weighted normals of the points as they are now.
    fn settle(&mut self) {
        for face in &self.faces {
            let [a, b, c] = face.map(|i| self.points[i as usize]);
            let area = (b - a).cross(c - a);
            for &i in face {
                self.normals[i as usize] += area;
            }
        }
        for n in &mut self.normals {
            *n = n.normalize_or(Vec3::Y);
        }
    }

    /// Calls `found` with every point within `reach`, its place and the square
    /// of its distance.
    pub fn near(&self, p: Vec3, reach: f32, found: impl FnMut(u32, Vec3, f32)) {
        self.grid.near(p, reach, found);
    }

    /// The nearest place whose skin faces about the same way as `way`.
    pub fn land(&self, p: Vec3, way: Vec3) -> Option<Spot> {
        let mut best: Option<(f32, [u32; 3], [f32; 3])> = None;
        for reach in [18.0, 36.0, 72.0, 144.0] {
            self.near(p, reach, |point, _, _| {
                for &face in &self.around[point as usize] {
                    let corners = self.faces[face as usize];
                    let [a, b, c] = corners.map(|i| self.points[i as usize]);
                    if (b - a).cross(c - a).dot(way) <= 0.0 {
                        continue;
                    }
                    let share = nearest([a, b, c], p);
                    let q = a * share[0] + b * share[1] + c * share[2];
                    let far = q.distance_squared(p);
                    if best.is_none_or(|(old, ..)| far < old) {
                        best = Some((far, corners, share));
                    }
                }
            });
            if best.is_some_and(|(far, ..)| far.sqrt() < reach - 14.0) {
                break;
            }
        }
        best.map(|(_, corners, share)| self.spot(corners, share))
    }

    /// Flat faces are rounded by the normals of their corners.
    fn spot(&self, corners: [u32; 3], share: [f32; 3]) -> Spot {
        let mix = |of: &[Vec3]| -> Vec3 {
            let parts = corners.iter().zip(share);
            parts.map(|(&i, s)| of[i as usize] * s).sum()
        };
        let flat = mix(&self.points);
        let round: Vec3 = corners
            .iter()
            .zip(share)
            .map(|(&i, s)| {
                let (q, n) = (self.points[i as usize], self.normals[i as usize]);
                (flat - n * (flat - q).dot(n)) * s
            })
            .sum();
        Spot {
            corners,
            share,
            at: flat.lerp(round, 0.75),
            out: mix(&self.normals).normalize_or(Vec3::Y),
        }
    }

    /// Mean of the surface around a place on it, without its finer forms. Only
    /// what faces the same way counts.
    pub fn calm(&self, p: Vec3, out: Vec3, reach: f32) -> Vec3 {
        let (mut sum, mut total) = (p * 1e-6, 1e-6);
        self.near(p, 2.4 * reach, |i, q, far| {
            if self.normals[i as usize].dot(out) <= 0.0 {
                return;
            }
            let faces = self.around[i as usize].iter().map(|&face| {
                let [a, b, c] = self.faces[face as usize].map(|i| self.points[i as usize]);
                (b - a).cross(c - a).length()
            });
            let w = faces.sum::<f32>() * (-far / (2.0 * reach * reach)).exp();
            sum += q * w;
            total += w;
        });
        sum / total
    }

    /// How deep a point lies under the surface, and the way out. Smooth from
    /// point to point, unlike the distance to the nearest face.
    pub fn depth(&self, p: Vec3) -> Option<(f32, Vec3)> {
        self.depth_within(p, 176.0)
    }

    /// The same for places that have the surface close by, `reach` or a little
    /// more. Most of the inside of a body is not worth the search.
    pub fn depth_within(&self, p: Vec3, reach: f32) -> Option<(f32, Vec3)> {
        for look in [22.0, 44.0, 88.0, 176.0] {
            let mut nearest = f32::MAX;
            self.near(p, look, |_, _, far| nearest = nearest.min(far));
            if nearest.sqrt() > look - 12.0 {
                if look >= reach {
                    return None;
                }
                continue;
            }
            let (mut sum, mut out, mut total) = (0.0, Vec3::ZERO, 0.0);
            let soft = 7.0 * (7.0 + nearest.sqrt());
            self.near(p, look, |i, q, far| {
                let n = self.normals[i as usize];
                let w = (-(far - nearest) / soft).exp();
                sum += w * (q - p).dot(n);
                out += w * n;
                total += w;
            });
            return Some((sum / total, out.normalize_or(Vec3::Y)));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    /// A ball of 60 mm.
    fn ball() -> Shell {
        let (rows, columns) = (24_u32, 40_u32);
        let mut points = Vec::new();
        for r in 0..=rows {
            for c in 0..columns {
                let (up, turn) = (PI * r as f32 / rows as f32, TAU * c as f32 / columns as f32);
                points
                    .push(60.0 * Vec3::new(up.sin() * turn.cos(), up.cos(), up.sin() * turn.sin()));
            }
        }
        let at = |r: u32, c: u32| r * columns + c % columns;
        let mut faces = Vec::new();
        for r in 0..rows {
            for c in 0..columns {
                let [a, b, d, e] = [at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1)];
                if r > 0 {
                    faces.push([a, b, e]);
                }
                if r + 1 < rows {
                    faces.push([a, e, d]);
                }
            }
        }
        Shell::new(points, faces)
    }

    #[test]
    fn a_grid_finds_every_point_in_reach_once() {
        let ball = ball();
        // Points without a face are left out.
        let grid = Grid::new(&ball.points, |i| i % 7 != 0);
        for (place, reach) in [
            (Vec3::new(40.0, 30.0, -20.0), 14.0),
            (Vec3::new(0.0, 61.0, 0.0), 25.0),
            (Vec3::new(-64.0, 0.0, 3.0), 9.0),
            (Vec3::new(300.0, 0.0, 0.0), 20.0),
        ] {
            let mut found = Vec::new();
            grid.near(place, reach, |i, p, far| {
                assert!(p == ball.points[i as usize] && far == p.distance_squared(place));
                found.push(i as usize);
            });
            found.sort_unstable();
            let inside =
                |i: &usize| !i.is_multiple_of(7) && ball.points[*i].distance(place) <= reach;
            let all: Vec<usize> = (0..ball.points.len()).filter(inside).collect();
            assert_eq!(found, all, "{place} {reach}");
        }
        let empty = Grid::new(&ball.points, |_| false);
        empty.near(Vec3::ZERO, 1e3, |_, _, _| {
            panic!("there is nothing to find")
        });
    }

    #[test]
    fn places_and_depths_are_those_of_a_ball() {
        let ball = ball();
        for p in [
            Vec3::new(50.0, 10.0, 8.0),
            Vec3::new(-20.0, 64.0, 30.0),
            Vec3::new(3.0, -8.0, -57.0),
        ] {
            let way = p.normalize();
            let spot = ball.land(p, way).unwrap();
            assert!(spot.at.distance(way * 60.0) < 0.8, "{p}: {}", spot.at);
            assert!(spot.out.dot(way) > 0.995);
            assert!((spot.share.iter().sum::<f32>() - 1.0).abs() < 1e-4);
            let (depth, out) = ball.depth(p).unwrap();
            // The mean over a round surface lies a little below it.
            let true_depth = 60.0 - p.length();
            let round = 7.0 * (7.0 + true_depth.abs()) / 120.0;
            assert!((depth - true_depth).abs() < round + 0.3, "{p}: {depth}");
            assert!(out.dot(way) > 0.99);
        }
        // The other side of a thin body is no place to land on.
        let spot = ball.land(Vec3::new(0.0, 40.0, 0.0), Vec3::NEG_Y).unwrap();
        assert!(spot.at.y < 0.0);
    }
}
