//! Headwear. A hat is built in the bind pose around the measured head and
//! follows it as a whole. The hair below it is pressed into the room it leaves.
use super::super::super::astra::{Fitting, Frame};
use super::super::super::hair::{Face, Skull};
use super::super::super::{BoneRole, CausalDeformParams, SculptedCharacterAsset};
use super::super::sewing::{Cloth, Stitch};
use super::paint::{Hue, Patch};
use super::pattern::{mix, step};
use super::sewn::Parts;
use super::{Headwear, Part, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use studio_math::{Mat3, Quat};

/// Samples of the lining around the axis, and down from it.
const COLS: usize = 24;
const ROWS: usize = 13;
const STEP: f32 = 10.0;
/// Degrees below the rim in which pressed hair becomes free again.
const FREE: f32 = 30.0;

/// The room inside a hat, in millimetres around the middle of the head.
pub(in crate::blender_asset) struct Crown {
    kind: Headwear,
    skull: Arc<Skull>,
    /// The Y axis runs through the top of the hat.
    f: Frame,
    /// Distance of the lining by the angle from the axis and around it.
    lining: Vec<[f32; COLS]>,
}

fn dome(x: f32) -> f32 {
    (1.0 - x * x).max(0.0).sqrt()
}

impl Crown {
    /// The hat a figure wears, if any.
    pub fn worn(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> Option<Self> {
        let kind = p.closet()?.hat;
        // Degrees to the back and to the right.
        let (back, side) = match kind {
            Headwear::None => return None,
            Headwear::Cap => (9.0, 0.0),
            Headwear::Beanie => (15.0, 0.0),
            Headwear::Beret => (12.0, 12.0),
            Headwear::Bucket => (7.0, 0.0),
        };
        let pad = match p.hair_style {
            0 => 2.5,
            CausalDeformParams::SCULPTED_HAIR => 13.0,
            _ => 8.0 + 5.0 * p.hair_design().volume,
        };
        let turn = Quat::from_rotation_z(f32::to_radians(side))
            * Quat::from_rotation_x(f32::to_radians(-back));
        let mut crown = Self {
            kind,
            skull: asset.skull(Face::of(p))?,
            f: Frame::new(Vec3::ZERO, turn * Vec3::Y, Vec3::Z),
            lining: Vec::new(),
        };
        crown.line(pad);
        Some(crown)
    }

    /// A direction by its angle around the axis and the degrees from it.
    fn ray(&self, a: f32, polar: f32) -> Vec3 {
        let (s, c) = polar.to_radians().sin_cos();
        self.f.y * c + self.f.radial(a) * s
    }

    /// Lower edge in degrees from the axis.
    fn rim(&self, a: f32) -> f32 {
        match self.kind {
            Headwear::None => 0.0,
            // An arch over the strap at the back.
            Headwear::Cap => {
                let back = (a.rem_euclid(TAU) - PI) / 0.46;
                84.0 - 17.0 * dome(back)
            }
            Headwear::Beanie => 86.0,
            Headwear::Beret => 72.0,
            Headwear::Bucket => 80.0,
        }
    }

    /// Lower edge of everything that holds the hair, straps included.
    fn hold(&self, a: f32) -> f32 {
        if self.kind == Headwear::Cap {
            84.0
        } else {
            self.rim(a)
        }
    }

    /// Stretches the lining over the head like the hull of its points.
    fn line(&mut self, pad: f32) {
        let rays = |rows: usize| {
            let grid = (0..rows).flat_map(|j| (0..COLS).map(move |i| (i, j)));
            grid.map(|(i, j)| self.ray(TAU * i as f32 / COLS as f32, STEP * j as f32))
                .collect::<Vec<_>>()
        };
        let low = (self.rim(0.5 * PI) / STEP).ceil() as usize + 1;
        let points: Vec<_> = rays(low).iter().map(|&d| self.skull.over(d, pad)).collect();
        let ways = rays(low + 1);
        let support: Vec<f32> = ways
            .iter()
            .map(|n| points.iter().map(|p| p.dot(*n)).fold(0.0, f32::max))
            .collect();
        let far = |d: Vec3| {
            let caps = ways.iter().zip(&support).filter_map(|(n, high)| {
                let dot = n.dot(d);
                (dot > 0.2).then(|| high / dot)
            });
            caps.fold(f32::INFINITY, f32::min)
        };
        let grid: Vec<_> = rays(ROWS).into_iter().map(far).collect();
        self.lining = grid
            .chunks_exact(COLS)
            .map(|row| std::array::from_fn(|i| row[i]))
            .collect();
    }

    /// Distance from the middle to the lining.
    fn room(&self, a: f32, polar: f32) -> f32 {
        // Catmull-Rom weights keep the light on the cloth even.
        let weights = |t: f32| {
            let (t2, t3) = (t * t, t * t * t);
            [
                0.5 * (2.0 * t2 - t3 - t),
                0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
                0.5 * (4.0 * t2 - 3.0 * t3 + t),
                0.5 * (t3 - t2),
            ]
        };
        let x = a.rem_euclid(TAU) / TAU * COLS as f32;
        let y = (polar / STEP).clamp(0.0, ROWS as f32 - 1.001);
        let (col, row) = (x as usize, y as usize);
        let across = weights(x.fract());
        let down = weights(y.fract());
        let mut sum = 0.0;
        for (j, w) in down.into_iter().enumerate() {
            // Beyond the top the rows go on along the opposite side.
            let (r, turn) = match (row + j).checked_sub(1) {
                Some(r) => (r.min(ROWS - 1), 0),
                None => (1, COLS / 2),
            };
            for (i, v) in across.into_iter().enumerate() {
                sum += w * v * self.lining[r][(col + i + COLS - 1 + turn) % COLS];
            }
        }
        sum
    }

    /// A point of the hat over its lining.
    fn over(&self, a: f32, polar: f32, lift: f32) -> Vec3 {
        self.ray(a, polar) * (self.room(a, polar) + lift)
    }

    /// Keeps a point of a free shape outside the lining.
    fn outside(&self, q: Vec3, lift: f32) -> Vec3 {
        let [a, polar, far] = self.angles(q);
        if polar > 100.0 || far < 1.0 {
            return q;
        }
        q * ((self.room(a, polar) + lift) / far).max(1.0)
    }

    /// Angle around the axis, degrees from it and distance.
    fn angles(&self, q: Vec3) -> [f32; 3] {
        let v = self.f.local(q);
        let far = v.length();
        let polar = (v.y / far.max(1e-3)).clamp(-1.0, 1.0).acos().to_degrees();
        [v.x.atan2(v.z), polar, far]
    }

    /// Presses a point of the hair into the hat. Locks keep their order, and
    /// come out from under the rim little by little. Metres in the bind pose.
    pub fn press(&self, p: Vec3) -> Vec3 {
        let q = (p - self.skull.centre) * 1000.0;
        let [a, polar, far] = self.angles(q);
        let rim = self.hold(a);
        if far < 1.0 || polar > rim + FREE {
            return p;
        }
        let skin = self.skull.over(q, 0.0).length();
        let high = far - skin;
        if high <= 0.0 {
            return p;
        }
        let room = (self.room(a, polar) - skin - 1.0).max(1.0);
        let low = room * (1.0 - (-high / room).exp());
        let free = step(polar, rim - 5.0, rim + FREE);
        self.skull.centre + q * ((skin + mix(low, high, free)) / far * 0.001)
    }

    fn sew(&self, m: &mut Cloth) {
        m.turned = Some(Hue::Hat.uv());
        match self.kind {
            Headwear::None => {}
            Headwear::Cap => self.cap(m),
            Headwear::Beanie => self.beanie(m),
            Headwear::Beret => self.beret(m),
            Headwear::Bucket => self.bucket(m),
        }
    }

    /// The part of a hat that follows the head. V runs down from the top.
    fn body(
        &self,
        m: &mut Cloth,
        thick: f32,
        end: impl Fn(f32) -> f32,
        lift: impl Fn(f32, f32) -> f32,
    ) {
        m.shell(
            [96, 18],
            thick,
            [false, false, false, true],
            |_, _| Hue::Dark.uv(),
            |u, v, inner| {
                let a = TAU * (u - 0.5);
                let polar = end(a) * v;
                let at = self.over(a, polar, lift(a, polar) + inner);
                Stitch::new(at, Patch::HatSide.uv(a.abs() / PI, 0.68 * v))
            },
        );
    }

    fn cap(&self, m: &mut Cloth) {
        let lift = |a: f32, polar: f32| {
            // A stiff front stands up, the back lies on the head.
            let front = step(a.cos(), -0.1, 0.85);
            let x = polar / 84.0;
            3.4 + 2.5 * (1.0 - x) + 9.0 * front * (PI * x.clamp(0.0, 1.0)).sin()
        };
        self.body(m, 1.8, |a| self.rim(a), lift);
        let f = self.f;
        m.bead(self.over(0.0, 0.0, 7.0), f.axes(7.0, 3.4, 7.0), Hue::Hat);
        // The peak grows out of the rim and bends down at its sides.
        let slope = 21.0_f32.to_radians();
        let ahead = f.z * slope.cos() - f.y * slope.sin();
        let peak = |u: f32, v: f32, up: f32| {
            let a = 1.18 * (2.0 * u - 1.0);
            let x = a / 1.18;
            let long = 74.0 * dome(x).powf(0.8);
            let root = self.over(a, 84.0, 2.4);
            let arch = 5.0 * (PI * 0.6 * v).sin() * dome(x) - 11.0 * x * x * v;
            root + ahead * (long * v) + f.y * (arch + up)
        };
        m.shell(
            [36, 7],
            3.4,
            [false, false, false, true],
            |u, v| Patch::HatTop.uv((2.0 * u - 1.0).abs(), 0.5 + 0.5 * v),
            |u, v, up| {
                Stitch::new(
                    peak(u, v, up),
                    Patch::HatTop.uv((2.0 * u - 1.0).abs(), 0.5 * v),
                )
            },
        );
        // Strap across the arch at the back.
        m.shell(
            [14, 2],
            2.0,
            [true, true, true, true],
            |_, _| Hue::Hat.uv(),
            |u, v, inner| {
                let a = PI + 1.04 * (u - 0.5);
                Stitch::new(self.over(a, mix(75.5, 84.0, v), 3.2 + inner), Hue::Hat.uv())
            },
        );
        let at = self.over(PI + 0.12, 79.7, 4.4);
        let side = Frame::new(at, f.y, f.radial(PI));
        m.cord(16, side.z, 1.2, Hue::Silver, |t| {
            let (s, c) = (TAU * t).sin_cos();
            let square = |v: f32| v.signum() * v.abs().powf(0.4);
            side.at(6.0 * square(s), 7.6 * square(c), 0.4)
        });
    }

    fn beanie(&self, m: &mut Cloth) {
        let lift = |a: f32, polar: f32| {
            // Loose at the top, gathered into its middle.
            let loose = 15.0 * step(polar, 62.0, 6.0);
            let gather = step(polar, 5.0, 14.0) * step(polar, 40.0, 14.0);
            4.4 + loose + 1.5 * gather * (14.0 * a).cos()
        };
        self.body(m, 2.6, |a| self.rim(a) - 8.0, lift);
        // The turned up edge.
        m.shell(
            [96, 8],
            4.0,
            [false, false, true, true],
            |_, _| Hue::Hat.uv(),
            |u, v, inner| {
                let a = TAU * (u - 0.5);
                let polar = self.rim(a) + mix(-25.0, 0.0, v);
                let round = 2.6 * (PI * v).sin().max(0.0).sqrt();
                let uv = Patch::HatSide.uv(a.abs() / PI, 0.72 + 0.28 * v);
                Stitch::new(self.over(a, polar, 7.4 + round + inner), uv)
            },
        );
    }

    fn beret(&self, m: &mut Cloth) {
        let f = self.f;
        let rim = 72.0_f32;
        // Radius and height over the middle, from the top down to the band.
        let high = self.room(0.0, 0.0);
        let wide = 0.25
            * (0..4)
                .map(|k| self.room(0.5 * PI * k as f32, rim))
                .sum::<f32>();
        let path = |a: f32, v: f32| {
            let r = 1.17 * wide;
            let edge = self.over(a, rim - 4.0, 3.6);
            let (er, eh) = ((edge - f.y * edge.dot(f.y)).length(), edge.dot(f.y));
            let points = [
                [0.0, high + 5.0],
                [0.48 * r, high + 6.0],
                [0.82 * r, high - 2.0],
                [r, high - 19.0],
                [1.01 * r, high - 34.0],
                [0.93 * r, high - 48.0],
                [er, eh],
            ];
            let x = v * (points.len() - 1) as f32;
            let i = (x as usize).min(points.len() - 2);
            let t = x - i as f32;
            let at = |k: usize| points[k.min(points.len() - 1)];
            let (p0, p1, p2, p3) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
            let [r, h] = std::array::from_fn(|k| {
                let (a, b) = (0.5 * (p2[k] - p0[k]), 0.5 * (p3[k] - p1[k]));
                let (t2, t3) = (t * t, t * t * t);
                p1[k] * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + p2[k] * (3.0 * t2 - 2.0 * t3)
                    + a * (t3 - 2.0 * t2 + t)
                    + b * (t3 - t2)
            });
            // The soft body slides to the lower side.
            let free = step(v, 1.0, 0.66);
            let fold = 1.0 + 0.014 * (5.0 * a + 0.7).sin() * free * step(v, 0.1, 0.5);
            let tilt = 0.10 * r * a.sin();
            let slide = (f.y * tilt - f.x * 13.0 - f.z * 7.0) * free;
            self.outside(f.radial(a) * (r.max(0.0) * fold) + f.y * h + slide, 4.0)
        };
        m.sheet([84, 26], |u, v| {
            let a = TAU * (u - 0.5);
            Stitch::new(path(a, v), Patch::HatSide.uv(a.abs() / PI, 0.68 * v))
        });
        m.shell(
            [84, 3],
            3.0,
            [false, false, true, true],
            |_, _| Hue::Dark.uv(),
            |u, v, inner| {
                let a = TAU * (u - 0.5);
                let uv = Patch::HatSide.uv(a.abs() / PI, 0.74 + 0.24 * v);
                let round = 0.8 * (PI * v).sin();
                Stitch::new(
                    self.over(a, rim + mix(-7.0, 1.5, v), 3.6 + round + inner),
                    uv,
                )
            },
        );
        let top = path(0.0, 0.0);
        m.cord(6, f.z, 1.7, Hue::Hat, |t| {
            top + f.y * (11.0 * t - 1.0) + f.x * (3.0 * t * t)
        });
    }

    fn bucket(&self, m: &mut Cloth) {
        let f = self.f;
        let rim = 80.0;
        let high = self.room(0.0, 0.0) + 4.0;
        let edge = |a: f32| {
            let q = self.over(a, rim, 3.4);
            [(q - f.y * q.dot(f.y)).length(), q.dot(f.y)]
        };
        // A flat top, a round seam and a wall that opens downwards.
        let wall = |a: f32, v: f32, inner: f32| {
            let [r, low] = edge(a);
            let (s, c) = (0.5 * PI * v).sin_cos();
            let (x, y) = (s.max(0.0).powf(0.60), c.max(0.0).powf(0.52));
            let at = f.radial(a) * (r * x * mix(1.0, 0.86, y)) + f.y * mix(low, high, y);
            let at = self.outside(at, 3.2);
            at + at.normalize_or(f.y) * inner
        };
        m.shell(
            [84, 24],
            2.0,
            [false, false, false, false],
            |_, _| Hue::Dark.uv(),
            |u, v, inner| {
                let a = TAU * (u - 0.5);
                Stitch::new(wall(a, v, inner), Patch::HatSide.uv(a.abs() / PI, 0.68 * v))
            },
        );
        m.shell(
            [84, 7],
            2.4,
            [false, false, false, true],
            |u, v| Patch::HatTop.uv((2.0 * u - 1.0).abs(), 0.5 + 0.5 * v),
            |u, v, up| {
                let a = TAU * (u - 0.5);
                let [r, low] = edge(a);
                let wave = 2.6 * (3.0 * a + 0.8).sin() * v * v;
                let out = f.radial(a) * (r - 1.0 + 47.0 * v);
                let drop = 25.0 * v + 7.0 * v * v + wave;
                Stitch::new(
                    out + f.y * (low - drop + up),
                    Patch::HatTop.uv((2.0 * u - 1.0).abs(), 0.5 * v),
                )
            },
        );
    }
}

/// Puts the hat on the head of the posed figure.
pub(super) fn wear(model: &Fitting, p: &CausalDeformParams) -> Parts {
    let head = model
        .asset
        .bones
        .iter()
        .position(|b| b.role == BoneRole::Head);
    let (Some(crown), Some(head)) = (Crown::worn(model.asset, p), head) else {
        return Parts::new();
    };
    let mut m = Cloth::default();
    crown.sew(&mut m);
    let to_head = model.mats[head];
    let slant = Mat3::from_mat4(to_head).inverse().transpose();
    for v in &mut m.vertices {
        let rest = crown.skull.centre + v.pos * 0.001;
        v.pos = to_head.transform_point3(rest) / model.scale;
        v.normal = (slant * v.normal).normalize_or(Vec3::Y);
    }
    Parts::from([(Part::Hat, m)])
}
