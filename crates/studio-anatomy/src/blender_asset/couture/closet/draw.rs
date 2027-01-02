//! Drawings on the clothes: knitting, seams, folds, pockets and prints. They
//! are placed by the measures of the pattern sheet, so they keep their size
//! when a garment gets longer.
use super::super::canvas::{alpha, blob, ellipse, mix, tone, Canvas, Ink};
use super::super::ornament::{leaf_path, Place};
use super::paint::{Hue, Patch, Wardrobe};
use super::pattern::{mix as lerp, step, LegCut, TopCut, COLLAR};
use super::skirt::{self, PLEATS};
use super::{Bottom, Dye, Headwear, Print, Shoes, Socks, Top, Vec2};
use std::f32::consts::{PI, TAU};

/// Shade below an edge of cloth, multiplied with its colour.
const SHADE: Ink = [0.76, 0.73, 0.83, 0.58];
/// Shade of a fold, soft at its sides and deeper in the middle: the widths of
/// three layers against the fold and their inks.
const FOLD: [(f32, Ink); 3] = [
    (1.9, [0.80, 0.77, 0.87, 0.20]),
    (1.2, [0.77, 0.74, 0.85, 0.22]),
    (0.55, [0.74, 0.70, 0.82, 0.28]),
];
/// Around half a chest, in millimetres.
const CHEST: f32 = 450.0;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn luma([r, g, b, _]: Ink) -> f32 {
    0.3 * r + 0.6 * g + 0.1 * b
}

/// The same cloth in shade.
fn shade([r, g, b, a]: Ink) -> Ink {
    [0.70 * r, 0.66 * g, 0.78 * b, a]
}

/// Thread that shows on a cloth.
fn thread(cloth: Ink) -> Ink {
    if luma(cloth) > 0.40 {
        tone(cloth, -0.36)
    } else {
        tone(cloth, 0.34)
    }
}

/// One between two places, with edges `soft` wide.
fn band(x: f32, from: f32, to: f32, soft: f32) -> f32 {
    step(x, from - soft, from + soft) * step(x, to + soft, to - soft)
}

/// One on evenly spaced lines, `half` wide to either side.
fn lines(x: f32, period: f32, half: f32) -> f32 {
    let away = (x - (x / period).round() * period).abs();
    step(away, half + 0.8, half - 0.8)
}

fn fold(c: &mut Canvas, from: Vec2, to: Vec2, width: f32, bend: f32) {
    let at = Place {
        origin: Vec2::ZERO,
        size: 1.0,
        angle: 0.0,
        flip: false,
    };
    let wide = width / from.distance(to).max(1.0);
    for (share, ink) in FOLD {
        c.shadow(&leaf_path(at, from, to, wide * share, bend), ink);
    }
}

/// A dashed seam along a path.
fn stitches(c: &mut Canvas, path: &[Vec2], ink: Ink) {
    const LONG: f32 = 9.0;
    const NEXT: f32 = 14.5;
    let mut dashes = Vec::new();
    let mut phase = 0.0;
    for ends in path.windows(2) {
        let (a, b) = (ends[0], ends[1]);
        let far = a.distance(b);
        let mut at = 0.0;
        while at < far {
            let end = if phase < LONG { LONG } else { NEXT };
            let to = (at + (end - phase).max(0.05)).min(far);
            if phase < LONG {
                dashes.push([(a.lerp(b, at / far), 1.15), (a.lerp(b, to / far), 1.15)]);
            }
            phase += to - at;
            if phase > NEXT - 0.02 {
                phase = 0.0;
            }
            at = to;
        }
    }
    c.strokes(dashes.iter().map(|d| d.as_slice()), ink);
}

/// Two rows of stitches side by side.
fn twin(c: &mut Canvas, path: &[Vec2], ink: Ink, apart: f32) {
    stitches(c, path, ink);
    let next = |i: usize| {
        let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(path.len() - 1)]);
        path[i] + (b - a).normalize_or_zero().perp() * apart
    };
    let second: Vec<_> = (0..path.len()).map(next).collect();
    stitches(c, &second, ink);
}

fn curve(a: Vec2, b: Vec2, d: Vec2) -> Vec<Vec2> {
    (0..=14)
        .map(|i| {
            let t = i as f32 / 14.0;
            a.lerp(b, t).lerp(b.lerp(d, t), t)
        })
        .collect()
}

fn star(at: Vec2, size: Vec2) -> Vec<Vec2> {
    (0..10)
        .map(|i| {
            let r = if i % 2 == 0 { 1.0 } else { 0.47 };
            at + Vec2::from_angle(PI * i as f32 / 5.0 - 0.5 * PI) * size * r
        })
        .collect()
}

/// Shade of knitted cloth at a place given in stitches.
fn knit(q: Vec2) -> f32 {
    let x = q.x.fract().abs() - 0.5;
    let y = (q.y + 1.15 * x.abs()).rem_euclid(1.0);
    let gap = step(x.abs(), 0.40, 0.5).max(step(x.abs(), 0.09, 0.0) * 0.6);
    1.0 - 0.15 * band(y, 0.02, 0.24, 0.06).max(gap)
}

/// Shade of a cable around `x = 0`, both in millimetres. None beside it.
fn cable(x: f32, y: f32) -> Option<f32> {
    const HALF: f32 = 5.4;
    const SWING: f32 = 5.6;
    if x.abs() > SWING + HALF + 3.5 {
        return None;
    }
    let turn = TAU * y / 47.0;
    let strand = |side: f32| {
        let away = (x - side * SWING * turn.sin()) / HALF;
        (1.0 - away * away).max(0.0)
    };
    let (a, b) = (strand(1.0), strand(-1.0));
    let (over, under) = if turn.cos() > 0.0 { (a, b) } else { (b, a) };
    let high = if over > 0.0 { over } else { 0.8 * under };
    Some(0.62 + 0.46 * high.powf(0.55))
}

impl Wardrobe<'_> {
    pub fn draw(&self, patch: Patch, c: &mut Canvas) {
        match patch {
            Patch::TopBody => self.top_body(c),
            Patch::TopSleeve => self.top_sleeve(c),
            Patch::Rib => self.rib(c),
            Patch::Hood => self.hood(c),
            Patch::Pocket => self.pocket(c),
            Patch::Sock => self.sock(c),
            Patch::LegFront => self.leg(c, true),
            Patch::LegBack => self.leg(c, false),
            Patch::Skirt => self.skirt(c),
            Patch::Shoe => self.shoe(c),
            Patch::Sole => self.sole(c),
            Patch::HatSide => self.hat_side(c),
            Patch::HatTop => self.hat_brim(c),
            Patch::Waist => self.waist(c),
            Patch::Flat => self.swatches(c),
        }
    }

    /// Woven checks at a place given in repeats of the pattern. `soft` is the
    /// width of an edge.
    fn plaid(&self, base: Ink, q: Vec2, soft: Vec2) -> Ink {
        let [x, y] = [v(q.x, soft.x), v(q.y, soft.y)].map(|q| (q.x.rem_euclid(1.0), q.y));
        let bar = |(x, soft): (f32, f32)| band(x, 0.10, 0.46, soft);
        let thin = |(x, soft): (f32, f32), at: f32| band(x, at, at + 0.028, soft);
        let ink = mix(base, shade(base), 0.42 * (bar(x) + bar(y)));
        let bright = thin(x, 0.265).max(thin(y, 0.265));
        let ink = mix(ink, tone(self.ink(Dye::Trim), 0.35), 0.55 * bright);
        let line = thin(x, 0.74).max(thin(y, 0.74));
        mix(ink, self.ink(Dye::Trim), 0.85 * line)
    }

    /// The face of a cat. `size` is half of its width and height.
    fn emblem(&self, c: &mut Canvas, at: Vec2, size: Vec2, cloth: Ink) {
        let ink = self.ink(Dye::Trim);
        let p = |x: f32, y: f32| at + v(x, y) * size;
        for side in [-1.0, 1.0] {
            let ear = blob(
                p(0.94 * side, 0.10),
                &[
                    (
                        p(0.98 * side, -0.40),
                        p(0.94 * side, -0.80),
                        p(0.80 * side, -1.0),
                    ),
                    (
                        p(0.62 * side, -0.94),
                        p(0.36 * side, -0.74),
                        p(0.16 * side, -0.50),
                    ),
                ],
            );
            c.fill(&ear, ink);
        }
        c.fill(&ellipse(p(0.0, 0.18), size * v(1.0, 0.78)), ink);
        for side in [-1.0, 1.0] {
            c.fill(&ellipse(p(0.40 * side, 0.08), size * v(0.13, 0.19)), cloth);
            for (from, to) in [((0.62, 0.38), (1.22, 0.28)), ((0.62, 0.52), (1.20, 0.58))] {
                let ends = [p(from.0 * side, from.1), p(to.0 * side, to.1)];
                c.line(&ends, 0.055 * size.x, mix(cloth, ink, 0.35));
            }
        }
        c.fill(&ellipse(p(0.0, 0.36), size * v(0.10, 0.07)), cloth);
        let mouth = curve(p(0.0, 0.42), p(0.04, 0.60), p(0.24, 0.54));
        c.line(&mouth, 0.05 * size.x, cloth);
        let mouth = curve(p(0.0, 0.42), p(-0.04, 0.60), p(-0.24, 0.54));
        c.line(&mouth, 0.05 * size.x, cloth);
    }

    fn top_body(&self, c: &mut Canvas) {
        let Some(cut) = TopCut::new(self.0) else {
            return;
        };
        let cloth = self.ink(Dye::Top);
        let print = self.0.prints[0];
        let size = c.size;
        // Pixels for a millimetre around the body and down.
        let s = v(size.x / CHEST, size.y / (COLLAR - cut.edge()));
        let at = |x: f32, level: f32| v(x * s.x, (COLLAR - level) * s.y);
        self.print(c, print, cloth, s, 1.0);
        if print == Print::Emblem {
            // An open front carries it on the chest.
            let (x, r) = if cut.kind == Top::Cardigan {
                (88.0, 19.0)
            } else {
                (0.0, 44.0)
            };
            self.emblem(c, at(x, 1212.0), s * v(r, r), cloth);
        }
        let knitted = matches!(cut.kind, Top::Sweater | Top::Cardigan);
        if knitted {
            let cables: &[f32] = if cut.kind == Top::Sweater && print != Print::Emblem {
                &[34.0, 112.0, 338.0, 416.0]
            } else {
                &[]
            };
            c.wash(|p, ink| {
                let q = p * size / s;
                let woven = cables.iter().find_map(|x| cable(q.x - x, q.y));
                let k = woven.unwrap_or_else(|| knit(q / v(6.4, 5.6)));
                [
                    ink[0] * k,
                    ink[1] * (k - 0.01),
                    ink[2] * (0.9 * k + 0.1),
                    1.0,
                ]
            });
        }
        let low = cut.edge() + 12.0;
        for [x0, y0, x1, y1, wide, bend] in [
            [205.0, 1252.0, 118.0, 1196.0, 11.0, 0.10],
            [212.0, 1218.0, 150.0, 1160.0, 8.0, -0.08],
            [222.0, 1088.0, 138.0, 1068.0, 9.0, 0.10],
            [224.0, 1054.0, 112.0, 1018.0, 12.0, 0.08],
            [222.0, 1012.0, 146.0, 984.0, 9.0, -0.08],
            [92.0, 1006.0, 62.0, 926.0, 8.0, 0.06],
            [246.0, 1246.0, 332.0, 1188.0, 10.0, -0.10],
            [238.0, 1084.0, 330.0, 1064.0, 9.0, 0.10],
            [236.0, 1048.0, 356.0, 1010.0, 12.0, -0.10],
            [300.0, 1000.0, 336.0, 918.0, 9.0, 0.06],
            [404.0, 1296.0, 392.0, 1196.0, 7.0, 0.04],
        ] {
            if y1 > low {
                fold(c, at(x0, y0), at(x1, y1), wide * s.x, bend);
            }
        }
        // Cloth gathers over a ribbed hem and over a waistband.
        let gather = if cut.tucked { 1012.0 } else { cut.edge() };
        if cut.tucked || cut.ribbed() {
            for k in 0..14 {
                let x = 18.0 + 30.0 * k as f32;
                let (turn, long) = ((k * 7 % 5) as f32 - 2.0, 34.0 + (k * 5 % 7) as f32 * 7.0);
                fold(
                    c,
                    at(x, gather),
                    at(x + 3.0 * turn, gather + long),
                    5.4 * s.x,
                    0.03 * turn,
                );
            }
        }
        // The side seam, and the stitched hem.
        let side = 0.5 * size.x;
        c.line(
            &[v(side, 0.0), v(side, size.y)],
            2.4,
            alpha(shade(cloth), 0.75),
        );
        if matches!(cut.kind, Top::Tank | Top::Tee) {
            let y = size.y - 12.0 * s.y;
            twin(
                c,
                &[v(0.0, y), v(size.x, y)],
                alpha(thread(cloth), 0.8),
                6.0,
            );
        }
    }

    /// The drawing woven into a top. `s` holds the pixels for a millimetre.
    fn print(&self, c: &mut Canvas, print: Print, cloth: Ink, s: Vec2, share: f32) {
        let size = c.size;
        let trim = self.ink(Dye::Trim);
        match print {
            Print::Plain | Print::Emblem => {}
            Print::Stripes => c.wash(|p, ink| {
                let y = (p.y * size.y / s.y / 46.0 + 0.2).rem_euclid(1.0);
                mix(ink, trim, share * band(y, 0.06, 0.46, 0.8 / (46.0 * s.y)))
            }),
            Print::Plaid => c.wash(|p, _| {
                let repeat = s * 64.0;
                self.plaid(cloth, p * size / repeat + v(0.72, 0.1), Vec2::ONE / repeat)
            }),
        }
    }

    fn top_sleeve(&self, c: &mut Canvas) {
        let Some(cut) = TopCut::new(self.0).filter(|cut| cut.sleeve > 0.0) else {
            return;
        };
        let cloth = self.ink(Dye::Top);
        let print = self.0.prints[0];
        let size = c.size;
        let end = cut.cuff();
        let s = v(size.x / 96.0, size.y / ((end + 0.1) * 262.0));
        let at = |x: f32, t: f32| v(x * s.x, (t + 0.1) * 262.0 * s.y);
        self.print(c, print, cloth, s, 1.0);
        if matches!(cut.kind, Top::Sweater | Top::Cardigan) {
            let cabled = cut.kind == Top::Sweater;
            c.wash(|p, ink| {
                let q = p * size / s;
                let woven = cable(q.x - 14.4, q.y).filter(|_| cabled);
                let k = woven.unwrap_or_else(|| knit(q / v(6.4, 5.6)));
                [
                    ink[0] * k,
                    ink[1] * (k - 0.01),
                    ink[2] * (0.9 * k + 0.1),
                    1.0,
                ]
            });
        }
        for [x0, t0, x1, t1, wide, bend] in [
            [96.0, 0.06, 40.0, 0.20, 7.0, 0.10],
            [96.0, 0.22, 52.0, 0.34, 6.0, -0.08],
            [96.0, 0.88, 34.0, 0.80, 7.0, 0.10],
            [96.0, 1.00, 26.0, 0.98, 8.0, -0.06],
            [96.0, 1.13, 38.0, 1.20, 7.0, -0.10],
            [30.0, 1.40, 70.0, 1.52, 6.0, 0.08],
        ] {
            if t1 < end - 0.04 {
                fold(c, at(x0, t0), at(x1, t1), wide * s.x, bend);
            }
        }
        if cut.ribbed() {
            for k in 0..6 {
                let x = 8.0 + 16.0 * k as f32;
                let turn = (k * 3 % 5) as f32 - 2.0;
                fold(
                    c,
                    at(x, end),
                    at(x + turn, end - 0.16),
                    4.0 * s.x,
                    0.04 * turn,
                );
            }
            return;
        }
        // A band in the second colour, like the one around the neck.
        let y = size.y - 13.0 * s.y;
        c.rect(v(0.0, y), size, self.ink(Dye::Trim));
        c.line(&[v(0.0, y), v(size.x, y)], 2.0, alpha(shade(cloth), 0.8));
    }

    fn rib(&self, c: &mut Canvas) {
        let size = c.size;
        c.wash(|p, ink| {
            let x = p.x * size.x;
            let round = (PI * (x / 25.6).rem_euclid(1.0)).sin();
            let edge = band(p.y, 0.07, 0.93, 0.05);
            let k = 0.74 + 0.30 * round.powf(0.7) - 0.10 * (1.0 - edge);
            [
                ink[0] * k,
                ink[1] * (k - 0.01),
                ink[2] * (0.6 * k + 0.4),
                1.0,
            ]
        });
    }

    fn hood(&self, c: &mut Canvas) {
        let cloth = self.ink(Dye::Top);
        let size = c.size;
        // The inside turns away from the light.
        c.wash(|p, ink| mix(ink, shade(ink), 0.9 * step(p.y, 0.16, 0.02)));
        for [x, reach, bend] in [
            [0.12, 0.62, 0.1],
            [0.34, 0.74, -0.1],
            [0.58, 0.80, 0.08],
            [0.80, 0.84, -0.06],
        ] {
            let (from, to) = (v(x, 0.10) * size, v(x + 0.05, reach) * size);
            fold(c, from, to, 26.0, bend);
        }
        let ink = alpha(thread(cloth), 0.75);
        let y = 0.17 * size.y;
        twin(c, &[v(0.0, y), v(size.x, y)], ink, 6.0);
        let x = size.x - 4.0;
        c.line(&[v(x, y), v(x, size.y)], 3.0, alpha(shade(cloth), 0.9));
    }

    fn pocket(&self, c: &mut Canvas) {
        let cloth = self.ink(Dye::Top);
        let size = c.size;
        let ink = alpha(thread(cloth), 0.85);
        // The slanted openings for the hands.
        let edge = |inset: f32| {
            [(0.60, 0.05), (0.62, 0.10), (0.90, 0.70), (0.95, 0.98)]
                .map(|(x, y)| v(x * size.x - inset, y * size.y))
        };
        twin(c, &edge(16.0), ink, 7.0);
        for y in [0.06, 0.95] {
            stitches(c, &[v(0.0, y * size.y), v(0.6 * size.x, y * size.y)], ink);
        }
        fold(c, v(0.10, 0.92) * size, v(0.30, 0.42) * size, 16.0, 0.08);
    }

    fn sock(&self, c: &mut Canvas) {
        let size = c.size;
        let top = match self.0.socks {
            Socks::None => return,
            Socks::Crew => 192.0,
            Socks::Knee => 432.0,
            Socks::Thigh => 664.0,
        };
        let trim = self.ink(Dye::Trim);
        c.wash(|p, ink| {
            let down = p.y * top;
            // A ribbed cuff, two rings below it, then plain knitting.
            let round = (PI * (p.x * size.x / 12.8).rem_euclid(1.0)).sin();
            let ribbed = step(down, 27.0, 25.0);
            let ring = band(down, 7.0, 11.5, 0.8).max(band(down, 15.0, 19.5, 0.8));
            let ink = mix(ink, trim, ring);
            let k = lerp(1.0, 0.82 + 0.20 * round, lerp(0.35, 1.0, ribbed));
            [ink[0] * k, ink[1] * k, ink[2] * (0.9 * k + 0.1), 1.0]
        });
    }

    fn leg(&self, c: &mut Canvas, front: bool) {
        let Some(cut) = LegCut::new(self.0) else {
            return;
        };
        let cloth = self.ink(Dye::Bottom);
        let trim = self.ink(Dye::Trim);
        let size = c.size;
        let sy = size.y / (cut.waist - cut.cuff);
        let y = |level: f32| (cut.waist - level) * sy;
        let print = self.0.prints[1];
        match print {
            Print::Plain | Print::Emblem => {}
            Print::Stripes => {
                c.wash(|p, ink| mix(ink, tone(trim, 0.2), 0.75 * lines(p.x * size.x, 64.0, 2.0)))
            }
            Print::Plaid => c.wash(|p, _| {
                let repeat = v(256.0, 74.0 * sy);
                self.plaid(cloth, p * size / repeat + v(0.5, 0.0), Vec2::ONE / repeat)
            }),
        }
        if cut.kind == Bottom::Jeans {
            // Worn lighter over the thigh and the knee.
            let worn = tone(cloth, 0.30);
            c.glow(v(250.0, y(690.0)), v(120.0, 150.0 * sy), alpha(worn, 0.42));
            c.glow(v(250.0, y(505.0)), v(110.0, 60.0 * sy), alpha(worn, 0.34));
        }
        // Folds at the hip, behind the knee and over the shoe.
        for [x0, y0, x1, y1, wide, bend] in [
            [8.0, 846.0, 150.0, 866.0, 15.0, 0.08],
            [8.0, 822.0, 180.0, 806.0, 18.0, -0.08],
            [20.0, 540.0, 250.0, 520.0, 26.0, 0.08],
            [500.0, 505.0, 270.0, 486.0, 26.0, -0.08],
            [20.0, 470.0, 220.0, 452.0, 22.0, 0.08],
            [480.0, 190.0, 230.0, 168.0, 26.0, 0.08],
            [30.0, 150.0, 300.0, 132.0, 24.0, -0.06],
        ] {
            if y1 > cut.cuff + 14.0 && cut.kind != Bottom::Leggings {
                fold(c, v(x0, y(y0)), v(x1, y(y1)), wide, bend);
            }
        }
        let ink = alpha(thread(cloth), 0.9);
        let belt = y(cut.waist - 33.0);
        let hem = |c: &mut Canvas, mm: f32| {
            let low = size.y - mm * sy;
            stitches(c, &[v(0.0, low), v(size.x, low)], ink);
        };
        let seam = alpha(shade(shade(cloth)), 0.8);
        match (cut.kind, front) {
            (Bottom::Jeans, true) => {
                let gold = mix(self.hue(Hue::Gold), cloth, 0.12);
                // Pocket: the inner cloth, its edge and a small one inside.
                let rim = curve(v(292.0, belt), v(318.0, y(918.0)), v(511.0, y(908.0)));
                let mut inner = rim.clone();
                inner.extend([v(512.0, belt), v(292.0, belt)]);
                c.shadow(&inner, SHADE);
                c.line(&rim, 3.0, seam);
                twin(c, &rim, gold, -7.0);
                let coin = [v(372.0, y(948.0)), v(480.0, y(948.0))];
                stitches(c, &coin, gold);
                // The fly.
                let fly = curve(v(66.0, belt), v(66.0, y(896.0)), v(0.0, y(882.0)));
                twin(c, &fly, gold, -7.0);
                c.line(&[v(2.0, belt), v(2.0, y(850.0))], 4.0, seam);
                stitches(c, &[v(498.0, y(905.0)), v(498.0, size.y)], alpha(gold, 0.8));
            }
            (Bottom::Jeans, false) => {
                let gold = mix(self.hue(Hue::Gold), cloth, 0.12);
                twin(c, &[v(0.0, y(938.0)), v(511.0, y(960.0))], gold, 7.0);
                let pocket = [
                    v(108.0, y(926.0)),
                    v(404.0, y(938.0)),
                    v(398.0, y(846.0)),
                    v(256.0, y(812.0)),
                    v(116.0, y(834.0)),
                ];
                c.shadow(&pocket, alpha(SHADE, 0.22));
                c.outline(&pocket, 3.0, seam);
                let middle = v(258.0, y(874.0));
                let mut inset = pocket.map(|p| middle + (p - middle) * 0.93).to_vec();
                inset.push(inset[0]);
                stitches(c, &inset, gold);
                twin(c, &[v(112.0, y(910.0)), v(402.0, y(921.0))], gold, 7.0);
                c.line(&[v(2.0, belt), v(2.0, y(840.0))], 4.0, seam);
            }
            (Bottom::WidePants, true) => {
                let press = [v(256.0, y(900.0)), v(256.0, size.y)];
                c.line(&press, 3.0, alpha(tone(cloth, 0.16), 0.9));
                c.shadow(&strip(press, 9.0), SHADE);
                fold(c, v(214.0, belt), v(232.0, y(870.0)), 24.0, 0.04);
                let slash = [v(352.0, belt), v(500.0, y(846.0))];
                c.line(&slash, 3.0, seam);
                stitches(c, &slash.map(|p| p - v(10.0, 0.0)), ink);
                c.line(&[v(2.0, belt), v(2.0, y(850.0))], 3.0, seam);
            }
            (Bottom::Shorts, _) => {
                // One broad stripe along the outer seam.
                c.rect(v(446.0, 0.0), size, trim);
                c.line(&[v(446.0, 0.0), v(446.0, size.y)], 3.0, seam);
            }
            (Bottom::Leggings, _) => {
                let panel = |x: f32| {
                    let mut path = curve(
                        v(x + 120.0, 0.0),
                        v(x - 90.0, y(760.0)),
                        v(x + 60.0, y(505.0)),
                    );
                    path.extend(curve(
                        v(x + 60.0, y(505.0)),
                        v(x + 130.0, y(360.0)),
                        v(x + 20.0, size.y),
                    ));
                    path
                };
                let mut side = panel(360.0);
                c.line(&side, 7.0, trim);
                side.extend([v(512.0, size.y), v(512.0, 0.0)]);
                c.shadow(&side, alpha(SHADE, 0.8));
            }
            _ => {
                c.line(&[v(2.0, belt), v(2.0, y(840.0))], 3.0, seam);
            }
        }
        if cut.kind != Bottom::Leggings {
            hem(c, 12.0);
        }
        if !matches!(cut.kind, Bottom::Leggings | Bottom::Shorts) {
            c.line(&[v(510.0, 0.0), v(510.0, size.y)], 3.0, seam);
        }
        if print == Print::Emblem && front {
            let level = (cut.cuff + 60.0).max(690.0);
            self.emblem(c, v(330.0, y(level)), v(62.0, 22.0 * sy), cloth);
        }
    }

    fn skirt(&self, c: &mut Canvas) {
        let Some(hem) = skirt::hem(self.0) else {
            return;
        };
        let cloth = self.ink(Dye::Bottom);
        let trim = self.ink(Dye::Trim);
        let size = c.size;
        let sy = size.y / (skirt::WAIST - hem);
        let pleat = size.x / PLEATS as f32;
        let from_hem = |p: Vec2| (1.0 - p.y) * size.y / sy;
        match self.0.prints[1] {
            Print::Plain => c.wash(|p, ink| {
                let line = band(from_hem(p), 15.0, 17.6, 0.5);
                mix(ink, trim, 0.9 * line)
            }),
            Print::Stripes => c.wash(|p, ink| {
                let up = from_hem(p);
                let rows = [14.0, 30.0, 46.0].map(|y| band(up, y, y + 8.0, 0.5));
                mix(ink, trim, rows.into_iter().fold(0.0, f32::max))
            }),
            Print::Plaid => c.wash(|p, _| {
                let repeat = v(2.0 * pleat, 66.0 * sy);
                self.plaid(cloth, p * size / repeat, Vec2::ONE / repeat)
            }),
            Print::Emblem => {
                let level = 0.80 * size.y;
                self.emblem(c, v(0.64 * size.x, level), v(28.0, 21.0 * sy), cloth);
            }
        }
        if self.0.bottom == Bottom::PleatedSkirt {
            // Light catches the pressed edge of every pleat.
            let edge = alpha(tone(cloth, 0.22), 0.7);
            let rows: Vec<_> = (0..=PLEATS)
                .map(|k| {
                    let x = k as f32 * pleat;
                    [(v(x, 0.0), 1.4), (v(x, size.y), 1.8)]
                })
                .collect();
            c.strokes(rows.iter().map(|r| r.as_slice()), edge);
            return;
        }
        for k in 0..18 {
            let x = (k as f32 + 0.35) / 18.0 * size.x;
            let sway = ((k * 5 % 7) as f32 - 3.0) * 5.0;
            let from = 0.06 + 0.05 * (k * 3 % 4) as f32;
            let to = v(x + sway, size.y * if k % 2 == 0 { 0.99 } else { 0.62 });
            fold(c, v(x, from * size.y), to, 15.0, 0.02);
        }
    }

    fn shoe(&self, c: &mut Canvas) {
        let leather = self.ink(Dye::Shoes);
        let trim = self.ink(Dye::Trim);
        let size = c.size;
        // The upper from its opening to the welt, below a shaft if any.
        let from = match self.0.shoes {
            Shoes::HighTops => 0.42,
            Shoes::Boots => 0.62,
            _ => 0.0,
        };
        let at = |x: f32, s: f32| v(x, lerp(1.0, from, s)) * size;
        let ink = alpha(thread(leather), 0.8);
        let seam = alpha(shade(shade(leather)), 0.75);
        // Darker towards the sole and in the hollow of the opening.
        c.wash(|p, c| mix(c, shade(c), 0.30 * step(p.y, 0.86, 1.0)));
        match self.0.shoes {
            Shoes::None => {}
            Shoes::Sneakers | Shoes::HighTops => {
                // The part around the laces, the quarter behind it, the heel.
                let mut stay = curve(at(0.10, 1.0), at(0.09, 0.60), at(0.0, 0.52));
                stay.extend(curve(at(0.0, 0.42), at(0.17, 0.46), at(0.22, 1.0)));
                c.shadow(&stay, alpha(SHADE, 0.45));
                let edge = curve(at(0.0, 0.42), at(0.17, 0.46), at(0.22, 1.0));
                c.line(&edge, 2.4, seam);
                stitches(
                    c,
                    &edge.iter().map(|p| *p - v(6.0, 0.0)).collect::<Vec<_>>(),
                    ink,
                );
                let front = curve(at(0.27, 1.0), at(0.36, 0.46), at(0.52, 0.0));
                let mut quarter = front.clone();
                quarter.extend([at(1.0, 0.0), at(1.0, 1.0)]);
                c.fill(&quarter, mix(leather, trim, 0.24));
                c.line(&front, 2.4, seam);
                stitches(
                    c,
                    &front.iter().map(|p| *p + v(7.0, 0.0)).collect::<Vec<_>>(),
                    ink,
                );
                let heel = blob(
                    at(1.0, 0.92),
                    &[
                        (at(0.88, 0.90), at(0.90, 0.40), at(0.76, 0.0)),
                        (at(0.85, 0.0), at(0.93, 0.0), at(1.0, 0.0)),
                    ],
                );
                c.fill(&heel, mix(trim, leather, 0.12));
                c.line(
                    &curve(at(0.94, 0.90), at(0.90, 0.40), at(0.76, 0.0)),
                    2.4,
                    seam,
                );
                let holes: Vec<_> = (0..9)
                    .map(|k| {
                        let (row, col) = (k / 3, k % 3);
                        let p = at(0.02 + 0.035 * col as f32, 0.24 + 0.07 * row as f32);
                        [(p, 2.2), (p + v(0.1, 0.0), 2.2)]
                    })
                    .collect();
                c.strokes(holes.iter().map(|h| h.as_slice()), seam);
                if from > 0.0 {
                    let y = from * size.y;
                    c.line(&[v(0.0, y), v(size.x, y)], 2.4, seam);
                    c.rect(v(0.0, 0.05 * size.y), v(size.x, 0.12 * size.y), trim);
                }
            }
            Shoes::Loafers => {
                stitches(c, &[at(0.0, 0.10), at(1.0, 0.10)], ink);
                c.line(&[at(0.985, 0.0), at(0.985, 1.0)], 3.0, seam);
                c.glow(
                    at(0.10, 0.34),
                    v(46.0, 26.0),
                    alpha(tone(leather, 0.5), 0.35),
                );
            }
            Shoes::Boots => {
                stitches(c, &[at(0.0, 0.12), at(1.0, 0.12)], ink);
                let shaft = from * size.y;
                c.line(
                    &[v(0.985 * size.x, 0.0), v(0.985 * size.x, size.y)],
                    3.0,
                    seam,
                );
                let side = 0.56 * size.x;
                twin(c, &[v(side, 0.10 * size.y), v(side, shaft)], ink, 8.0);
                for (x, y) in [(0.12, 0.52), (0.40, 0.47), (0.72, 0.53)] {
                    let p = v(x, y) * size;
                    fold(c, p, p + v(90.0, 14.0), 13.0, 0.10);
                }
                c.glow(
                    at(0.10, 0.34),
                    v(46.0, 14.0),
                    alpha(tone(leather, 0.5), 0.35),
                );
            }
        }
    }

    fn sole(&self, c: &mut Canvas) {
        let size = c.size;
        let trim = self.ink(Dye::Trim);
        c.rect(v(0.0, 0.26 * size.y), v(size.x, 0.38 * size.y), trim);
        let groove = shade(self.hue(Hue::Rubber));
        c.rect(v(0.0, 0.80 * size.y), v(size.x, 0.86 * size.y), groove);
        // Ridges under the toes.
        let ridges: Vec<_> = (0..9)
            .map(|k| {
                let x = 4.0 + 6.0 * k as f32;
                [(v(x, 0.48 * size.y), 1.2), (v(x, 0.74 * size.y), 1.2)]
            })
            .collect();
        c.strokes(ridges.iter().map(|r| r.as_slice()), groove);
    }

    fn hat_side(&self, c: &mut Canvas) {
        let cloth = self.ink(Dye::Hat);
        let trim = self.ink(Dye::Trim);
        let size = c.size;
        let ink = alpha(thread(cloth), 0.8);
        let seam = alpha(shade(shade(cloth)), 0.8);
        let end = 0.68 * size.y;
        match self.0.hat {
            Headwear::None => {}
            Headwear::Cap => {
                for k in 0..=3 {
                    let x = (k as f32 / 3.0 * size.x).clamp(3.0, size.x - 3.0);
                    c.line(&[v(x, 0.0), v(x, end)], 2.4, seam);
                    for side in [-6.0, 6.0] {
                        stitches(c, &[v(x + side, 8.0), v(x + side, end)], ink);
                    }
                }
                for x in [1.0 / 6.0, 0.5, 5.0 / 6.0] {
                    c.fill(&ellipse(v(x * size.x, 0.30 * end), v(3.6, 2.6)), ink);
                }
                stitches(c, &[v(0.0, end - 9.0), v(size.x, end - 9.0)], ink);
                c.fill(&star(v(3.0, 0.62 * end), v(30.0, 21.0)), trim);
            }
            Headwear::Beanie => {
                c.wash(|p, ink| {
                    let (x, y) = (p.x * size.x, p.y);
                    let round = (PI * (x / 12.8).rem_euclid(1.0)).sin();
                    let k = 0.72 + 0.32 * round.powf(0.8);
                    let ink = [ink[0] * k, ink[1] * k, ink[2] * (0.6 * k + 0.4), 1.0];
                    // A darker line where the edge turns up.
                    mix(ink, shade(ink), 0.8 * band(y, 0.69, 0.75, 0.012))
                });
                c.rect(v(0.0, 0.80 * size.y), v(22.0, 0.94 * size.y), trim);
            }
            Headwear::Beret => {
                for k in 0..7 {
                    let x = (k as f32 + 0.4) / 7.0 * size.x;
                    fold(c, v(x, 0.14 * end), v(x + 16.0, 0.62 * end), 15.0, 0.06);
                }
                c.wash(|p, ink| mix(ink, shade(ink), 0.75 * step(p.y, 0.44, 0.66)));
            }
            Headwear::Bucket => {
                let round = 0.42 * end;
                c.line(&[v(0.0, round), v(size.x, round)], 2.4, seam);
                twin(c, &[v(0.0, round + 8.0), v(size.x, round + 8.0)], ink, 6.0);
                c.line(&[v(0.5 * size.x, round), v(0.5 * size.x, end)], 2.4, seam);
                c.fill(&star(v(3.0, 0.70 * end), v(24.0, 16.0)), trim);
            }
        }
    }

    /// Peak or brim: the upper side first, the lower one below it.
    fn hat_brim(&self, c: &mut Canvas) {
        let cloth = self.ink(Dye::Hat);
        let size = c.size;
        c.wash(|p, ink| if p.y > 0.5 { shade(ink) } else { ink });
        let ink = alpha(thread(cloth), 0.55);
        for k in 1..6 {
            for from in [0.0, 0.5] {
                let y = (from + 0.5 * k as f32 / 6.0) * size.y;
                stitches(c, &[v(0.0, y), v(size.x, y)], ink);
            }
        }
    }

    fn waist(&self, c: &mut Canvas) {
        let size = c.size;
        let ink = alpha(thread(self.ink(Dye::Bottom)), 0.85);
        for y in [0.16, 0.84] {
            stitches(c, &[v(0.0, y * size.y), v(size.x, y * size.y)], ink);
        }
    }
}

/// A strip to the right of a straight line.
fn strip([a, b]: [Vec2; 2], wide: f32) -> [Vec2; 4] {
    [a, b, b + v(wide, 0.0), a + v(wide, 0.0)]
}
