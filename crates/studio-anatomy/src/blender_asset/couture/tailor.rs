//! The illustrated costume: a fitted coat with a caped collar and long tails,
//! wide cuffed sleeves, loafers with ribboned socks and a brimmed hat.
//! Measurements are millimetres on the canonical body.
use super::super::astra::{Dress, Fitting, Frame};
use super::super::atelier::{Garment, HAIR_TIES};
use super::super::hair::sculpted::TIE;
use super::super::{joined, smoothstep01, BoneRole, EvaluatedSculptedSubmesh, LimbState};
use super::sewing::{Cloth, Stitch};
use super::{CausalDeformParams, Dab, Tile, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Angle where the tails leave the coat, measured from the front.
const SEAM: f32 = 1.28;
const WAIST: f32 = 1040.0;
const SLEEVE_HEAD: f32 = 56.0;

fn table<const N: usize>(x: f32, points: &[(f32, [f32; N])]) -> [f32; N] {
    let i = points
        .windows(2)
        .position(|w| x <= w[1].0)
        .unwrap_or(points.len() - 2);
    let ((a, lo), (b, hi)) = (points[i], points[i + 1]);
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    std::array::from_fn(|k| lo[k] + (hi[k] - lo[k]) * t)
}

/// Pointed leaf along +Y from the origin, counter-clockwise.
fn leaf(length: f32, half: f32) -> Vec<Vec2> {
    let side = |s: f32| half * (PI * s.powf(0.82)).sin().max(0.0).powf(0.9);
    let right = (0..12).map(|i| i as f32 / 12.0);
    let left = (0..12).map(|i| 1.0 - i as f32 / 12.0);
    right
        .map(|s| Vec2::new(side(s), length * s))
        .chain(left.map(|s| Vec2::new(-side(s), length * s)))
        .collect()
}

fn circle(count: usize, radius: impl Fn(f32) -> f32) -> Vec<Vec2> {
    (0..count)
        .map(|i| TAU * i as f32 / count as f32)
        .map(|a| Vec2::from_angle(a) * radius(a))
        .collect()
}

/// Metal openwork leaf lying in the X and Y axes of the frame.
fn open_leaf(m: &mut Cloth, f: Frame, angle: f32, [from, length, half]: [f32; 3], r: f32) {
    let shape = leaf(length, half);
    let turn = Vec2::from_angle(angle);
    m.cord(shape.len(), f.z, r, Dab::Metal, |t| {
        let i = (t * shape.len() as f32).round() as usize % shape.len();
        let q = turn.rotate(shape[i] + Vec2::new(0.0, from));
        f.at(q.x, q.y, r)
    });
}

fn rosette(m: &mut Cloth, f: Frame, size: f32, stone: Dab) {
    let petals = circle(48, |a| size * (0.90 + 0.10 * (8.0 * a).cos()));
    m.plate(f, &petals, [4.0, 1.4, 0.6], Dab::MetalDark, |_| {
        Dab::Deep.uv()
    });
    m.cord(32, f.z, size * 0.085, Dab::Metal, |t| {
        let q = Vec2::from_angle(TAU * t) * size * 0.60;
        f.at(q.x, q.y, 4.6)
    });
    m.bead(
        f.at(0.0, 0.0, 4.6),
        f.axes(size * 0.34, size * 0.34, size * 0.24),
        stone,
    );
}

/// How much wider the sleeves get on a fuller or stronger arm.
fn puff(p: &CausalDeformParams) -> f32 {
    (1.0 + p.body_fat * 0.30 + p.arm_muscle * 0.17).clamp(0.88, 1.5)
}

/// Moves a point out of the upper sleeve that runs from the shoulder to the
/// elbow. Points near its axis leave it along `out`, the others straight up.
pub(in crate::blender_asset) fn over_sleeve(
    at: Vec3,
    [joint, elbow]: [Vec3; 2],
    radius: f32,
    out: Vec3,
) -> Vec3 {
    let axis = (elbow - joint).normalize_or(Vec3::NEG_Y);
    let along = (at - joint).dot(axis).clamp(0.0, 110.0);
    let q = at - joint - axis * along;
    let depth = q.length();
    if depth >= radius {
        return at;
    }
    let near = q.normalize_or(out);
    let aside = (out - axis * out.dot(axis)).normalize_or(near);
    let dir = aside.lerp(near, depth / radius).normalize_or(near);
    let b = q.dot(dir);
    at + dir * ((b * b + radius * radius - depth * depth).sqrt() - b)
}

fn coat(d: &Dress, arms: &[[Vec3; 2]], p: &CausalDeformParams) -> Cloth {
    let mut m = Cloth::default();
    let f = d.frame;
    let top = 1404.0;
    let hem = |a: f32| {
        let b = a.abs() / 1.55;
        802.0
            + 150.0 * (0.80 * smoothstep01(b) + 0.20 * b.min(1.0))
            + 15.0 * (-(a / 0.05).powi(2)).exp()
            + 64.0 * p.wardrobe.hem
    };
    let body = |a: f32, y: f32, lift: f32| {
        let k = ((1000.0 - y) / 200.0).clamp(0.0, 1.2);
        // The neckline tucks under the insert and the caped collar.
        let turn = (a + PI).rem_euclid(TAU) - PI;
        let tuck = smoothstep01((y - 1268.0) / 22.0)
            * (1.0 - smoothstep01((turn.abs() - 0.40) / 0.12))
                .max(smoothstep01((y - 1350.0) / 30.0));
        let ease = 3.0 - 4.5 * tuck + 9.0 * k * k + 2.0 * k * (9.0 * a).cos();
        d.surface(a, y, ease + lift)
    };
    m.shell(
        [128, 46],
        3.0,
        [false, false, false, true],
        |_, _| Dab::Lining.uv(),
        |u, v, lift| {
            let a = TAU * (u - 0.5);
            let y = top + (hem(a) - top) * v;
            Stitch {
                pos: body(a, y, lift),
                uv: Tile::Coat.uv(u, v),
                open: 1.0 - 0.30 * smoothstep01((y - 1285.0) / 60.0),
            }
        },
    );

    // Red insert and standing collar.
    m.sheet([24, 14], |u, v| {
        let a = 0.88 * (u - 0.5);
        Stitch::new(d.surface(a, 1394.0 - 110.0 * v, 3.6), Tile::Bib.uv(u, v))
    });
    // It stands around the neck on its own and only rests on the shoulders.
    let stand = |a: f32, y: f32, lift: f32| {
        let axis = |y: f32| f.at(0.0, (y - 907.0) * d.length, 0.0);
        let radius = |y: f32| d.surface(a, y, 0.0).distance(axis(y));
        let lean = 0.16 * (1448.0 - y) * a.sin().powi(2);
        let r = (radius(1428.0) + 4.0 + lean).max(radius(y) + 3.0);
        axis(y) + f.radial(a) * (r + lift)
    };
    m.shell(
        [96, 8],
        2.6,
        [false, false, true, false],
        |u, v| Tile::Collar.uv(u, 0.25 + 0.7 * v),
        |u, v, lift| {
            let a = TAU * (u - 0.5);
            // Straight edges part below the chin and meet at the clasp.
            let open = (1.0 - a.abs() / 0.78).max(0.0);
            let dip = 46.0 * open.powf(1.25);
            let low = 1378.0 + 6.0 * (-(a / 0.4).powi(2)).exp();
            let y = low + (1448.0 - dip - low) * (1.0 - v);
            Stitch::new(stand(a, y, lift), Tile::Collar.uv(u, v))
        },
    );

    // Knot that closes the collar.
    let knot = |a: f32| stand(a, 1391.0 + 2.0 * (a / 0.2).cos(), 4.0);
    m.cord(12, f.z, 1.7, Dab::Accent, |t| knot(0.42 * (t - 0.5)));
    for side in [-1.0, 1.0] {
        m.bead(knot(0.23 * side), f.axes(4.4, 4.4, 3.6), Dab::Accent);
    }

    // Caped collar. The front edges cross the chest and end in two points.
    let inner = [
        (0.00, [0.03, 1302.0]),
        (0.14, [0.23, 1354.0]),
        (0.24, [0.46, 1388.0]),
        (0.34, [0.86, 1412.0]),
        (0.50, [1.50, 1421.0]),
        (1.00, [PI, 1412.0]),
    ];
    let outer = [
        (0.00, [0.04, 1284.0]),
        (0.12, [0.30, 1262.0]),
        (0.24, [0.62, 1238.0]),
        (0.36, [1.00, 1290.0]),
        (0.50, [1.50, 1312.0]),
        (0.70, [2.15, 1290.0]),
        (1.00, [PI, 1258.0]),
    ];
    m.shell(
        [96, 14],
        3.6,
        [true; 4],
        |_, _| Dab::Deep.uv(),
        |u, v, lift| {
            let half = 1.0 - (2.0 * u - 1.0).abs();
            let [a0, y0] = table(half, &inner);
            let [a1, y1] = table(half, &outer);
            let a = a0 + (a1 - a0) * v;
            let a = if u > 0.5 { TAU - a } else { a };
            let extra = 9.0 + 5.0 * v + 3.0 * (PI * v).sin() + lift;
            let mut at = d.surface(a, y0 + (y1 - y0) * v, extra);
            // Drape over the sleeve heads.
            for &arm in arms {
                let radius = SLEEVE_HEAD * puff(p) + 5.0 + lift;
                let over = over_sleeve(at, arm, radius, f.radial(a));
                at = at.lerp(over, smoothstep01(v / 0.12));
            }
            Stitch::new(at, Tile::Cape.uv(u, v))
        },
    );

    // Leaf brooch where the cape closes.
    let pin = Frame {
        origin: d.surface(0.0, 1286.0, 19.0),
        ..f
    };
    for (angle, size) in [
        (0.0, [4.0, 21.0, 6.6]),
        (2.1, [4.0, 27.0, 7.6]),
        (-2.1, [4.0, 27.0, 7.6]),
        (PI, [4.0, 31.0, 7.8]),
    ] {
        open_leaf(&mut m, pin, angle, size, 2.2);
    }
    m.bead(
        pin.at(0.0, 0.0, 3.0),
        pin.axes(6.4, 6.4, 4.4),
        Dab::MetalLight,
    );
    m.bead(pin.at(0.0, 0.0, 6.4), pin.axes(3.6, 3.6, 2.6), Dab::Accent);

    // Knotted closures.
    for y in [1206.0, 1150.0] {
        for side in [-1.0, 1.0] {
            for (reach, rise) in [(33.0, 8.0), (20.0, 5.0)] {
                m.cord(24, f.z, 2.3, Dab::Deep, |t| {
                    let x = side * (3.0 + reach * (PI * t).sin());
                    let dy = rise * (TAU * t).sin();
                    d.surface(x / 105.0, y + dy, 5.0 + 1.4 * (PI * t).sin())
                });
            }
        }
        m.bead(
            d.surface(0.0, y, 8.0),
            f.axes(4.6, 4.6, 4.0),
            Dab::MetalDark,
        );
    }

    // Rosette at the waist with two pairs of straps and their tassels.
    let clasp = Frame {
        origin: d.surface(0.0, 1066.0, 8.0),
        ..f
    };
    for side in [-1.0, 1.0] {
        for (from, to, y, long) in [(0.07, 0.37, 868.0, true), (0.03, 0.17, 842.0, false)] {
            let at = |t: f32, x: f32, extra: f32| {
                let a = side * (from + (to - from) * t) + x;
                let y = 1060.0 + (y - 1060.0) * t;
                body(a, y, 4.0 + 3.0 * (PI * t).sin() + extra)
            };
            let half = if long { 0.062 } else { 0.050 };
            m.shell(
                [2, 18],
                1.6,
                [true; 4],
                |_, _| Dab::Deep.uv(),
                |u, v, lift| Stitch::new(at(v, (2.0 * u - 1.0) * half, lift), Tile::Strap.uv(u, v)),
            );
            let end = Frame {
                origin: at(1.0, 0.0, 1.0),
                ..f
            };
            m.bead(end.origin, f.axes(8.4, 5.4, 4.6), Dab::Metal);
            let knot = Frame {
                origin: end.at(0.0, -9.0, 1.0),
                ..f
            };
            m.tassel(knot, if long { 50.0 } else { 42.0 }, 10.5);
        }
    }
    rosette(&mut m, clasp, 21.0, Dab::Accent);
    m
}

pub(in crate::blender_asset) type Chain = [Vec3; 5];

/// Legs as tapered capsules, so the tails never pass through a stride.
struct Leg {
    from: Vec3,
    to: Vec3,
    radii: [f32; 2],
}

fn legs(model: &Fitting, f: Frame) -> (Vec<Leg>, f32) {
    use BoneRole::*;
    let mut out = Vec::new();
    let mut reach: f32 = 600.0;
    for roles in [[UpperLegL, LowerLegL, FootL], [UpperLegR, LowerLegR, FootR]] {
        let [Some(hip), Some(knee), Some(foot)] = roles.map(|r| model.anchor(r)) else {
            continue;
        };
        let [hip, knee, foot] = [hip, knee, foot].map(|j| f.local(j.origin));
        reach = hip.distance(knee) + knee.distance(foot);
        for (from, to, radii) in [(hip, knee, [84.0, 58.0]), (knee, foot, [58.0, 42.0])] {
            out.push(Leg { from, to, radii });
        }
    }
    (out, reach)
}

/// The hanging panel: across from the left front edge, down from the waist.
fn drape<'a>(
    model: &Fitting,
    d: &'a Dress,
    p: &CausalDeformParams,
) -> impl Fn(f32, f32, f32) -> Vec3 + 'a {
    let f = d.frame;
    let (legs, reach) = legs(model, f);
    let drop = reach * (0.60 - 0.16 * p.wardrobe.tails);
    let wide = 262.0 + 40.0 * p.wardrobe.flare;
    move |u: f32, v: f32, lift: f32| {
        let a = SEAM + u * (TAU - 2.0 * SEAM);
        let s = (PI * u).cos();
        let start = f.local(d.surface(a, WAIST, 6.0));
        let end = Vec3::new(
            wide * s,
            -drop + 34.0 * (PI * u).sin(),
            -30.0 - 150.0 * (1.0 - s * s),
        );
        let mut q = start.lerp(end, v);
        let out = Vec3::new(a.sin(), 0.0, a.cos())
            .lerp(Vec3::new(0.62 * s, 0.0, -0.78), v.sqrt())
            .normalize();
        q += out * (9.0 * v * (PI * u).sin().max(0.0).sqrt() * (TAU * 5.0 * u).cos());
        // Stay outside the hips, then outside both legs in any stride.
        let y = 907.0 + q.y / d.length;
        if y > 665.0 {
            let around = q.x.atan2(q.z);
            let hull = f.local(d.surface(around, y, 9.0));
            let need = Vec2::new(hull.x, hull.z).length();
            let have = Vec2::new(q.x, q.z).length().max(1.0);
            let hold = smoothstep01((y - 665.0) / 60.0);
            let k = 1.0 + ((need / have).max(1.0) - 1.0) * hold;
            (q.x, q.z) = (q.x * k, q.z * k);
        }
        for _ in 0..3 {
            for leg in &legs {
                let axis = leg.to - leg.from;
                let t = ((q - leg.from).dot(axis) / axis.length_squared()).clamp(0.0, 1.0);
                let gap = q.distance(leg.from + axis * t);
                let r = leg.radii[0] + (leg.radii[1] - leg.radii[0]) * t + 8.0;
                q += out * (r - gap).max(0.0);
            }
        }
        let q = q + out * lift;
        f.at(q.x, q.y, q.z)
    }
}

/// Lines from the waist to the hem that carry the tails in an exported rig.
pub(in crate::blender_asset) fn tail_chains(model: &Fitting, p: &CausalDeformParams) -> Vec<Chain> {
    let fit = |hip, neck| {
        let d = Dress::fit(model, hip, neck);
        let point = drape(model, &d, p);
        [0.0, 0.25, 0.5, 0.75, 1.0]
            .map(|u| [0.0, 0.25, 0.5, 0.75, 1.0].map(|v| point(u, v, -1.7) * model.scale))
            .to_vec()
    };
    model
        .anchor(BoneRole::Hips)
        .zip(model.anchor(BoneRole::Neck))
        .map(|(hip, neck)| fit(hip, neck))
        .unwrap_or_default()
}

fn tails(model: &Fitting, d: &Dress, p: &CausalDeformParams) -> Cloth {
    let mut m = Cloth::default();
    let f = d.frame;
    let point = drape(model, d, p);
    m.shell(
        [88, 36],
        3.4,
        [true; 4],
        |u, v| Tile::TailInner.uv(u, v),
        |u, v, lift| Stitch::new(point(u, v, lift), Tile::TailOuter.uv(u, v)),
    );
    for u in [0.0, 1.0] {
        m.cord(40, f.z, 2.1, Dab::Metal, |t| point(u, t, -1.7));
    }
    // Half belt across the small of the back.
    m.shell(
        [48, 2],
        2.0,
        [true; 4],
        |_, _| Dab::Deep.uv(),
        |u, v, lift| {
            let a = SEAM - 0.06 + u * (TAU - 2.0 * SEAM + 0.12);
            Stitch::new(
                d.surface(a, WAIST + 9.0 - 18.0 * v, 12.0 + lift),
                Tile::Strap.uv(v, u),
            )
        },
    );
    for side in [-1.0f32, 1.0] {
        let a = side * (SEAM - 0.05);
        let hook = Frame::new(d.surface(a, WAIST, 11.0), f.y, f.radial(a));
        rosette(&mut m, hook, 16.0, Dab::Metal);
        for (angle, size) in [(0.35, [12.0, 25.0, 5.6]), (PI - 0.35, [12.0, 31.0, 6.0])] {
            open_leaf(&mut m, hook, side * angle, size, 1.7);
        }

        // Square weight with a ring and a tassel on each front corner.
        let u = if side > 0.0 { 0.0 } else { 1.0 };
        let corner = point(u, 0.985, -1.7);
        let up = point(u, 0.90, -1.7) - corner;
        let across = point(u + side * 0.05, 0.985, -1.7) - corner;
        let front = up.cross(across) * side;
        let plate = Frame::new(corner + across.normalize() * 13.0, up, front);
        let square =
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| Vec2::new(x, y) * 25.0);
        let outline: Vec<_> = (0..16)
            .map(|i| square[i / 4].lerp(square[(i / 4 + 1) % 4], (i % 4) as f32 / 4.0))
            .collect();
        let face = |q: Vec2| Tile::Weight.uv(0.5 + q.x / 50.0, 0.5 - q.y / 50.0);
        for z in [1.0, -1.0] {
            let half = Frame {
                x: plate.x * z,
                z: plate.z * z,
                ..plate
            };
            m.plate(half, &outline, [6.5, 2.0, 0.0], Dab::MetalLight, face);
        }
        let ring = plate.at(0.0, -30.0, 0.0);
        m.cord(24, plate.z, 1.8, Dab::MetalLight, |t| {
            let (s, c) = (TAU * t).sin_cos();
            ring + (plate.x * s + plate.y * c) * 9.5
        });
        let knot = Frame::new(ring - f.y * 13.0, f.y, plate.z);
        m.tassel(knot, 66.0, 15.0);
    }
    m
}

fn sleeve([hand, elbow, arm]: [Frame; 3], right: bool, p: &CausalDeformParams) -> Cloth {
    let mut m = Cloth::default();
    let upper = arm.origin - elbow.origin;
    let lower = elbow.origin - hand.origin;
    let axis = |t: f32| {
        let origin = if t < 0.5 {
            arm.origin - upper * (t / 0.5)
        } else {
            elbow.origin - lower * ((t - 0.5) / 0.5)
        };
        let w = smoothstep01((t - 0.40) / 0.22);
        let up = upper.normalize().lerp(lower.normalize(), w);
        Frame::new(origin, up, arm.z.lerp(elbow.z, w))
    };
    let puff = puff(p);
    let outside = if right { -FRAC_PI_2 } else { FRAC_PI_2 };
    let shape = |u: f32, t: f32, lift: f32| {
        let f = axis(t);
        let a = outside + TAU * (u - 0.5);
        let [r] = table(
            t,
            &[
                (-0.10, [34.0]),
                (-0.05, [48.0]),
                (0.05, [SLEEVE_HEAD]),
                (0.30, [54.0]),
                (0.50, [55.0]),
                (0.72, [69.0]),
                (0.90, [84.0]),
                (1.14, [93.0]),
            ],
        );
        let open = smoothstep01((t - 0.45) / 0.5);
        let r = r * puff + 24.0 * p.wardrobe.flare * open;
        let fold = 2.6 * open * (5.0 * a + 5.0 * t).sin()
            + 2.2 * (-((t - 0.48) / 0.10).powi(2)).exp() * (22.0 * t + 2.0 * a).sin();
        // Wide cloth hangs from the arm, and is shallower than it is tall.
        let down = Vec3::NEG_Y - f.y * Vec3::NEG_Y.dot(f.y);
        let (s, c) = a.sin_cos();
        let depth = 1.0 - 0.16 * open;
        f.origin
            + (f.x * s + f.z * (c * depth)) * (r + fold + lift)
            + down * (0.45 * (r - 46.0).max(0.0) * open)
    };
    let end = 0.96;
    m.sheet([48, 46], |u, v| {
        let t = -0.10 + (end + 0.10) * v;
        Stitch {
            pos: shape(u, t, 0.0),
            uv: Tile::Sleeve.uv(u, t.max(0.0) / end),
            open: 1.0 - 0.22 * smoothstep01((0.10 - t) / 0.2),
        }
    });
    // Turned cuff: outer face, both rims and a deep lining.
    let (from, to) = (0.83, 1.13);
    m.sheet([48, 8], |u, v| {
        Stitch::new(
            shape(u, from + (to - from) * v, 9.0 + 2.5 * (PI * v).sin()),
            Tile::Cuff.uv(u, v),
        )
    });
    m.sheet([48, 1], |u, v| {
        Stitch::new(shape(u, from, -1.0 + 10.0 * v), Dab::Deep.uv())
    });
    m.sheet([48, 1], |u, v| {
        Stitch::new(shape(u, to, 9.0 - 9.0 * v), Dab::Deep.uv())
    });
    m.sheet([48, 8], |u, v| Stitch {
        pos: shape(1.0 - u, to - (to - 0.70) * v, -4.0 * v),
        uv: Dab::Lining.uv(),
        open: 0.85 - 0.35 * v,
    });
    // Two studs hold the turned cuff on the outer seam.
    for x in [-0.045, 0.045] {
        let at = shape(0.5 + x, from + 0.075, 11.5);
        let f = axis(from);
        let out = f.radial(outside);
        let stud = Frame::new(at, f.y, out);
        m.bead(at, stud.axes(4.6, 4.6, 2.8), Dab::Metal);
    }
    m
}

/// Way from the ankle to the underside of a shoe, clear of the stocking.
const GROUND: f32 = 74.5;

fn shoe(m: &mut Cloth, foot: Frame, toes: Frame, right: bool, p: &CausalDeformParams) {
    let size = (1.0 + p.foot_size * 0.38).clamp(0.70, 1.48);
    let f = Frame::new(foot.origin, foot.y, toes.origin - foot.origin);
    let bend = |s: Stitch| Stitch {
        pos: foot.flex(toes, size, s.pos),
        ..s
    };
    let inward = if right { -1.0 } else { 1.0 };
    let ring = |a: f32, [w, l, y, z]: [f32; 4]| {
        let (s, c) = a.sin_cos();
        let oval = |v: f32| v.signum() * v.abs().powf(0.74);
        // The outline follows the foot, longest at the big toe.
        let splay = inward * (4.0 + 4.0 * c);
        f.at(
            size * (w * oval(s) - splay),
            size * y,
            size * (z + l * oval(c)),
        )
    };
    let welt = [53.0, 126.0, -50.0, 70.0];
    let upper = |a: f32, s: f32| {
        let front = a.cos().max(0.0);
        let top = ring(a, [41.0, 56.0, -5.0 + 20.0 * front, 6.0]);
        let low = ring(a, welt);
        let flat = low.lerp(top, s.powf(1.70));
        let rise = f.y.dot(top - low) * (s.powf(0.74) - s.powf(1.70));
        flat + f.y * rise
    };
    m.sheet([56, 16], |u, v| {
        let a = TAU * (u - 0.5);
        bend(Stitch::new(
            upper(a, 1.0 - v),
            Tile::Shoe.uv(u, 1.0 - 0.80 * v),
        ))
    });
    m.sheet([56, 2], |u, v| {
        let a = TAU * (u - 0.5);
        let grow = 3.5 * smoothstep01(v * 2.0);
        let y = -50.0 - (GROUND - 50.0) * ((v - 0.5) * 2.0).max(0.0);
        bend(Stitch::new(
            ring(a, [53.0 + grow, 126.0 + grow, y, 70.0]),
            Tile::Shoe.uv(u, 0.19 - 0.17 * v),
        ))
    });
    // The underside in bands, so that it bends with the toes.
    m.sheet([56, 8], |u, v| {
        let a = TAU * (u - 0.5);
        let k = 1.0 - v;
        let at = ring(a, [56.5 * k, 129.5 * k, -GROUND, 70.0]);
        bend(Stitch::new(at, Dab::Deep.uv()))
    });
    m.sheet([56, 2], |u, v| {
        let a = TAU * (0.5 - u);
        let top = upper(a, 1.0);
        let inside = foot.origin + f.y * (-22.0 * size) + f.z * (6.0 * size);
        Stitch {
            pos: top.lerp(inside, 0.40 * v) - f.y * (3.0 * v),
            uv: Dab::Deep.uv(),
            open: 0.8 - 0.3 * v,
        }
    });
    // Metal bit across the tongue.
    let rise = upper(0.0, 0.80) - upper(0.0, 0.64);
    let mut bit = Frame::new(upper(0.0, 0.72), rise, f.y + f.z);
    bit.origin = bit.at(0.0, 0.0, 1.5);
    for angle in [FRAC_PI_2, -FRAC_PI_2] {
        open_leaf(m, bit, angle, [3.0, 17.0, 6.2], 1.8);
    }
    m.bead(
        bit.at(0.0, 0.0, 2.0),
        bit.axes(5.0, 6.0, 3.6),
        Dab::MetalLight,
    );
}

fn bow(m: &mut Cloth, f: Frame) {
    let flat = [2.4, 0.8, 1.6];
    for (angle, length, half) in [
        (FRAC_PI_2 + 0.22, 19.0, 7.0),
        (-FRAC_PI_2 - 0.22, 19.0, 7.0),
        (PI - 0.38, 25.0, 4.2),
        (PI + 0.38, 28.0, 4.2),
    ] {
        let turn = Vec2::from_angle(angle);
        let shape: Vec<_> = leaf(length, half)
            .into_iter()
            .map(|q| turn.rotate(q))
            .collect();
        m.plate(f, &shape, flat, Dab::Accent, |_| Dab::Accent.uv());
    }
    m.bead(f.at(0.0, 0.0, 2.4), f.axes(4.4, 5.2, 3.6), Dab::Accent);
}

/// Depth, width and height of the head against the sculpted one.
fn head_scale(p: &CausalDeformParams) -> [f32; 3] {
    let k = (1.0 + p.head_size * 0.28).clamp(0.72, 1.38);
    [
        k,
        k * (1.0 + p.head_width * 0.24),
        k * (1.0 + p.head_elongation * 0.22),
    ]
}

/// Folded band, clasp and two long ribbons at the back of the hat.
fn streamers(m: &mut Cloth, back: Frame, head: Frame, k: f32) {
    for side in [-1.0f32, 1.0] {
        // An open loop: out along the hat, around and back over itself.
        let loop_at = |t: f32| {
            let (s, c) = (PI * t).sin_cos();
            back.origin
                + back.x * (side * 58.0 * k * s.max(0.0).powf(0.85))
                + back.y * (k * (3.0 - 9.0 * s))
                + back.z * (k * (6.0 - 7.0 * c - 5.0 * s))
        };
        let wide = |t: f32| 6.0 + 6.0 * (PI * t).sin();
        m.band(
            20,
            |u, v| Tile::Ribbon.uv(u, 0.70 * v),
            1.4,
            |t| (loop_at(t), back.y * (-wide(t) * k)),
        );
        let start = back.at(side * 10.0 * k, -8.0 * k, 3.0 * k);
        let path = |t: f32| {
            start
                + (head.x * (side * (226.0 * t + 18.0 * (PI * t).sin()))
                    + head.y * (-168.0 * t + 26.0 * (PI * t).sin())
                    - head.z * (22.0 * (PI * t).sin() - 44.0 * t * t))
                    * k
        };
        m.band(
            22,
            |u, v| Tile::Ribbon.uv(u, v),
            1.6,
            |t| {
                let dir = (path((t + 0.03).min(1.0)) - path((t - 0.03).max(0.0))).normalize();
                // A slow twist shows the face of the ribbon from every side.
                let flat = head.z.cross(dir).normalize();
                let half = flat + dir.cross(flat) * (side * (0.75 - 0.9 * t));
                let grow = 0.60 + 0.40 * smoothstep01(t * 1.8);
                (path(t), half.normalize() * (-16.0 * grow * k))
            },
        );
    }
    // Three bevelled leaves hold the knot.
    for (angle, length, half) in [(0.0, 34.0, 9.0), (2.0, 29.0, 8.0), (-2.0, 29.0, 8.0)] {
        let turn = Vec2::from_angle(angle);
        let shape: Vec<_> = leaf(length * k, half * k)
            .into_iter()
            .map(|q| turn.rotate(q))
            .collect();
        let at = Frame {
            origin: back.at(0.0, 0.0, 9.0 * k),
            ..back
        };
        m.plate(at, &shape, [4.0, 1.6, 3.4], Dab::MetalLight, |_| {
            Dab::Metal.uv()
        });
    }
    m.bead(
        back.at(0.0, 0.0, 14.0 * k),
        back.axes(6.0 * k, 6.0 * k, 4.4 * k),
        Dab::MetalLight,
    );
}

fn hat(head: Frame, p: &CausalDeformParams) -> Cloth {
    let mut m = Cloth::default();
    let [k, width, height] = head_scale(p);
    // Worn low at the back, so the brim frames the forehead.
    let f = Frame::new(
        head.at(0.0, height * 126.0, 1.0 * k),
        head.y + head.x * 0.045 - head.z * 0.22,
        head.z,
    );
    let ring =
        |a: f32, rx: f32, rz: f32, y: f32| f.at(a.sin() * rx * width, y * height, a.cos() * rz * k);
    // The crown widens upwards, rolls over a soft edge and sinks at the back.
    let tall = |a: f32| 80.0 - 5.0 * (0.5 - 0.5 * a.cos());
    let roll = |v: f32| 10.0 * (1.0 - v.max(0.0) / 0.22).max(0.0).powi(2);
    let wall = |a: f32, v: f32, lift: f32| {
        let r = 108.0 + 13.0 * (1.0 - v).powf(0.8) - roll(v) + lift;
        ring(a, r, r * 1.10, tall(a) * (1.0 - v) - 0.25 * roll(v))
    };
    m.sheet([72, 14], |u, v| {
        let v = v * v * (1.6 - 0.6 * v);
        Stitch::new(wall(TAU * (u - 0.5), v, 0.0), Tile::HatSide.uv(u, v))
    });
    m.sheet([72, 6], |u, v| {
        let a = TAU * (u - 0.5);
        let r = 111.0 * v;
        let q = Vec2::new(a.sin(), a.cos()) * (0.5 * v);
        Stitch::new(
            ring(a, r, r * 1.10, tall(a * v) - 2.5 + 7.0 * (1.0 - v * v)),
            Tile::HatTop.uv(0.5 + q.x, 0.5 - q.y),
        )
    });
    // The brim slopes down like a bell, longest above the forehead.
    let brim = |a: f32, v: f32| {
        let (ahead, side) = (a.cos().max(0.0), a.sin().powi(2));
        let r = 106.0 + (28.0 + 9.0 * ahead) * v;
        let drop = v * (10.0 + 13.0 * side + 6.0 * (-a.cos()).max(0.0)) + 4.0 * v * v;
        ring(a, r, r * 1.10, 3.0 - drop)
    };
    m.shell(
        [80, 8],
        4.0,
        [false, false, false, true],
        |u, v| Tile::Brim.uv(u, 0.95 - 0.42 * v),
        |u, v, lift| {
            let a = TAU * (u - 0.5);
            Stitch::new(brim(a, v) + f.y * lift, Tile::Brim.uv(u, 0.47 * v))
        },
    );
    // Crest plate from the brim to above the crown.
    let foot = wall(0.0, 0.98, 5.0);
    let rise = wall(0.0, 0.30, 5.0) - foot;
    let size = Vec2::new(74.0, 100.0) * k;
    let crest = Frame::new(foot, rise, f.z);
    let outline = [(0.2, 1.0), (0.8, 1.0), (1.0, 0.27), (0.5, 0.0), (0.0, 0.27)]
        .map(|(x, y)| Vec2::new((x - 0.5) * size.x, (1.0 - y) * size.y));
    let outline: Vec<_> = (0..20)
        .map(|i| outline[i / 4].lerp(outline[(i / 4 + 1) % 5], (i % 4) as f32 / 4.0))
        .collect();
    m.plate(crest, &outline, [7.0, 2.2, 1.2], Dab::MetalLight, |q| {
        Tile::Crest.uv(0.5 + q.x / size.x, 1.0 - q.y / size.y)
    });
    let nape = Frame::new(wall(PI, 0.80, 2.0), f.y, f.radial(PI));
    streamers(&mut m, nape, head, k);

    // Flowering twig tucked behind the band on the left.
    let spot = |a: f32, v: f32, lift: f32| {
        let out = f.radial(a);
        Frame::new(wall(a, v, lift), f.y, out)
    };
    let twig = [
        wall(0.60, 0.88, 3.0),
        wall(0.82, 0.48, 9.0),
        wall(0.96, -0.05, 14.0),
        wall(1.02, -0.52, 24.0),
        wall(1.16, -0.90, 44.0),
    ];
    let along = |t: f32| {
        let x = t * 3.999;
        let i = x as usize;
        twig[i].lerp(twig[i + 1], x.fract())
    };
    m.cord(24, f.z, 1.7, Dab::Twig, along);
    m.cord(8, f.z, 1.3, Dab::Twig, |t| {
        along(0.70) + (f.y * 22.0 - f.z * 6.0 - f.x * 14.0) * t
    });
    for (a, v, lift, size) in [
        (0.80, 0.52, 11.0, 27.0),
        (1.16, 0.10, 16.0, 26.0),
        (1.10, 0.92, 14.0, 23.0),
        (0.58, 0.86, 9.0, 14.0),
    ] {
        let at = spot(a, v, lift);
        let tilt = Frame::new(at.origin, at.y + at.z * 0.2, at.z + f.y * 0.25 + f.z * 0.2);
        m.bloom(tilt, size, 0.24);
    }
    for (t, size) in [(0.98, 5.2), (0.82, 4.4)] {
        m.bud(
            Frame {
                origin: along(t),
                ..f
            },
            size,
        );
    }
    m.bud(
        Frame {
            origin: along(0.70) + f.y * 23.0 - f.z * 6.0 - f.x * 14.0,
            ..f
        },
        4.6,
    );
    let from = brim(1.16, 0.92);
    m.cord(8, f.z, 1.4, Dab::Tassel, |t| from - head.y * (26.0 * t));
    m.tassel(Frame::new(from - head.y * 30.0, head.y, head.z), 58.0, 12.0);
    m
}

/// Rings and ribbons at the ties of the sculpted hair.
pub(in crate::blender_asset) fn ties(
    model: &Fitting,
    p: &CausalDeformParams,
) -> Option<EvaluatedSculptedSubmesh> {
    if p.hair_style != CausalDeformParams::SCULPTED_HAIR {
        return None;
    }
    let head = model.anchor(BoneRole::Head)?;
    let mut m = Cloth::default();
    let [k, width, height] = head_scale(p);
    for side in [-1.0f32, 1.0] {
        let place =
            |x: f32, y: f32, z: f32| head.at(side * x * width, (95.0 + y) * height, (z - 2.0) * k);
        let tie = place(TIE.x, TIE.y, TIE.z);
        let dir = (place(TIE.x + 24.0, TIE.y - 52.0, TIE.z - 30.0) - tie).normalize();
        let hub = Frame::new(tie, dir, head.z);
        for (y, r, dab) in [
            (-5.0, 5.4, Dab::Deep),
            (4.0, 5.4, Dab::Deep),
            (-0.5, 3.0, Dab::Metal),
        ] {
            let around = if dab == Dab::Metal { 22.0 } else { 17.5 };
            m.cord(28, dir, r, dab, |t| {
                hub.origin + hub.y * y + hub.radial(TAU * t) * around
            });
        }
        // The hat brings its own ribbons.
        let ribbons = [
            (118.0, -128.0, -22.0, 13.0, 0.0),
            (86.0, -190.0, -40.0, 11.0, 0.6),
        ];
        let bare = !p.wears(Garment::Hat);
        for (x, y, z, wide, lag) in ribbons.into_iter().filter(|_| bare) {
            let start = tie + head.x * (side * 14.0) + head.z * (6.0 - 14.0 * lag);
            let path = |t: f32| {
                let sway = (PI * t).sin();
                start
                    + (head.x * (side * x * t)
                        + head.y * (y * t + 9.0 * sway)
                        + head.z * (z * t + 5.0 * (TAU * t).sin()))
                        * k
            };
            m.band(
                16,
                |u, v| Tile::Ribbon.uv(u, v),
                1.6,
                |t| {
                    let dir = (path((t + 0.03).min(1.0)) - path((t - 0.03).max(0.0))).normalize();
                    let half = head.z.cross(dir).normalize();
                    let grow = 0.62 + 0.38 * smoothstep01(t * 2.2);
                    (path(t), half * (-wide * grow * k))
                },
            );
        }
    }
    Some(m.finish(model.scale, HAIR_TIES))
}

/// Every piece fits the posed skin again, so the costume follows edited
/// proportions as well as the skeleton. Pieces do not depend on each other
/// and are cut side by side to keep live motion smooth.
pub(in crate::blender_asset) fn dress(
    model: &Fitting,
    p: &CausalDeformParams,
) -> Vec<EvaluatedSculptedSubmesh> {
    use BoneRole::*;
    use Garment::*;
    let trunk = model.anchor(Hips).zip(model.anchor(Neck));
    let body = trunk
        .filter(|_| p.wears(Jacket) || p.wears(Skirt))
        .map(|(hip, neck)| Dress::fit(model, hip, neck));
    let mut work: Vec<(Garment, Box<dyn FnOnce() -> Cloth + Send + '_>)> = Vec::new();
    let mut add = |g, cut| work.push((g, cut));
    if let Some(d) = &body {
        if p.wears(Jacket) {
            let at = |role| model.anchor(role).map(|f| f.origin);
            let arms = [(UpperArmL, LowerArmL), (UpperArmR, LowerArmR)];
            let arms: Vec<_> = arms
                .into_iter()
                .filter_map(|(a, b)| Some([at(a)?, at(b)?]))
                .collect();
            add(Jacket, Box::new(move || coat(d, &arms, p)));
        }
        if p.wears(Skirt) {
            add(Skirt, Box::new(move || tails(model, d, p)));
        }
    }
    if let (true, Some(head)) = (p.wears(Hat), model.anchor(Head)) {
        add(Hat, Box::new(move || hat(head, p)));
    }
    for side in 0..2 {
        let right = side == 1;
        let arm = [[HandL, LowerArmL, UpperArmL], [HandR, LowerArmR, UpperArmR]][side];
        let slot = [SleeveLeft, SleeveRight][side];
        if p.wears(slot) && p.limb_presence[side] == LimbState::Full {
            if let [Some(hand), Some(elbow), Some(arm)] = arm.map(|r| model.anchor(r)) {
                let joints = [hand, elbow, arm];
                add(slot, Box::new(move || sleeve(joints, right, p)));
            }
        }
        let leg = [[FootL, ToesL], [FootR, ToesR]][side];
        let slot = [BootLeft, BootRight][side];
        if p.wears(slot) && p.limb_presence[side + 2] == LimbState::Full {
            if let [Some(foot), Some(toes)] = leg.map(|r| model.anchor(r)) {
                let cut = move || {
                    let mut m = Cloth::default();
                    if let Some(hose) = model.asset.hose.as_ref().map(|h| &h[side]) {
                        let knot = m.hose(hose, model.posed, model.scale);
                        bow(&mut m, Frame::new(knot.pos, Vec3::Y, knot.normal));
                    }
                    shoe(&mut m, foot, toes, right, p);
                    m
                };
                add(slot, Box::new(cut));
            }
        }
    }
    std::thread::scope(|s| {
        let pieces: Vec<_> = work
            .into_iter()
            .map(|(g, cut)| s.spawn(move || cut().finish(model.scale, g.id())))
            .collect();
        pieces.into_iter().map(joined).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cape_leaves_a_sleeve_and_nothing_else() {
        let arm = [Vec3::new(150.0, 1350.0, 0.0), Vec3::new(210.0, 1120.0, 0.0)];
        let axis = (arm[1] - arm[0]).normalize();
        let gap = |p: Vec3| {
            let along = (p - arm[0]).dot(axis).clamp(0.0, 110.0);
            p.distance(arm[0] + axis * along)
        };
        for i in 0..200 {
            let spread = Vec3::new((i % 11) as f32 - 5.0, (i % 17) as f32 - 9.0, 0.0);
            let p = arm[0] + spread * 11.0 + Vec3::Z * ((i % 7) as f32 - 3.0) * 12.0;
            let q = over_sleeve(p, arm, 60.0, Vec3::X);
            assert!(q.is_finite());
            if gap(p) >= 60.0 {
                assert_eq!(p, q);
            } else {
                assert!(gap(q) > 59.0, "{p} stays inside at {}", gap(q));
            }
        }
        // A point on the axis goes out, one just below the surface barely moves.
        let deep = over_sleeve(arm[0] + axis * 50.0, arm, 60.0, Vec3::X);
        assert!(deep.x > arm[0].x + 50.0);
        let near = arm[0] + axis * 50.0 + Vec3::Z * 59.5;
        assert!(over_sleeve(near, arm, 60.0, Vec3::X).distance(near) < 1.5);
        assert!(over_sleeve(arm[0], [arm[0]; 2], 60.0, Vec3::X).is_finite());
    }
}
