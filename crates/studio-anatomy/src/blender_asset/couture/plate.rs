//! A thin plate over scattered heights. Of all the sheets that meet them it
//! bends least, so it also closes a wide hole without a dent.
use super::Vec2;

/// Distances are measured in this many millimetres to keep the numbers near
/// one.
const UNIT: f32 = 20.0;

/// How easily the plate lets go of a height. A trace of it keeps points that
/// lie close together from tearing at each other.
const GIVE: f64 = 3e-2;

pub(super) struct Plate {
    /// Every point with its pull on the plate.
    pulls: Vec<(Vec2, f32)>,
    /// Height in the middle and the slopes of the plane under it.
    plane: [f32; 3],
}

/// Height of a plate that is pushed at a distance, given squared.
fn dent(far: f32) -> f32 {
    if far > 1e-9 {
        0.5 * far * far.ln()
    } else {
        0.0
    }
}

/// Solves linear equations, their right side is the last column.
fn solve(mut rows: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = rows.len();
    for i in 0..n {
        let pivot = (i..n).max_by(|&a, &b| rows[a][i].abs().total_cmp(&rows[b][i].abs()))?;
        rows.swap(i, pivot);
        let (done, rest) = rows.split_at_mut(i + 1);
        let row = &done[i];
        if row[i].abs() < 1e-9 {
            return None;
        }
        for other in rest {
            let f = other[i] / row[i];
            if f != 0.0 {
                for (o, r) in other[i..].iter_mut().zip(&row[i..]) {
                    *o -= f * r;
                }
            }
        }
    }
    let mut out = vec![0.0; n];
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|j| rows[i][j] * out[j]).sum();
        out[i] = (rows[i][n] - known) / rows[i][i];
    }
    Some(out)
}

impl Plate {
    /// Nothing for points that do not span a plane.
    pub(super) fn through(points: &[(Vec2, f32)]) -> Option<Self> {
        let n = points.len();
        let flat = |p: Vec2| [1.0, f64::from(p.x / UNIT), f64::from(p.y / UNIT)];
        let heights = points.iter().enumerate().map(|(i, (p, height))| {
            let far = |q: Vec2| p.distance_squared(q) / (UNIT * UNIT);
            let mut row: Vec<_> = points
                .iter()
                .map(|(q, _)| f64::from(dent(far(*q))))
                .collect();
            row[i] += GIVE;
            row.extend(flat(*p));
            row.push(f64::from(*height));
            row
        });
        // The pulls neither lift nor tilt the plate as a whole.
        let balance = (0..3).map(|k| {
            let mut row: Vec<_> = points.iter().map(|(p, _)| flat(*p)[k]).collect();
            row.extend([0.0; 4]);
            row
        });
        let found = solve(heights.chain(balance).collect())?;
        let pulls = points.iter().zip(&found);
        Some(Self {
            pulls: pulls.map(|((p, _), pull)| (*p, *pull as f32)).collect(),
            plane: [0, 1, 2].map(|k| found[n + k] as f32),
        })
    }

    pub(super) fn at(&self, p: Vec2) -> f32 {
        let pull = |(q, pull): &(Vec2, f32)| pull * dent(p.distance_squared(*q) / (UNIT * UNIT));
        let [high, x, y] = self.plane;
        high + (x * p.x + y * p.y) / UNIT + self.pulls.iter().map(pull).sum::<f32>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rings of points around a hole.
    fn ring(height: impl Fn(Vec2) -> f32) -> Vec<(Vec2, f32)> {
        let place = |i: usize| Vec2::from_angle(i as f32 * 2.4) * (18.0 + (i % 7) as f32 * 4.0);
        (0..90).map(place).map(|p| (p, height(p))).collect()
    }

    #[test]
    fn a_plate_meets_its_points_and_closes_the_hole_between_them() {
        let bowl = |p: Vec2| 4.0 + 0.1 * p.x - 0.05 * p.y - 0.004 * p.length_squared();
        let points = ring(bowl);
        let plate = Plate::through(&points).unwrap();
        for (p, height) in &points {
            assert!((plate.at(*p) - height).abs() < 0.05, "{p}");
        }
        for p in [Vec2::ZERO, Vec2::new(9.0, -4.0), Vec2::new(-8.0, 12.0)] {
            assert!((plate.at(p) - bowl(p)).abs() < 0.35, "{p}");
        }
    }

    #[test]
    fn a_plane_stays_a_plane_and_a_bump_stays_where_it_is() {
        let tilted = |p: Vec2| 2.0 + 0.3 * p.x - 0.2 * p.y;
        let plate = Plate::through(&ring(tilted)).unwrap();
        for p in [Vec2::ZERO, Vec2::new(40.0, 30.0), Vec2::new(-11.0, 5.0)] {
            assert!((plate.at(p) - tilted(p)).abs() < 1e-2, "{p}");
        }
        let bump = |p: Vec2| 3.0 * (-(p - Vec2::new(0.0, 30.0)).length_squared() / 60.0).exp();
        let plate = Plate::through(&ring(bump)).unwrap();
        assert!(plate.at(Vec2::new(0.0, -6.0)).abs() < 0.2);
    }

    #[test]
    fn too_few_points_make_no_plate() {
        assert!(Plate::through(&[]).is_none());
        let line: Vec<_> = (0..9).map(|i| (Vec2::new(i as f32, 0.0), 1.0)).collect();
        assert!(Plate::through(&line).is_none());
    }
}
