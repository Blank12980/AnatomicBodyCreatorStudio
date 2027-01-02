//! Embroidery built from a few pen strokes. Every figure is drawn in a local
//! frame that is one unit wide, X away from the seam and Y towards the hem.
use super::canvas::{alpha, cubic, ellipse, mix, tone, Canvas, Ink};
use super::{Pattern, Vec2};
use std::f32::consts::{PI, TAU};

/// Placement of a figure on a tile. `flip` mirrors it across the seam.
#[derive(Clone, Copy)]
pub struct Place {
    pub origin: Vec2,
    pub size: f32,
    pub angle: f32,
    pub flip: bool,
}

impl Place {
    fn at(self, p: Vec2) -> Vec2 {
        let mut q = Vec2::from_angle(self.angle).rotate(p) * self.size;
        if self.flip {
            q.x = -q.x;
        }
        self.origin + q
    }
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// A stem that tightens into a volute, ending in a round bud.
///
/// `curl` holds the heading, the length and the turn rate at both ends.
pub fn scroll(c: &mut Canvas, at: Place, start: Vec2, curl: [f32; 4], width: f32, ink: Ink) {
    const N: usize = 56;
    let [heading, length, root, tip] = curl;
    let mut p = start;
    let mut angle = heading;
    let path: Vec<_> = (0..=N)
        .map(|i| {
            let t = i as f32 / N as f32;
            let body = (PI * t.powf(0.62)).sin().max(0.);
            let bud = (-((t - 0.985) / 0.045).powi(2)).exp();
            let r = width * (0.10 + 0.90 * body + 0.95 * bud) * 0.5;
            let out = (at.at(p), r * at.size);
            angle += TAU * (root + (tip - root) * t * t) / N as f32;
            p += Vec2::from_angle(angle) * (length / N as f32) * (1. - 0.72 * t);
            out
        })
        .collect();
    c.stroke(&path, ink);
}

pub fn leaf_path(at: Place, root: Vec2, tip: Vec2, width: f32, bend: f32) -> Vec<Vec2> {
    let axis = tip - root;
    let side = axis.perp();
    let mid = |k: f32, u: f32| root + axis * u + side * (bend + k * width);
    let mut out = Vec::with_capacity(52);
    for i in 0..=25 {
        let t = i as f32 / 25.;
        out.push(at.at(cubic(root, mid(0.62, 0.20), mid(0.74, 0.62), tip, t)));
    }
    for i in 1..25 {
        let t = 1. - i as f32 / 25.;
        out.push(at.at(cubic(root, mid(-0.55, 0.26), mid(-0.62, 0.70), tip, t)));
    }
    out
}

/// A leaf with a lighter blade inside a contrasting border.
fn leaf(c: &mut Canvas, at: Place, root: Vec2, tip: Vec2, shape: [f32; 2], inks: [Ink; 2]) {
    let [width, bend] = shape;
    let path = leaf_path(at, root, tip, width, bend);
    c.fill(&path, inks[1]);
    c.outline(&path, 0.012 * at.size, inks[0]);
    let axis = tip - root;
    let vein: Vec<_> = (0..=16)
        .map(|i| {
            let t = 0.12 + 0.70 * i as f32 / 16.;
            let arch = 4. * t * (1. - t) * bend * 0.72;
            let p = root + axis * t + axis.perp() * arch;
            (at.at(p), 0.010 * at.size * (1. - t))
        })
        .collect();
    c.stroke(&vein, inks[0]);
}

/// Tone-on-tone scrollwork for the front of a coat or a sleeve.
pub fn border(c: &mut Canvas, at: Place, pattern: Pattern, ink: Ink) {
    let soft = alpha(ink, 0.78);
    match pattern {
        Pattern::Scroll => {
            scroll(c, at, v(0.04, 1.02), [-1.32, 1.72, 0.05, 1.75], 0.082, ink);
            scroll(
                c,
                at,
                v(0.16, 0.92),
                [-0.55, 1.08, -0.02, -1.80],
                0.070,
                ink,
            );
            scroll(c, at, v(0.20, 0.66), [-0.42, 1.02, 0.10, 1.62], 0.064, soft);
            scroll(
                c,
                at,
                v(0.10, 0.50),
                [-1.90, 0.92, -0.06, -1.55],
                0.060,
                ink,
            );
            scroll(c, at, v(0.36, 0.98), [-0.10, 0.92, 0.18, 1.32], 0.050, soft);
            for (root, tip, w) in [
                (v(0.18, 0.60), v(0.60, 0.10), 0.15),
                (v(0.15, 0.62), v(0.36, 0.02), 0.13),
                (v(0.34, 0.84), v(0.84, 0.50), 0.12),
            ] {
                let path = leaf_path(at, root, tip, w, 0.10);
                c.outline(&path, 0.030 * at.size, ink);
            }
        }
        Pattern::Lotus => {
            for i in 0..5 {
                let a = -1.57 + (i as f32 - 2.) * 0.50;
                let r = 0.52 - 0.05 * (i as f32 - 2.).abs();
                let tip = v(0.44, 0.70) + Vec2::from_angle(a) * r;
                let path = leaf_path(at, v(0.44, 0.70), tip, 0.24, 0.);
                c.fill(&path, alpha(ink, 0.24));
                c.outline(&path, 0.024 * at.size, ink);
            }
            for (y, w, k) in [(0.78, 0.40, 1.), (0.87, 0.30, -1.), (0.95, 0.20, 1.)] {
                let wave: Vec<_> = (0..=32)
                    .map(|i| {
                        let t = i as f32 / 32. * 2. - 1.;
                        let p = v(0.44 + w * t, y + 0.020 * k * (t * TAU).sin());
                        (at.at(p), 0.013 * at.size * (1. - t * t).max(0.05))
                    })
                    .collect();
                c.stroke(&wave, soft);
            }
            scroll(c, at, v(0.44, 0.78), [0.10, 0.92, -0.12, -1.40], 0.050, ink);
            scroll(c, at, v(0.44, 0.78), [3.04, 0.84, 0.12, 1.40], 0.050, ink);
        }
        Pattern::Cloud => {
            for (x, y, s) in [(0.10, 0.94, 1.), (0.34, 0.66, 0.82), (0.12, 0.42, 0.66)] {
                let sub = |dx: f32, dy: f32| v(x + dx * s, y + dy * s);
                scroll(
                    c,
                    at,
                    sub(0., 0.),
                    [-0.35, 1.05 * s, 0.05, -1.75],
                    0.066 * s,
                    ink,
                );
                scroll(
                    c,
                    at,
                    sub(0.12, 0.03),
                    [-0.15, 1.20 * s, 0., 1.55],
                    0.066 * s,
                    ink,
                );
                scroll(
                    c,
                    at,
                    sub(0.05, 0.07),
                    [0.02, 1.32 * s, -0.02, -0.28],
                    0.046 * s,
                    soft,
                );
            }
        }
    }
}

/// Large colourful embroidery on the lining of the coat tails.
pub fn panel(c: &mut Canvas, at: Place, pattern: Pattern, inks: [Ink; 4]) {
    let [bright, accent, muted, edge] = inks;
    let dim = mix(muted, edge, 0.35);
    match pattern {
        Pattern::Scroll => {
            // A butterfly wing over red feathers and heavy grey volutes.
            scroll(c, at, v(0.18, 1.42), [-1.10, 2.10, 0.08, 1.70], 0.145, dim);
            scroll(
                c,
                at,
                v(0.52, 1.30),
                [-2.00, 1.85, -0.06, -1.62],
                0.135,
                muted,
            );
            scroll(c, at, v(0.70, 0.82), [-0.95, 1.50, 0.10, 1.70], 0.115, dim);
            leaf(
                c,
                at,
                v(0.30, 0.94),
                v(0.60, 1.62),
                [0.26, 0.22],
                [edge, accent],
            );
            leaf(
                c,
                at,
                v(0.26, 0.92),
                v(0.08, 1.50),
                [0.22, -0.18],
                [edge, accent],
            );
            leaf(
                c,
                at,
                v(0.34, 0.86),
                v(0.98, 0.42),
                [0.23, 0.18],
                [edge, accent],
            );
            leaf(
                c,
                at,
                v(0.34, 0.86),
                v(0.80, 0.16),
                [0.25, 0.16],
                [edge, bright],
            );
            leaf(
                c,
                at,
                v(0.31, 0.86),
                v(0.52, 0.02),
                [0.24, 0.12],
                [edge, bright],
            );
            leaf(
                c,
                at,
                v(0.28, 0.86),
                v(0.24, 0.12),
                [0.24, 0.06],
                [edge, bright],
            );
            scroll(
                c,
                at,
                v(0.30, 0.90),
                [0.30, 1.30, 0.16, 1.55],
                0.080,
                bright,
            );
            scroll(
                c,
                at,
                v(0.28, 0.94),
                [1.90, 1.10, -0.10, -1.55],
                0.070,
                bright,
            );
        }
        Pattern::Lotus => {
            scroll(
                c,
                at,
                v(0.44, 1.60),
                [-1.60, 1.60, 0.04, 1.20],
                0.085,
                muted,
            );
            scroll(c, at, v(0.44, 1.60), [-1.20, 1.50, 0.10, 1.65], 0.090, dim);
            for (k, ink) in [(1.18, accent), (0.86, bright)] {
                for i in 0..7 {
                    let i = [0, 6, 1, 5, 2, 4, 3][i];
                    let a = -PI * 0.5 + (i as f32 - 3.) * 0.46;
                    let r = k * (0.56 - 0.035 * (i as f32 - 3.).abs());
                    let root = v(0.46, 0.80);
                    leaf(
                        c,
                        at,
                        root,
                        root + Vec2::from_angle(a) * r,
                        [0.27, 0.],
                        [edge, ink],
                    );
                }
            }
            for (x, y, s) in [(0.18, 1.18, 0.30), (0.74, 1.34, 0.25)] {
                let pad: Vec<_> = (0..40)
                    .map(|i| {
                        let a = 0.42 + i as f32 / 39. * (TAU - 0.5);
                        at.at(v(x, y) + v(a.cos(), 0.46 * a.sin()) * s)
                    })
                    .chain([at.at(v(x, y))])
                    .collect();
                c.fill(&pad, muted);
                c.outline(&pad, 0.012 * at.size, edge);
            }
        }
        Pattern::Cloud => {
            for (x, y, s, ink) in [
                (0.10, 1.52, 1.25, dim),
                (0.42, 1.22, 1.10, muted),
                (0.08, 0.96, 1.00, accent),
                (0.40, 0.66, 0.90, bright),
                (0.14, 0.36, 0.70, muted),
            ] {
                let sub = |dx: f32, dy: f32| v(x + dx * s, y + dy * s);
                scroll(
                    c,
                    at,
                    sub(0., 0.),
                    [-0.35, 1.10 * s, 0.05, -1.75],
                    0.110 * s,
                    ink,
                );
                scroll(
                    c,
                    at,
                    sub(0.13, 0.04),
                    [-0.15, 1.28 * s, 0., 1.55],
                    0.105 * s,
                    ink,
                );
                scroll(
                    c,
                    at,
                    sub(0.05, 0.10),
                    [0.02, 1.42 * s, -0.02, -0.28],
                    0.070 * s,
                    ink,
                );
            }
            for (x, y, s) in [(0.78, 0.34, 0.12), (0.22, 0.10, 0.09), (0.84, 0.98, 0.10)] {
                let star: Vec<_> = (0..8)
                    .map(|i| {
                        let r = if i % 2 == 0 { s } else { 0.26 * s };
                        at.at(v(x, y) + Vec2::from_angle(i as f32 * PI / 4.) * r)
                    })
                    .collect();
                c.fill(&star, bright);
            }
        }
    }
}

/// The crest on the hat and on the hanging weights.
pub fn crest(c: &mut Canvas, at: Place, pattern: Pattern, ink: Ink, light: Ink) {
    let cut = |c: &mut Canvas, path: &[Vec2]| {
        let low: Vec<_> = path
            .iter()
            .map(|&p| p + v(-0.012, 0.022) * at.size)
            .collect();
        c.gild(&low, |_| light);
        c.fill(path, ink);
    };
    match pattern {
        Pattern::Scroll => {
            // A flame between two volutes.
            for flip in [false, true] {
                let at = Place { flip, ..at };
                scroll(c, at, v(0.02, 0.72), [-0.75, 1.36, 0.16, -2.70], 0.17, ink);
                cut(
                    c,
                    &leaf_path(at, v(0.20, -0.02), v(0.40, -0.72), 0.20, 0.24),
                );
            }
            cut(c, &leaf_path(at, v(0., 0.98), v(0.05, -1.16), 0.15, 0.10));
            c.gild(
                &leaf_path(at, v(0.01, 0.44), v(0.03, -0.36), 0.11, 0.08),
                |_| light,
            );
        }
        Pattern::Lotus => {
            for i in [0, 4, 1, 3, 2] {
                let a = -PI * 0.5 + (i as f32 - 2.) * 0.56;
                let r = 1.10 - 0.12 * (i as f32 - 2.).abs();
                let tip = v(0., 0.56) + Vec2::from_angle(a) * r;
                cut(c, &leaf_path(at, v(0., 0.56), tip, 0.28, 0.));
                let inner = v(0., 0.50) + Vec2::from_angle(a) * r * 0.62;
                c.gild(&leaf_path(at, v(0., 0.50), inner, 0.13, 0.), |_| light);
            }
        }
        Pattern::Cloud => {
            let moon: Vec<_> = (0..=30)
                .map(|i| 0.75 + i as f32 / 30. * 4.55)
                .map(|a| at.at(v(0.05, 0.04) + Vec2::from_angle(a) * 0.62))
                .chain(
                    (0..=30)
                        .rev()
                        .map(|i| 0.95 + i as f32 / 30. * 4.15)
                        .map(|a| at.at(v(0.22, 0.02) + Vec2::from_angle(a) * 0.46)),
                )
                .collect();
            cut(c, &moon);
            let star: Vec<_> = (0..8)
                .map(|i| {
                    let r = if i % 2 == 0 { 0.30 } else { 0.085 };
                    at.at(v(0.22, 0.02) + Vec2::from_angle(i as f32 * PI / 4.) * r)
                })
                .collect();
            cut(c, &star);
        }
    }
}

/// Folded cloth. Hard-edged wedges, narrow at both ends.
pub fn crease(c: &mut Canvas, from: Vec2, to: Vec2, width: f32, bend: f32, ink: Ink) {
    let at = Place {
        origin: Vec2::ZERO,
        size: 1.,
        angle: 0.,
        flip: false,
    };
    let k = width / from.distance(to).max(1.);
    c.fill(&leaf_path(at, from, to, k, bend), ink);
}

pub fn gem(c: &mut Canvas, center: Vec2, radius: Vec2, ink: Ink) {
    c.fill(&ellipse(center, radius), tone(ink, -0.45));
    c.gild(&ellipse(center, radius * 0.82), |p| {
        let t = (p - center) / radius;
        mix(tone(ink, 0.35), ink, 0.5 - 0.7 * t.y)
    });
    c.fill(
        &ellipse(center - radius * v(0.28, 0.36), radius * v(0.26, 0.20)),
        tone(ink, 0.82),
    );
}
