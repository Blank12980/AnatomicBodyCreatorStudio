//! The shape of a finished head as distances from its middle. Hair is cut
//! around this measure, so it fits every face the studio can make.
use super::super::{SculptedSubmesh, Vec3};

const COLS: usize = 72;
const ROWS: usize = 37;
/// Degrees between two samples in either direction.
const STEP: f32 = 5.0;

#[derive(Clone, Debug)]
pub(in crate::blender_asset) struct Skull {
    /// Middle of the head in the bind pose, metres.
    pub centre: Vec3,
    /// Height of the eyes over the middle, millimetres.
    pub eyes: f32,
    /// Millimetres, by the angle from the crown and around it.
    radius: Vec<[f32; COLS]>,
}

/// Unit vector from two angles in degrees: around the head from the face
/// towards the left ear, and down from the crown.
pub(super) fn ray(yaw: f32, polar: f32) -> Vec3 {
    let (sin, cos) = yaw.to_radians().sin_cos();
    let (r, up) = polar.to_radians().sin_cos();
    Vec3::new(sin * r, up, cos * r)
}

/// Both angles of a direction.
pub(super) fn angles(d: Vec3) -> (f32, f32) {
    let d = d.normalize_or(Vec3::Y);
    (
        d.x.atan2(d.z).to_degrees(),
        d.y.clamp(-1.0, 1.0).acos().to_degrees(),
    )
}

impl Skull {
    /// `points` are the control vertices of the skin on the finished face.
    pub fn measure(points: &[Vec3], body: &SculptedSubmesh, eyes_y: f32) -> Self {
        let band = points
            .iter()
            .filter(|p| (p.y - eyes_y - 0.045).abs() < 0.02 && p.x.abs() < 0.02);
        let (back, front) = band.fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)));
        let centre = Vec3::new(0.0, eyes_y + 0.022, 0.5 * (back + front));
        let ear = |i: usize| body.ear_mask.get(i).copied().unwrap_or_default() > 0.02;
        let mut radius = vec![[0.0f32; COLS]; ROWS];
        for q in &body.quads {
            let q = q.map(|i| i as usize);
            let p = q.map(|i| (points[i] - centre) * 1000.0);
            let far = p.iter().any(|p| p.length_squared() > 175.0f32.powi(2));
            if far || q.iter().any(|&i| ear(i)) {
                continue;
            }
            // The faces of the control mesh are wider than one cell.
            const FINE: usize = 7;
            for i in 0..FINE {
                for j in 0..FINE {
                    let [u, v] = [i, j].map(|k| (k as f32 + 0.5) / FINE as f32);
                    let at = p[0].lerp(p[1], u).lerp(p[3].lerp(p[2], u), v);
                    let (yaw, polar) = angles(at);
                    let row = (polar / STEP).round() as usize;
                    let col = (yaw.rem_euclid(360.0) / STEP).round() as usize % COLS;
                    let cell = &mut radius[row.min(ROWS - 1)][col];
                    *cell = cell.max(at.length());
                }
            }
        }
        let mut skull = Self {
            centre,
            eyes: (eyes_y - centre.y) * 1000.0,
            radius,
        };
        skull.fill();
        skull
    }

    /// Closes the places without skin, such as the ears, from their edges.
    fn fill(&mut self) {
        let known: Vec<[bool; COLS]> = self.radius.iter().map(|r| r.map(|v| v > 0.0)).collect();
        for pass in 0..60 {
            let old = self.radius.clone();
            for (row, line) in self.radius.iter_mut().enumerate() {
                for (col, cell) in line.iter_mut().enumerate() {
                    if known[row][col] && pass < 58 {
                        continue;
                    }
                    let near = [
                        old[row.saturating_sub(1)][col],
                        old[(row + 1).min(ROWS - 1)][col],
                        old[row][(col + 1) % COLS],
                        old[row][(col + COLS - 1) % COLS],
                    ];
                    let set = near.iter().filter(|v| **v > 0.0);
                    let count = set.clone().count();
                    if count == 0 {
                        continue;
                    }
                    let mean = set.sum::<f32>() / count as f32;
                    // The last passes only take the steps out of the measure.
                    *cell = if known[row][col] {
                        0.5 * (*cell + mean)
                    } else {
                        mean
                    };
                }
            }
        }
    }

    /// Distance from the middle to the skin, millimetres.
    pub fn at(&self, yaw: f32, polar: f32) -> f32 {
        let (x, y) = (yaw.rem_euclid(360.0) / STEP, polar.clamp(0.0, 179.9) / STEP);
        let (c, r) = (x as usize % COLS, (y as usize).min(ROWS - 2));
        let (u, v) = (x.fract(), y - r as f32);
        let row = |r: usize| {
            let line = &self.radius[r];
            line[c] + (line[(c + 1) % COLS] - line[c]) * u
        };
        row(r) + (row(r + 1) - row(r)) * v
    }

    /// A point over the skin, millimetres from the middle.
    pub fn over(&self, d: Vec3, lift: f32) -> Vec3 {
        let (yaw, polar) = angles(d);
        d.normalize_or(Vec3::Y) * (self.at(yaw, polar) + lift)
    }

    /// The surface seen from the front, at a width and a height.
    pub fn ahead(&self, x: f32, y: f32, lift: f32) -> Vec3 {
        let mut z = 90.0;
        for _ in 0..8 {
            let p = self.over(Vec3::new(x, y, z), lift);
            let rest = p.length_squared() - x * x - y * y;
            z = rest.max(4.0).sqrt();
        }
        Vec3::new(x, y, z)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::couture::tests::asset;
    use super::super::Face;
    use super::*;

    #[test]
    fn the_measure_follows_the_head_without_the_ears() {
        for name in ["female", "male"] {
            let asset = asset(name);
            for face in [Face::Modelled, Face::Adult, Face::Doll] {
                if face == Face::Doll && name == "male" {
                    continue;
                }
                let skull = asset.skull(face).unwrap();
                let (crown, back) = (skull.at(0.0, 0.0), skull.at(180.0, 80.0));
                let (left, right) = (skull.at(90.0, 85.0), skull.at(270.0, 85.0));
                assert!((95.0..125.0).contains(&crown), "{name} {face:?} {crown}");
                assert!((85.0..120.0).contains(&back), "{name} {face:?} {back}");
                assert!((66.0..95.0).contains(&left), "{name} {face:?} {left}");
                assert!((left - right).abs() < 2.0);
                // No step anywhere on the part that carries hair.
                for polar in (0..125).step_by(5) {
                    for yaw in (0..360).step_by(5) {
                        let r = skull.at(yaw as f32, polar as f32);
                        let next = skull.at(yaw as f32 + 5.0, polar as f32);
                        assert!((r - next).abs() < 14.0, "{name} {face:?} {yaw} {polar}");
                    }
                }
                let brow = skull.ahead(20.0, skull.eyes + 30.0, 0.0);
                assert!((brow.x - 20.0).abs() < 1e-3 && brow.z > 60.0);
            }
        }
    }

    #[test]
    fn angles_and_rays_are_inverse() {
        for (yaw, polar) in [(0.0, 40.0), (75.0, 90.0), (-140.0, 120.0)] {
            let (a, b) = angles(ray(yaw, polar));
            assert!((a - yaw).abs() < 1e-3 && (b - polar).abs() < 1e-3);
        }
    }
}
