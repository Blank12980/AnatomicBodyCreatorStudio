//! Closed bodies blended from a few simple ones, and the meshes of them.
//! Bones are made of these. Millimetres.
use super::{share_out, Quat, Vec3, HANDS};

#[derive(Clone, Debug)]
pub(super) enum Form {
    /// Two balls and all between them.
    Rod([Vec3; 2], [f32; 2]),
    /// The same through many points, each with its radius.
    Line(Vec<(Vec3, f32)>),
    /// A rod pressed flat across the given direction, which is as long as the
    /// press is strong: twice as thin for a length of two.
    Blade([Vec3; 2], [f32; 2], Vec3),
    /// Middle, half axes and their turn.
    Egg(Vec3, Vec3, Quat),
    /// The same for a box with round edges.
    Slab(Vec3, Vec3, Quat, f32),
}
use Form::*;

impl Form {
    fn distance(&self, p: Vec3) -> f32 {
        let rod = |a: Vec3, b: Vec3, ra: f32, rb: f32| {
            let line = b - a;
            let t = ((p - a).dot(line) / line.length_squared().max(1e-6)).clamp(0.0, 1.0);
            (p - a - line * t).length() - (ra + (rb - ra) * t)
        };
        match *self {
            Rod([a, b], [ra, rb]) => rod(a, b, ra, rb),
            Line(ref points) => {
                let rods = points
                    .windows(2)
                    .map(|w| rod(w[0].0, w[1].0, w[0].1, w[1].1));
                rods.fold(f32::MAX, f32::min)
            }
            Blade([a, b], [ra, rb], flat) => {
                let line = b - a;
                let t = ((p - a).dot(line) / line.length_squared().max(1e-6)).clamp(0.0, 1.0);
                let off = p - a - line * t;
                let press = flat.length();
                let way = flat / press;
                let up = off.dot(way);
                let pressed = off + way * (up * (press - 1.0));
                let r = ra + (rb - ra) * t;
                // Back to a true distance, by the steepness on this side.
                let steep = (pressed + way * (up * press * (press - 1.0))).length();
                let far = pressed.length();
                (far - r) * (far / steep.max(1e-4)).clamp(1.0 / press, 1.0)
            }
            Egg(at, half, turn) => {
                let q = turn.conjugate() * (p - at);
                let near = (q / half).length();
                let steep = (q / (half * half)).length();
                if steep < 1e-6 {
                    return -half.min_element();
                }
                near * (near - 1.0) / steep
            }
            Slab(at, half, turn, round) => {
                let q = (turn.conjugate() * (p - at)).abs() - (half - Vec3::splat(round));
                q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - round
            }
        }
    }

    /// Middle of the form and the farthest it reaches from there.
    fn ball(&self) -> (Vec3, f32) {
        match *self {
            Rod([a, b], [ra, rb]) | Blade([a, b], [ra, rb], _) => {
                (0.5 * (a + b), 0.5 * a.distance(b) + ra.max(rb))
            }
            Line(ref points) => {
                let middle = points.iter().map(|p| p.0).sum::<Vec3>() / points.len() as f32;
                let reach = points.iter().map(|&(p, r)| p.distance(middle) + r);
                (middle, reach.fold(0.0, f32::max))
            }
            Egg(at, half, _) => (at, half.max_element()),
            Slab(at, half, ..) => (at, half.length()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Join,
    Cut,
}

/// Forms in the order they are added and taken away, each with the width of
/// the soft seam it makes.
#[derive(Clone, Debug, Default)]
pub(super) struct Solid {
    /// The last is the ball around the form.
    steps: Vec<(Step, f32, Form, (Vec3, f32))>,
}

/// Smooth curve through values at even steps.
pub(super) fn along<T>(values: &[T], t: f32) -> T
where
    T: Copy + std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>,
{
    let last = values.len() - 1;
    let at = t.clamp(0.0, 1.0) * last as f32;
    let i = (at as usize).min(last.saturating_sub(1));
    let f = at - i as f32;
    let get = |k: isize| values[(i as isize + k).clamp(0, last as isize) as usize];
    let [a, b, c, d] = [get(-1), get(0), get(1), get(2)];
    let (f2, f3) = (f * f, f * f * f);
    a * (-0.5 * f + f2 - 0.5 * f3)
        + b * (1.0 - 2.5 * f2 + 1.5 * f3)
        + c * (0.5 * f + 2.0 * f2 - 1.5 * f3)
        + d * (0.5 * f3 - 0.5 * f2)
}

/// The smaller of two, rounded where they meet.
fn soft_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0);
    a.min(b) - if k > 0.0 { h * h / (4.0 * k) } else { 0.0 }
}

impl Solid {
    pub fn add(&mut self, seam: f32, form: Form) -> &mut Self {
        let ball = form.ball();
        self.steps.push((Step::Join, seam, form, ball));
        self
    }

    pub fn cut(&mut self, seam: f32, form: Form) -> &mut Self {
        let ball = form.ball();
        self.steps.push((Step::Cut, seam, form, ball));
        self
    }

    /// A smooth curve through points with a radius at each.
    pub fn string(&mut self, seam: f32, points: &[(Vec3, f32)]) -> &mut Self {
        let places: Vec<Vec3> = points.iter().map(|p| p.0).collect();
        let radii: Vec<f32> = points.iter().map(|p| p.1).collect();
        let steps = if points.len() > 2 {
            4 * (points.len() - 1)
        } else {
            1
        };
        let at = |k: usize| k as f32 / steps as f32;
        let line = (0..=steps).map(|k| (along(&places, at(k)), along(&radii, at(k))));
        self.add(seam, Line(line.collect()))
    }

    pub fn distance(&self, p: Vec3) -> f32 {
        self.steps
            .iter()
            .fold(1e4, |d, &(step, seam, ref form, (at, reach))| {
                // A form that lies further off than its seam has no say.
                let least = match step {
                    Step::Join => d + seam,
                    Step::Cut => seam - d,
                } + reach;
                if least < 0.0 || p.distance_squared(at) > least * least {
                    return d;
                }
                let other = form.distance(p);
                match step {
                    Step::Join => soft_min(d, other, seam),
                    Step::Cut => -soft_min(-d, other, seam),
                }
            })
    }

    /// The box around all that was added.
    fn bounds(&self) -> [Vec3; 2] {
        let joined = self.steps.iter().filter(|s| matches!(s.0, Step::Join));
        joined.fold(
            [Vec3::MAX, Vec3::MIN],
            |[lo, hi], &(_, seam, _, (at, reach))| {
                let reach = Vec3::splat(reach + 0.3 * seam + 1.0);
                [lo.min(at - reach), hi.max(at + reach)]
            },
        )
    }

    pub fn mesh(&self, step: f32) -> Mesh {
        let [lo, hi] = self.bounds();
        mesh(&|p| self.distance(p), lo, hi, step)
    }
}

/// A field that costs a lot, known on a grid and smooth in between.
pub(super) struct Sampled {
    lo: Vec3,
    step: f32,
    size: [usize; 3],
    values: Vec<f32>,
}

impl Sampled {
    pub fn new(field: &(impl Fn(Vec3) -> f32 + Sync), lo: Vec3, hi: Vec3, step: f32) -> Self {
        let size = ((hi - lo) / step).to_array().map(|n| n as usize + 4);
        let lo = lo - Vec3::splat(step);
        let layers: Vec<usize> = (0..size[2]).collect();
        let slabs = share_out(&layers, HANDS, |&z| {
            let row = |y: usize| {
                let at = move |x: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
                (0..size[0]).map(move |x| field(at(x)))
            };
            (0..size[1]).flat_map(row).collect::<Vec<_>>()
        });
        Self {
            lo,
            step,
            size,
            values: slabs.concat(),
        }
    }

    pub fn at(&self, p: Vec3) -> f32 {
        let q = (p - self.lo) / self.step;
        let last = Vec3::from_array(self.size.map(|n| n as f32 - 2.001));
        let inside = q.clamp(Vec3::ONE, last);
        let cell = inside.floor();
        let weights = (inside - cell).to_array().map(|f| {
            let (f2, f3) = (f * f, f * f * f);
            [
                -0.5 * f + f2 - 0.5 * f3,
                1.0 - 2.5 * f2 + 1.5 * f3,
                0.5 * f + 2.0 * f2 - 1.5 * f3,
                0.5 * f3 - 0.5 * f2,
            ]
        });
        let [x, y, z] = cell.to_array().map(|n| n as usize - 1);
        let mut sum = 0.0;
        for (k, wz) in weights[2].iter().enumerate() {
            for (j, wy) in weights[1].iter().enumerate() {
                let first = ((z + k) * self.size[1] + y + j) * self.size[0] + x;
                let row = &self.values[first..first + 4];
                let along: f32 = row.iter().zip(weights[0]).map(|(v, w)| v * w).sum();
                sum += along * wy * wz;
            }
        }
        // Beyond the grid it goes on growing.
        sum + (q - inside).length() * self.step
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Mesh {
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Light that is lost in the hollows of the body, up to one.
    pub shade: Vec<f32>,
    pub faces: Vec<[u32; 3]>,
}

impl Mesh {
    /// The other side of the body.
    pub fn mirrored(&self) -> Self {
        let turn = |p: &Vec3| Vec3::new(-p.x, p.y, p.z);
        Self {
            points: self.points.iter().map(turn).collect(),
            normals: self.normals.iter().map(turn).collect(),
            shade: self.shade.clone(),
            faces: self.faces.iter().map(|&[a, b, c]| [a, c, b]).collect(),
        }
    }

    pub fn join(&mut self, other: Mesh) {
        let base = self.points.len() as u32;
        self.points.extend(other.points);
        self.normals.extend(other.normals);
        self.shade.extend(other.shade);
        let faces = other.faces.into_iter();
        self.faces.extend(faces.map(|f| f.map(|i| i + base)));
    }
}

/// Meshes the zero level of a distance: one point in every cell that the
/// surface runs through, drawn onto it, and a face around every edge it cuts.
pub(super) fn mesh(field: &(impl Fn(Vec3) -> f32 + Sync), lo: Vec3, hi: Vec3, step: f32) -> Mesh {
    const BLOCK: usize = 8;
    let lo = lo - Vec3::splat(1.5 * step);
    let size = ((hi - lo) / step + Vec3::splat(2.5)).ceil();
    let [nx, ny, nz] = [size.x, size.y, size.z].map(|n| n.max(2.0) as usize);
    let at = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let point = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    // Small ones are not worth a thread.
    let hands = if nx * ny * nz > 60_000 { HANDS } else { 1 };
    let layers: Vec<usize> = (0..nz).step_by(BLOCK).collect();
    let slabs = share_out(&layers, hands, |&bz| {
        let mut slab = vec![0.0_f32; nx * ny * BLOCK.min(nz - bz)];
        let mut open: Vec<_> = (0..ny)
            .step_by(BLOCK)
            .flat_map(|y| (0..nx).step_by(BLOCK).map(move |x| (x, y, 0, BLOCK)))
            .collect();
        while let Some((x, y, z, n)) = open.pop() {
            if x >= nx || y >= ny || bz + z >= nz {
                continue;
            }
            // A cube far from the surface is known by its middle, the others
            // are split until they are single points.
            let half = 0.5 * (n - 1) as f32 * step;
            let middle = field(point(x, y, bz + z) + Vec3::splat(half));
            if n > 1 && middle.abs() < half * 3.0_f32.sqrt() * 1.35 + step {
                let m = n / 2;
                let part = |k: usize| (x + m * (k & 1), y + m * (k >> 1 & 1), z + m * (k >> 2), m);
                open.extend((0..8).map(part));
                continue;
            }
            for z in z..(z + n).min(nz - bz) {
                for y in y..(y + n).min(ny) {
                    slab[at(x, y, z)..=at((x + n).min(nx) - 1, y, z)].fill(middle);
                }
            }
        }
        slab
    });
    let values = slabs.concat();
    // Four looks into the corners of a cube tell the way out.
    let slope = |p: Vec3| {
        const CORNERS: [Vec3; 4] = [
            Vec3::new(1.0, -1.0, -1.0),
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(-1.0, 1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
        ];
        let looks = CORNERS.map(|k| k * field(p + k * (0.2 * step)));
        looks.iter().sum::<Vec3>().normalize_or(Vec3::Y)
    };
    // How much room there is in front of a point, near and far.
    let shade = |p: Vec3, out: Vec3| {
        let looks = [(4.0, 0.18), (10.0, 0.30), (20.0, 0.30), (34.0, 0.22)];
        // Blended forms measure a little short, which is not a shadow.
        let lost = looks.map(|(far, share)| {
            share * (1.0 - field(p + out * far) / (0.78 * far)).clamp(0.0, 1.0)
        });
        (1.9 * lost.iter().sum::<f32>()).min(1.0)
    };
    let mut out = Mesh::default();
    let mut cells = vec![u32::MAX; values.len()];
    let mut starts = Vec::new();
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let corner = |k: usize| (x + (k & 1), y + (k >> 1 & 1), z + (k >> 2 & 1));
                let value = |k: usize| {
                    let (x, y, z) = corner(k);
                    values[at(x, y, z)]
                };
                let inside = (0..8).filter(|&k| value(k) < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for a in 0..8_usize {
                    for axis in [1, 2, 4] {
                        let b = a | axis;
                        let (va, vb) = (value(a), value(b));
                        if b != a && (va < 0.0) != (vb < 0.0) {
                            let (pa, pb) = (corner(a), corner(b));
                            let t = va / (va - vb);
                            sum += point(pa.0, pa.1, pa.2).lerp(point(pb.0, pb.1, pb.2), t);
                            count += 1.0;
                        }
                    }
                }
                // The corners tell the way out well enough to settle on it.
                let way = (0..8_usize).map(|k| {
                    let side = |axis: usize| if k & axis > 0 { 1.0 } else { -1.0 };
                    value(k) * Vec3::new(side(1), side(2), side(4))
                });
                let way = way.sum::<Vec3>().normalize_or(Vec3::Y);
                cells[at(x, y, z)] = starts.len() as u32;
                starts.push((sum / count, way));
            }
        }
    }
    let places = share_out(&starts, hands, |&(mut p, way)| {
        for _ in 0..2 {
            p -= way * field(p).clamp(-0.5 * step, 0.5 * step);
        }
        let way = slope(p);
        (p, way, shade(p, way))
    });
    for (p, way, shade) in places {
        out.points.push(p);
        out.normals.push(way);
        out.shade.push(shade);
    }
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = values[at(x, y, z)];
                // The four cells around each edge that leaves this point.
                let edges = [
                    (
                        at(x + 1, y, z),
                        [(0, 1, 1), (0, 0, 1), (0, 0, 0), (0, 1, 0)],
                    ),
                    (
                        at(x, y + 1, z),
                        [(1, 0, 1), (1, 0, 0), (0, 0, 0), (0, 0, 1)],
                    ),
                    (
                        at(x, y, z + 1),
                        [(1, 1, 0), (0, 1, 0), (0, 0, 0), (1, 0, 0)],
                    ),
                ];
                for (end, around) in edges {
                    let there = values[end];
                    if (here < 0.0) == (there < 0.0) {
                        continue;
                    }
                    let corners = around.map(|(i, j, k)| cells[at(x - i, y - j, z - k)]);
                    if corners.contains(&u32::MAX) {
                        continue;
                    }
                    let [a, b, c, d] = corners;
                    let quad = if here < 0.0 {
                        [a, b, c, d]
                    } else {
                        [d, c, b, a]
                    };
                    let [p, q, r, s] = quad.map(|i| out.points[i as usize]);
                    // Along the shorter diagonal.
                    if p.distance_squared(r) <= q.distance_squared(s) {
                        out.faces.push([quad[0], quad[1], quad[2]]);
                        out.faces.push([quad[0], quad[2], quad[3]]);
                    } else {
                        out.faces.push([quad[1], quad[2], quad[3]]);
                        out.faces.push([quad[1], quad[3], quad[0]]);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// As many faces run along every edge one way as the other. Two sheets
    /// may share an edge where a body is thin.
    fn is_closed(mesh: &Mesh) -> bool {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for f in &mesh.faces {
            for k in 0..3 {
                *edges.entry((f[k], f[(k + 1) % 3])).or_default() += 1;
            }
        }
        edges
            .iter()
            .all(|(&(a, b), n)| edges.get(&(b, a)) == Some(n))
    }

    fn volume(mesh: &Mesh) -> f32 {
        let parts = mesh.faces.iter().map(|f| {
            let [a, b, c] = f.map(|i| mesh.points[i as usize]);
            a.dot(b.cross(c)) / 6.0
        });
        parts.sum()
    }

    #[test]
    fn a_body_is_closed_and_has_its_volume() {
        let mut egg = Solid::default();
        egg.add(
            0.0,
            Egg(
                Vec3::new(5.0, 40.0, -3.0),
                Vec3::new(20.0, 34.0, 14.0),
                Quat::from_rotation_z(0.4),
            ),
        );
        let mesh = egg.mesh(3.0);
        assert!(is_closed(&mesh));
        let whole = 4.0 / 3.0 * std::f32::consts::PI * 20.0 * 34.0 * 14.0;
        assert!(
            (volume(&mesh) / whole - 1.0).abs() < 0.03,
            "{}",
            volume(&mesh) / whole
        );
        for (p, n) in mesh.points.iter().zip(&mesh.normals) {
            assert!(egg.distance(*p).abs() < 0.1);
            assert!(egg.distance(*p + *n) > 0.5);
        }
    }

    #[test]
    fn a_sampled_field_answers_like_the_field_itself() {
        let middle = Vec3::new(4.0, -7.0, 11.0);
        let field = |p: Vec3| p.distance(middle) - 30.0;
        let (lo, hi) = (middle - Vec3::splat(45.0), middle + Vec3::splat(45.0));
        let sampled = Sampled::new(&field, lo, hi, 5.0);
        for i in 0..400 {
            let way =
                Quat::from_rotation_y(2.4 * i as f32) * Quat::from_rotation_z(0.37 * i as f32);
            let p = middle + way * Vec3::X * (16.0 + 28.0 * (i as f32 / 400.0));
            let off = sampled.at(p) - field(p);
            assert!(off.abs() < 0.12, "{p}: {off}");
        }
        // Outside of the grid it goes on growing with the way.
        let far = middle + Vec3::X * 150.0;
        assert!((sampled.at(far) - field(far)).abs() < 6.0);
    }

    #[test]
    fn forms_blend_and_leave_hollows() {
        let mut body = Solid::default();
        body.add(0.0, Rod([Vec3::ZERO, Vec3::Y * 80.0], [10.0, 6.0]))
            .add(8.0, Egg(Vec3::Y * 90.0, Vec3::splat(16.0), Quat::IDENTITY))
            .add(
                4.0,
                Blade(
                    [Vec3::X * 10.0, Vec3::X * 60.0],
                    [12.0, 12.0],
                    Vec3::Z * 3.0,
                ),
            )
            .add(
                4.0,
                Slab(
                    Vec3::NEG_Y * 20.0,
                    Vec3::new(20.0, 6.0, 14.0),
                    Quat::IDENTITY,
                    3.0,
                ),
            );
        let full = volume(&body.mesh(2.5));
        // The blade is three times as thin across as along.
        assert!(body.distance(Vec3::new(40.0, 11.0, 0.0)) < 0.0);
        assert!(body.distance(Vec3::new(40.0, 0.0, 5.0)) > 0.5);
        body.cut(
            2.0,
            Egg(Vec3::new(0.0, 92.0, 14.0), Vec3::splat(8.0), Quat::IDENTITY),
        );
        let mesh = body.mesh(2.5);
        assert!(is_closed(&mesh));
        assert!(volume(&mesh) < full - 700.0);
        assert!(body.distance(Vec3::new(0.0, 92.0, 12.0)) > 0.0);
    }
}
