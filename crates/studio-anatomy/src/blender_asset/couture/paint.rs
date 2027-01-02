//! The painted atlas. Each tile is drawn by one function in 2048-pixel units
//! and rendered on its own thread at the requested resolution.
use super::canvas::{alpha, blob, ellipse, hex, mix, rect, shown, tone, Canvas, Ink};
use super::closet::paint::{Patch, Wardrobe};
use super::ornament::{border, crease, crest, gem, leaf_path, panel, Place};
use super::{Design, Palette, Vec2};
use crate::blender_asset::{atelier::Motif, CausalDeformParams};
use std::f32::consts::{PI, TAU};
use studio_math::color;

/// Edge length of the authoring grid, and of the default texture.
pub const UNITS: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(in crate::blender_asset) enum Tile {
    Coat,
    TailOuter,
    TailInner,
    Sleeve,
    Cuff,
    Collar,
    Bib,
    Cape,
    Shorts,
    Sock,
    Shoe,
    HatSide,
    HatTop,
    Brim,
    Crest,
    Ribbon,
    Strap,
    Tassel,
    Bloom,
    Weight,
    Fringe,
    LockA,
    LockB,
    Cap,
    IrisL,
    IrisR,
    Swatch,
}

/// Flat colours for small parts. Metals keep the polished finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(in crate::blender_asset) enum Dab {
    Metal,
    MetalLight,
    MetalDark,
    Cloth,
    Deep,
    Accent,
    Cream,
    Tassel,
    Twig,
    Bloom,
    Stocking,
    Lining,
}

impl Tile {
    /// Tiles that every outfit shares. The others belong to the costume and
    /// make room for the clothes of the closet.
    fn is_shared(self) -> bool {
        matches!(
            self,
            Self::Ribbon
                | Self::Fringe
                | Self::LockA
                | Self::LockB
                | Self::Cap
                | Self::IrisL
                | Self::IrisR
                | Self::Swatch
        )
    }

    const ALL: [Self; 27] = [
        Self::Coat,
        Self::TailOuter,
        Self::TailInner,
        Self::Sleeve,
        Self::Cuff,
        Self::Collar,
        Self::Bib,
        Self::Cape,
        Self::Shorts,
        Self::Sock,
        Self::Shoe,
        Self::HatSide,
        Self::HatTop,
        Self::Brim,
        Self::Crest,
        Self::Ribbon,
        Self::Strap,
        Self::Tassel,
        Self::Bloom,
        Self::Weight,
        Self::Fringe,
        Self::LockA,
        Self::LockB,
        Self::Cap,
        Self::IrisL,
        Self::IrisR,
        Self::Swatch,
    ];

    /// `[x, y, width, height]` in atlas units.
    const fn area(self) -> [u32; 4] {
        match self {
            Self::Coat => [0, 0, 1024, 896],
            Self::TailOuter => [1024, 0, 1024, 640],
            Self::TailInner => [1024, 640, 1024, 640],
            Self::Sleeve => [0, 896, 512, 640],
            Self::Cuff => [512, 896, 512, 160],
            Self::Collar => [512, 1056, 256, 192],
            Self::Bib => [768, 1056, 256, 192],
            Self::Cape => [512, 1248, 512, 288],
            Self::Shorts => [0, 1536, 512, 256],
            Self::Sock => [0, 1792, 256, 256],
            Self::Shoe => [256, 1792, 256, 256],
            Self::HatSide => [512, 1536, 512, 160],
            Self::HatTop => [512, 1696, 160, 160],
            Self::Brim => [672, 1696, 352, 96],
            Self::Crest => [512, 1856, 160, 192],
            Self::Ribbon => [672, 1792, 96, 256],
            Self::Strap => [768, 1792, 48, 256],
            Self::Tassel => [816, 1792, 96, 160],
            Self::Bloom => [912, 1792, 112, 112],
            Self::Weight => [912, 1904, 112, 144],
            Self::Fringe => [1024, 1280, 256, 768],
            Self::LockA => [1280, 1280, 208, 768],
            Self::LockB => [1488, 1280, 176, 768],
            Self::Cap => [1664, 1280, 384, 256],
            Self::IrisL => [1664, 1536, 256, 256],
            Self::IrisR => [1664, 1792, 256, 256],
            Self::Swatch => [1920, 1536, 128, 96],
        }
    }

    /// Height of the painted ring of light on a tile with hair.
    pub fn ring(self) -> f32 {
        match self {
            Self::LockA => 0.175,
            Self::LockB => 0.215,
            Self::Fringe => 0.445,
            _ => 0.5,
        }
    }

    /// Atlas coordinates of a point in the tile, clear of its neighbours.
    pub fn uv(self, u: f32, v: f32) -> Vec2 {
        let [x, y, w, h] = self.area().map(|v| v as f32);
        let inset = 3.;
        Vec2::new(
            x + inset + u.clamp(0., 1.) * (w - 2. * inset),
            y + inset + v.clamp(0., 1.) * (h - 2. * inset),
        ) / UNITS as f32
    }
}

impl From<Dab> for Vec2 {
    fn from(dab: Dab) -> Self {
        dab.uv()
    }
}

impl Dab {
    const ALL: [Self; 12] = [
        Self::Metal,
        Self::MetalLight,
        Self::MetalDark,
        Self::Cloth,
        Self::Deep,
        Self::Accent,
        Self::Cream,
        Self::Tassel,
        Self::Twig,
        Self::Bloom,
        Self::Stocking,
        Self::Lining,
    ];
    pub fn uv(self) -> Vec2 {
        let i = self as u32;
        let [x, y, ..] = Tile::Swatch.area();
        Vec2::new(
            (x + 16 + 32 * (i % 4)) as f32,
            (y + 16 + 32 * (i / 4)) as f32,
        ) / UNITS as f32
    }
}

/// Finished image. RGB is display colour, alpha marks polished surfaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atlas {
    pub size: u32,
    pub rgba8: Vec<u8>,
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

struct Artist {
    p: Palette,
    hair: Palette,
    /// Single locks in the colour of the ends.
    streak: Palette,
    /// How far the colour of the ends reaches.
    tips: f32,
    design: Design,
    motif: Motif,
    iris: [[Ink; 3]; 2],
    /// Size of the pupil against the drawing.
    pupil: f32,
}

fn iris_inks(hue: f32, saturation: f32) -> [Ink; 3] {
    // Deep ring, body and lit lower half of the painted iris.
    let tint = |s: f32, val: f32, shift: f32| {
        let [r, g, b] = color::from_hsv([hue + shift, s, val]);
        [r, g, b, 1.]
    };
    let s = saturation.clamp(0., 1.6) / 1.4;
    [
        tint((0.86 * s).min(1.), 0.24, -8.),
        tint((0.84 * s).min(1.), 0.66, 0.),
        tint((0.62 * s).min(1.), 1.0, 16.),
    ]
}

/// Paint for hair of any colour. The shades grow richer as they darken, the
/// way hair is drawn by hand.
fn dye(base: [f32; 3], tip: [f32; 3], rest: Palette) -> Palette {
    let deep = |c: Ink| {
        let [r, g, b, a] = c;
        let [r, g, b] = [r, g, b].map(|v| 0.62 * v.powf(1.22));
        [r, g, b, a]
    };
    let hair = shown(base);
    Palette {
        hair,
        hair_light: tone(hair, 0.36),
        hair_dark: deep(hair),
        hair_tip: shown(tip),
        ..rest
    }
}

impl Artist {
    fn new(params: &CausalDeformParams) -> Self {
        let d = params.design;
        let plain = d.hair.palette();
        let (hair, streak, tips) = if params.hair_style == CausalDeformParams::SCULPTED_HAIR {
            (plain, plain, d.tips)
        } else {
            let style = params.hair_design();
            let [r, g, b, _] = params.hair_color_linear;
            let tip = style.tip_color;
            (dye([r, g, b], tip, plain), dye(tip, tip, plain), style.fade)
        };
        let detail = &params.face_detail;
        let other = params.eye_hue_deg + detail.eye_heterochromia_deg;
        // Where the slider stands on the ready characters with the round face.
        let drawn_at = if d.drawn { -0.14 } else { 0.0 };
        Self {
            p: d.cloth.palette(),
            hair,
            streak: if params.hair_design().streaks > 0. {
                streak
            } else {
                hair
            },
            tips: tips.clamp(0., 1.),
            design: d,
            motif: params.motif,
            iris: [params.eye_hue_deg, other].map(|h| iris_inks(h, detail.eye_saturation)),
            pupil: (1.0 + 0.5 * (params.face.pupil_size - drawn_at)).clamp(0.6, 1.5),
        }
    }

    fn base(&self, tile: Tile) -> Ink {
        let p = &self.p;
        match tile {
            Tile::Coat | Tile::Sleeve => p.cloth,
            Tile::TailOuter => p.cloth,
            Tile::TailInner => p.lining,
            Tile::Collar | Tile::Bib => p.accent,
            Tile::Sock => p.stocking,
            Tile::Crest | Tile::Weight => p.metal[1],
            Tile::Bloom => p.bloom,
            Tile::Tassel => p.tassel,
            Tile::Fringe | Tile::LockA | Tile::Cap => self.hair.hair,
            Tile::LockB => self.streak.hair,
            Tile::IrisL | Tile::IrisR => p.cream,
            _ => p.deep,
        }
    }

    fn draw(&self, tile: Tile, c: &mut Canvas) {
        match tile {
            Tile::Coat => self.coat(c),
            Tile::TailOuter => self.tail_outer(c),
            Tile::TailInner => self.tail_inner(c),
            Tile::Sleeve => self.sleeve(c),
            Tile::Cuff => self.cuff(c),
            Tile::Collar => self.collar(c),
            Tile::Bib => self.bib(c),
            Tile::Cape => self.cape(c),
            Tile::Shorts => self.shorts(c),
            Tile::Sock => self.sock(c),
            Tile::Shoe => self.shoe(c),
            Tile::HatSide => self.hat_side(c),
            Tile::HatTop => self.hat_top(c),
            Tile::Brim => self.brim(c),
            Tile::Crest => self.crest(c),
            Tile::Ribbon => self.ribbon(c),
            Tile::Strap => self.strap(c),
            Tile::Tassel => self.tassel(c),
            Tile::Bloom => self.bloom(c),
            Tile::Weight => self.weight(c),
            Tile::Fringe => self.fringe(c),
            Tile::LockA => self.lock(c, &self.hair, 0.),
            Tile::LockB => self.lock(c, &self.streak, 1.),
            Tile::Cap => self.cap(c),
            Tile::IrisL => self.iris(c, 0),
            Tile::IrisR => self.iris(c, 1),
            Tile::Swatch => self.swatches(c),
        }
    }

    fn ink(&self) -> Ink {
        tone(self.p.deep, -0.55)
    }

    // Front opening at the centre, spine at both ends. V runs down to the hem.
    fn coat(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let light = tone(p.cloth, 0.075);
        let shade = mix(p.cloth, p.deep, 0.42);
        c.wash(|q, ink| {
            let down = ((q.y - 0.50) / 0.50).clamp(0., 1.);
            mix(ink, mix(p.cloth, p.deep, 0.62), 0.85 * down * down)
        });
        for side in [-1., 1.] {
            let x = |k: f32| w * (0.5 + side * k);
            // Bust and waist planes, then folds gathering at the belt.
            let bust = blob(
                v(x(0.035), h * 0.20),
                &[
                    (
                        v(x(0.10), h * 0.14),
                        v(x(0.17), h * 0.22),
                        v(x(0.175), h * 0.33),
                    ),
                    (
                        v(x(0.16), h * 0.42),
                        v(x(0.09), h * 0.45),
                        v(x(0.05), h * 0.40),
                    ),
                    (
                        v(x(0.03), h * 0.35),
                        v(x(0.025), h * 0.26),
                        v(x(0.035), h * 0.20),
                    ),
                ],
            );
            c.fill(&bust, alpha(light, 0.50));
            for (a, b, k, bend) in [
                (v(0.212, 0.30), v(0.120, 0.47), 26., 0.12),
                (v(0.225, 0.42), v(0.150, 0.55), 20., 0.10),
                (v(0.205, 0.55), v(0.105, 0.60), 15., -0.10),
                (v(0.300, 0.36), v(0.345, 0.58), 24., 0.10),
                (v(0.400, 0.30), v(0.385, 0.60), 24., -0.08),
                (v(0.440, 0.62), v(0.420, 0.98), 30., 0.06),
                (v(0.330, 0.64), v(0.300, 0.99), 26., -0.06),
            ] {
                let bend = bend * side;
                crease(
                    c,
                    v(x(a.x), h * a.y),
                    v(x(b.x), h * b.y),
                    k,
                    bend,
                    alpha(shade, 0.85),
                );
            }
            // Side seam and dart.
            let seam: Vec<_> = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.;
                    let waist = (-((t - 0.52) / 0.20f32).powi(2)).exp();
                    v(x(0.236 - 0.012 * waist), h * t)
                })
                .collect();
            c.line(&seam, 4.5, self.ink());
            let dart: Vec<_> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.;
                    v(x(0.128 + 0.018 * (t * PI).sin()), h * (0.30 + 0.52 * t))
                })
                .collect();
            c.line(&dart, 2.4, alpha(self.ink(), 0.55));
            border(
                c,
                Place {
                    origin: v(x(0.018), h * 0.545),
                    size: w * 0.195,
                    angle: 0.,
                    flip: side < 0.,
                },
                self.design.pattern,
                p.stitch,
            );
            c.line(
                &[v(x(0.012), h * 0.10), v(x(0.012), h)],
                2.2,
                alpha(light, 0.8),
            );
        }
        for x in [0., w] {
            c.line(&[v(x, 0.), v(x, h)], 7., self.ink());
        }
        c.line(&[v(w * 0.5, 0.), v(w * 0.5, h)], 6.5, self.ink());
        // Turned hem with a stitched edge.
        c.rect(v(0., h - 22.), v(w, h), mix(p.deep, p.cloth, 0.25));
        c.line(&[v(0., h - 23.), v(w, h - 23.)], 4., self.ink());
        c.line(&[v(0., h - 32.), v(w, h - 32.)], 2., alpha(p.stitch, 0.7));
    }

    // Double piping runs along both free edges of a panel.
    fn piping(&self, c: &mut Canvas, x: f32, side: f32) {
        let h = c.size.y;
        let p = &self.p;
        c.rect(v(x - 32., 0.), v(x + 32., h), p.deep);
        for k in [-1., 1.] {
            c.line(&[v(x + 34. * k, 0.), v(x + 34. * k, h)], 4., self.ink());
        }
        for (k, w) in [(-23., 13.), (21., 11.)] {
            let k = k * side;
            c.bar(v(x + k, -4.), v(x + k, h + 4.), w, p.metal);
            c.line(
                &[v(x + k - w * 0.5, 0.), v(x + k - w * 0.5, h)],
                1.8,
                self.ink(),
            );
            c.line(
                &[v(x + k + w * 0.5, 0.), v(x + k + w * 0.5, h)],
                1.8,
                self.ink(),
            );
            for g in [0.22, 0.25, 0.57, 0.86] {
                let y = h * g + 10. * k;
                c.gild(
                    &[
                        v(x + k - w * 0.5, y),
                        v(x + k + w * 0.5, y - 9.),
                        v(x + k + w * 0.5, y + 9.),
                        v(x + k - w * 0.5, y + 18.),
                    ],
                    |_| alpha(p.metal[0], 0.85),
                );
            }
        }
    }

    fn tail_outer(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let shade = mix(p.cloth, p.deep, 0.55);
        c.wash(|q, ink| mix(ink, p.deep, 0.92 * q.y * q.y));
        for i in 0..9 {
            let t = (i as f32 + 0.5) / 9.;
            let lean = (t - 0.5) * 0.24;
            crease(
                c,
                v(w * (0.5 + (t - 0.5) * 0.76), -10.),
                v(
                    w * (t + lean * 0.16),
                    h * (0.72 + 0.25 * (i as f32 * 2.1).sin().abs()),
                ),
                34. + 10. * (i as f32 * 1.7).cos(),
                0.02,
                alpha(shade, 0.8),
            );
        }
        for flip in [false, true] {
            let k = if flip { -1. } else { 1. };
            panel(
                c,
                Place {
                    origin: v(w * (0.5 + 0.045 * k), h * 0.30),
                    size: w * 0.30,
                    angle: 0.,
                    flip,
                },
                self.design.pattern,
                [
                    mix(p.stitch, p.cream, 0.45),
                    mix(p.accent, p.deep, 0.25),
                    mix(p.stitch, p.cloth, 0.45),
                    mix(p.metal[2], p.deep, 0.35),
                ],
            );
        }
        // Clasp at the small of the back.
        let at = v(w * 0.5, h * 0.17);
        for (k, ink) in [(1., self.ink()), (0.82, p.metal[2]), (0.64, p.metal[0])] {
            let path = [v(0., -52.), v(30., 0.), v(0., 52.), v(-30., 0.)].map(|q| at + q * k);
            c.gild(&path, |q| if q.x > at.x { ink } else { tone(ink, 0.12) });
        }
        gem(c, at, v(12., 20.), p.accent);
        self.piping(c, 42., -1.);
        self.piping(c, w - 42., 1.);
        c.rect(v(0., h - 16.), v(w, h), self.ink());
    }

    // The large figures sit beside the front edges, facing the viewer.
    fn tail_inner(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        c.wash(|q, ink| mix(ink, tone(p.lining, -0.28), 0.8 * q.y));
        for flip in [false, true] {
            let k = if flip { 1. } else { 0. };
            let s = if flip { -1. } else { 1. };
            panel(
                c,
                Place {
                    origin: v(w * k + s * 74., h * 0.17),
                    size: w * 0.315,
                    angle: 0.,
                    flip,
                },
                self.design.pattern,
                [p.cream, p.accent, p.muted, mix(p.metal[2], p.deep, 0.25)],
            );
            self.piping(c, w * k + s * 42., -s);
        }
        c.rect(v(0., h - 14.), v(w, h), self.ink());
    }

    // U wraps the arm with the outer seam at the centre. V: shoulder to cuff.
    fn sleeve(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let shade = mix(p.cloth, p.deep, 0.46);
        c.wash(|q, ink| {
            let under = (2. * (q.x - 0.5)).abs();
            let ink = mix(ink, shade, 0.5 * under.powi(4));
            mix(ink, mix(p.cloth, p.deep, 0.5), 0.7 * q.y.powi(3))
        });
        for (a, b, k, bend) in [
            (v(0.10, 0.03), v(0.40, 0.17), 26., 0.10),
            (v(0.90, 0.02), v(0.58, 0.20), 24., -0.10),
            (v(0.12, 0.44), v(0.46, 0.38), 24., 0.10),
            (v(0.10, 0.49), v(0.52, 0.52), 30., -0.08),
            (v(0.90, 0.42), v(0.60, 0.47), 22., 0.10),
            (v(0.16, 0.56), v(0.32, 0.96), 34., 0.06),
            (v(0.84, 0.55), v(0.76, 0.98), 30., -0.06),
        ] {
            crease(
                c,
                v(w * a.x, h * a.y),
                v(w * b.x, h * b.y),
                k,
                bend,
                alpha(shade, 0.9),
            );
        }
        for flip in [false, true] {
            border(
                c,
                Place {
                    origin: v(w * 0.5 + if flip { -6. } else { 6. }, h * 0.62),
                    size: w * 0.43,
                    angle: 0.,
                    flip,
                },
                self.design.pattern,
                p.stitch,
            );
        }
        for x in [0., w] {
            c.line(&[v(x, 0.), v(x, h)], 7., self.ink());
        }
        c.rect(v(0., h - 12.), v(w, h), self.ink());
    }

    fn cuff(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let light = mix(p.deep, p.cloth, 0.42);
        c.wash(|q, ink| {
            let bulge = 1. - (2. * q.y - 1.).powi(2);
            mix(tone(ink, -0.18), light, 0.62 * bulge)
        });
        for i in 0..9 {
            let x = w * (i as f32 + 0.3) / 9.;
            let y = if i % 2 == 0 { -4. } else { h + 4. };
            let to = v(
                x + 26. * (i as f32 * 1.9).sin(),
                h * 0.5 + (y - h * 0.5) * 0.12,
            );
            crease(c, v(x, y), to, 15., 0.05, alpha(tone(p.deep, -0.25), 0.8));
        }
        for y in [7., h - 7.] {
            c.line(&[v(0., y), v(w, y)], 14., self.ink());
        }
        for (y, a) in [(24., 0.9), (h - 24., 0.6)] {
            c.line(&[v(0., y), v(w, y)], 3., alpha(p.stitch, a));
        }
    }

    // Standing collar. The two halves meet at the centre.
    fn collar(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let a = self.p.accent;
        let dark = tone(a, -0.34);
        c.wash(|q, ink| mix(tone(ink, 0.10), dark, q.y * 0.75));
        for side in [-1., 1.] {
            let x = |k: f32| w * (0.5 + side * k);
            crease(
                c,
                v(x(0.02), h),
                v(x(0.13), h * 0.14),
                14.,
                0.12,
                alpha(dark, 0.8),
            );
            crease(
                c,
                v(x(0.24), h * 0.05),
                v(x(0.30), h),
                18.,
                0.05,
                alpha(dark, 0.6),
            );
        }
        c.line(&[v(w * 0.5, 0.), v(w * 0.5, h)], 2.4, tone(a, -0.70));
        c.line(&[v(0., 7.), v(w, 7.)], 14., dark);
        c.line(&[v(0., 15.), v(w, 15.)], 2.6, tone(a, -0.70));
        c.line(&[v(0., 20.), v(w, 20.)], 2.6, alpha(tone(a, 0.30), 0.8));
    }

    fn bib(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let a = self.p.accent;
        let dark = tone(a, -0.36);
        c.wash(|q, ink| mix(ink, dark, 0.55 * q.y));
        for side in [-1., 1.] {
            let x = |k: f32| w * (0.5 + side * k);
            let flap: Vec<_> = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.;
                    v(x(0.02 + 0.33 * t.powi(2)), h * (0.02 + 0.96 * t))
                })
                .collect();
            c.line(&flap, 5., tone(a, -0.66));
            crease(
                c,
                v(x(0.44), 0.),
                v(x(0.20), h * 0.72),
                20.,
                0.08,
                alpha(dark, 0.9),
            );
        }
        c.line(&[v(w * 0.5, 0.), v(w * 0.5, h)], 6., tone(a, -0.70));
    }

    // U runs along the outer edge from one front point to the other.
    fn cape(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let light = mix(p.deep, p.cloth, 0.55);
        c.wash(|q, ink| mix(ink, light, 0.55 * (1. - q.y) * (PI * q.x).sin().abs()));
        for (x, k) in [
            (0.12, 26.),
            (0.30, 20.),
            (0.5, 24.),
            (0.70, 20.),
            (0.88, 26.),
        ] {
            crease(
                c,
                v(w * x, -6.),
                v(w * (0.5 + (x - 0.5) * 1.10), h * 0.86),
                k,
                0.04,
                alpha(tone(p.deep, -0.30), 0.75),
            );
        }
        let rim = [
            v(10., 0.),
            v(10., h - 10.),
            v(w - 10., h - 10.),
            v(w - 10., 0.),
        ];
        c.line(&rim, 20., self.ink());
        let seam = [
            v(30., 0.),
            v(30., h - 30.),
            v(w - 30., h - 30.),
            v(w - 30., 0.),
        ];
        c.line(&seam, 4., alpha(p.stitch, 0.95));
    }

    // One leg. The outer seam with its stripe is at the centre.
    fn shorts(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let shade = tone(p.deep, -0.32);
        c.wash(|q, ink| mix(tone(ink, 0.05), shade, 0.35 * q.y));
        for (a, b, k) in [
            (v(0.10, 0.10), v(0.32, 0.36), 22.),
            (v(0.28, 0.04), v(0.20, 0.66), 18.),
            (v(0.92, 0.10), v(0.70, 0.34), 22.),
            (v(0.74, 0.05), v(0.80, 0.70), 18.),
        ] {
            crease(
                c,
                v(w * a.x, h * a.y),
                v(w * b.x, h * b.y),
                k,
                0.08,
                alpha(shade, 0.9),
            );
        }
        let x = w * 0.5;
        c.rect(v(x - 15., 0.), v(x + 15., h), self.ink());
        c.bar(
            v(x, -4.),
            v(x, h),
            20.,
            [p.cream, tone(p.cream, -0.10), tone(p.cream, -0.32)],
        );
        for y in [0.40, 0.62] {
            for (r, ink) in [(10., self.ink()), (7.5, p.metal[1]), (3.6, p.metal[0])] {
                c.gild(&ellipse(v(x - 42., h * y), v(r, r)), |_| ink);
            }
        }
        c.rect(v(0., h - 13.), v(w, h), self.ink());
        c.line(&[v(0., h - 20.), v(w, h - 20.)], 2.4, alpha(p.stitch, 0.8));
    }

    // V runs from the turned top down to the ankle.
    fn sock(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let shade = mix(p.stocking, hex(0x8f86a4), 0.34);
        c.wash(|q, ink| mix(ink, shade, 0.85 * (2. * (q.x - 0.5)).abs().powi(3)));
        for (a, b, k) in [
            // The right half is mirrored about the shin, so folds that reach
            // the front run level there.
            (v(0.46, 0.855), v(0.70, 0.835), 7.),
            (v(0.62, 0.90), v(0.84, 0.93), 7.),
            (v(0.80, 0.30), v(0.75, 0.72), 9.),
        ] {
            crease(c, v(w * a.x, h * a.y), v(w * b.x, h * b.y), k, 0.10, shade);
        }
        c.rect(v(0., 0.), v(w, 15.), tone(p.stocking, 0.35));
        c.line(&[v(0., 16.), v(w, 16.)], 2.6, mix(shade, self.ink(), 0.45));
        for x in 0..32 {
            let x = (x as f32 + 0.5) * w / 32.;
            c.line(&[v(x, 2.), v(x, 14.)], 1.2, alpha(shade, 0.8));
        }
        c.rect(v(0., 34.), v(w, 56.), p.accent);
        c.rect(v(0., 34.), v(w, 39.), tone(p.accent, 0.22));
        for y in [33., 57.] {
            c.line(&[v(0., y), v(w, y)], 2.6, tone(p.accent, -0.62));
        }
    }

    // Toe at the centre, heel at both ends. V climbs from the welt.
    fn shoe(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let light = mix(p.deep, p.cloth, 0.50);
        c.wash(|q, ink| {
            let gloss = (-((q.x - 0.5) / 0.20).powi(2) - ((q.y - 0.42) / 0.20).powi(2)).exp();
            mix(ink, light, 0.55 * gloss)
        });
        c.fill(
            &ellipse(v(w * 0.44, h * 0.40), v(26., 9.)),
            alpha(tone(p.cloth, 0.40), 0.42),
        );
        let throat: Vec<_> = (0..=24)
            .map(|i| {
                let t = i as f32 / 24. * 2. - 1.;
                v(w * (0.5 + 0.19 * t), h * (0.60 + 0.34 * t * t))
            })
            .collect();
        c.line(&throat, 4.5, self.ink());
        c.line(&[v(0., h * 0.20), v(w, h * 0.20)], 5., self.ink());
        c.rect(v(0., 0.), v(w, h * 0.19), tone(p.deep, -0.42));
        c.line(
            &[v(0., h * 0.085), v(w, h * 0.085)],
            2.4,
            alpha(p.stitch, 0.6),
        );
        for x in [0.27, 0.73] {
            c.line(
                &[v(w * x, h * 0.21), v(w * (0.5 + (x - 0.5) * 0.86), h)],
                3.,
                self.ink(),
            );
        }
        c.rect(v(0., h - 9.), v(w, h), self.ink());
    }

    fn hat_side(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let light = mix(p.deep, p.cloth, 0.45);
        c.wash(|q, ink| {
            let front = (PI * q.x).sin().max(0.);
            mix(ink, light, 0.55 * front * (1. - q.y).powf(0.7))
        });
        for x in [0.08, 0.21, 0.34, 0.66, 0.79, 0.92] {
            crease(
                c,
                v(w * x, h * 0.02),
                v(w * (x + 0.02), h * 0.60),
                14.,
                0.06,
                alpha(tone(p.deep, -0.25), 0.8),
            );
        }
        // Band above the brim, V grows downwards.
        c.rect(v(0., h * 0.70), v(w, h), tone(p.deep, -0.22));
        c.line(&[v(0., h * 0.70), v(w, h * 0.70)], 5., self.ink());
        c.line(
            &[v(0., h * 0.76), v(w, h * 0.76)],
            2.6,
            alpha(p.stitch, 0.9),
        );
        c.line(
            &[v(0., h * 0.95), v(w, h * 0.95)],
            2.6,
            alpha(p.stitch, 0.9),
        );
        c.line(&[v(0., 3.), v(w, 3.)], 7., self.ink());
    }

    fn hat_top(&self, c: &mut Canvas) {
        let p = self.p;
        let light = mix(p.deep, p.cloth, 0.60);
        c.wash(|q, ink| {
            let d = (q - Vec2::splat(0.5)).length() * 2.;
            mix(light, ink, d * d * 0.7)
        });
        let s = c.size;
        c.outline(&ellipse(s * 0.5, s * 0.40), 2.6, alpha(p.stitch, 0.8));
        for k in 0..4 {
            let a = Vec2::from_angle(0.6 + k as f32 * PI * 0.5);
            c.line(
                &[s * 0.5, s * 0.5 + a * s * 0.40],
                2.2,
                alpha(self.ink(), 0.5),
            );
        }
    }

    // Upper face in the first half of V, the shaded underside in the second.
    fn brim(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        let light = mix(p.deep, p.cloth, 0.38);
        c.wash(|q, ink| {
            if q.y > 0.5 {
                tone(p.deep, -0.40)
            } else {
                mix(ink, light, (PI * q.x).sin().max(0.) * q.y * 1.3)
            }
        });
        c.line(&[v(0., h * 0.44), v(w, h * 0.44)], 7., self.ink());
        c.line(
            &[v(0., h * 0.36), v(w, h * 0.36)],
            2.4,
            alpha(p.stitch, 0.8),
        );
    }

    fn crest(&self, c: &mut Canvas) {
        let s = c.size;
        let p = &self.p;
        // The plate is a pentagon with its point at the top.
        let path = [
            v(0.5, 0.0),
            v(1.0, 0.27),
            v(0.80, 1.0),
            v(0.20, 1.0),
            v(0.0, 0.27),
        ];
        c.gild(&rect(Vec2::ZERO, s), |_| p.metal[2]);
        for (k, ink) in [(0.93, p.metal[0]), (0.87, p.metal[1])] {
            let path = path.map(|q| ((q - v(0.5, 0.54)) * k + v(0.5, 0.54)) * s);
            c.gild(&path, |q| {
                let t = q.y / s.y;
                if ink == p.metal[1] {
                    mix(mix(ink, p.metal[0], 0.35), tone(ink, -0.16), t)
                } else {
                    ink
                }
            });
        }
        let place = Place {
            origin: v(0.5, 0.47) * s,
            size: s.x * 0.44,
            angle: 0.,
            flip: false,
        };
        crest(c, place, self.design.pattern, self.ink(), p.metal[0]);
    }

    fn ribbon(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        c.wash(|q, ink| mix(ink, mix(p.deep, p.cloth, 0.75), q.y * 0.8));
        for x in [4., w - 4.] {
            c.line(&[v(x, 0.), v(x, h)], 8., self.ink());
        }
        for x in [13., w - 13.] {
            c.line(&[v(x, 0.), v(x, h)], 2.2, alpha(p.stitch, 0.85));
        }
        crease(
            c,
            v(w * 0.5, 0.),
            v(w * 0.42, h * 0.55),
            20.,
            0.03,
            alpha(self.ink(), 0.45),
        );
        // Metal tip and a stud above it.
        c.gild(&rect(v(0., h * 0.86), v(w, h)), |q| {
            mix(p.metal[0], p.metal[2], (q.x / w) * 0.9)
        });
        c.line(&[v(0., h * 0.86), v(w, h * 0.86)], 5., self.ink());
        for (r, ink) in [(11., self.ink()), (8.5, p.metal[1])] {
            c.gild(&ellipse(v(w * 0.5, h * 0.77), v(r, r)), |_| ink);
        }
        c.gild(&ellipse(v(w * 0.46, h * 0.76), v(3.2, 3.2)), |_| p.metal[0]);
    }

    fn strap(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.p;
        for k in [0.16, 0.84] {
            c.bar(
                v(w * k, -4.),
                v(w * k, h + 4.),
                w * 0.25,
                [p.cream, tone(p.cream, -0.12), tone(p.cream, -0.36)],
            );
        }
        for k in [0.03, 0.31, 0.69, 0.97] {
            c.line(&[v(w * k, 0.), v(w * k, h)], 2.4, self.ink());
        }
    }

    fn tassel(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let t = self.p.tassel;
        c.wash(|q, ink| mix(tone(ink, 0.14), tone(ink, -0.26), q.y));
        for i in 0..13 {
            let x = w * (i as f32 + 0.5) / 13.;
            let ink = if i % 3 == 0 {
                tone(t, 0.26)
            } else {
                tone(t, -0.36)
            };
            let start = h * (0.24 + 0.08 * (i as f32 * 2.3).sin());
            crease(c, v(x, start), v(x, h + 8.), 6., 0., ink);
        }
        c.gild(&rect(v(0., 0.), v(w, h * 0.14)), |q| {
            mix(self.p.metal[0], self.p.metal[2], q.y / (h * 0.14))
        });
        for y in [0.14, 0.20] {
            c.line(&[v(0., h * y), v(w, h * y)], 4., tone(t, -0.6));
        }
    }

    fn bloom(&self, c: &mut Canvas) {
        let s = c.size;
        let b = self.p.bloom;
        // Radial: U around the flower, V from the centre to the petal edge.
        c.wash(|q, _| mix(tone(b, 0.22), tone(b, -0.22), (q.y - 0.12).powf(0.7)));
        for i in 0..5 {
            let x = s.x * (i as f32 + 0.5) / 5.;
            c.stroke(&[(v(x, 0.), 1.7), (v(x, s.y * 0.44), 0.8)], self.p.cream);
            c.fill(&ellipse(v(x, s.y * 0.46), v(2.6, 2.6)), self.p.metal[0]);
            for k in [-1., 1.] {
                c.stroke(
                    &[
                        (v(x + 5.5 * k, s.y * 0.30), 0.4),
                        (v(x + 7.2 * k, s.y * 0.72), 1.3),
                        (v(x + 6.0 * k, s.y * 0.90), 0.3),
                    ],
                    tone(b, -0.42),
                );
            }
        }
        c.rect(v(0., s.y - 7.), s, tone(b, -0.48));
    }

    // Square coat weight: bevelled frame, dark well, hung from one corner.
    fn weight(&self, c: &mut Canvas) {
        let s = c.size;
        let p = &self.p;
        c.gild(&rect(Vec2::ZERO, s), |_| p.metal[2]);
        c.gild(&rect(v(7., 7.), s - v(7., 7.)), |q| {
            let t = (q.x + q.y) / (s.x + s.y);
            if (0.40..0.47).contains(&t) {
                p.metal[0]
            } else {
                mix(tone(p.metal[1], 0.14), tone(p.metal[1], -0.12), t)
            }
        });
        c.outline(&rect(v(13., 13.), s - v(13., 13.)), 2.2, p.metal[0]);
        let r = s.x * 0.27;
        let well: Vec<_> = (0..8)
            .map(|i| s * 0.5 + Vec2::from_angle((i as f32 + 0.5) * TAU / 8.) * r)
            .collect();
        c.fill(&well, self.ink());
        c.outline(&well, 3.4, p.metal[0]);
        let place = Place {
            origin: s * v(0.5, 0.5),
            size: r * 0.72,
            angle: 0.,
            flip: false,
        };
        crest(c, place, self.design.pattern, p.accent, p.metal[2]);
    }

    fn hair_base(&self, c: &mut Canvas, p: &Palette, fade: [f32; 2]) {
        let tips = self.tips;
        c.wash(|q, _| {
            let ink = mix(p.hair_dark, p.hair, (q.y / 0.16).min(1.).powf(0.7));
            let start = fade[1] + (fade[0] - fade[1]) * tips;
            let t = ((q.y - start) / (1.02 - start).max(0.05)).clamp(0., 1.);
            mix(ink, p.hair_tip, t * t * (3. - 2. * t) * (tips * 4.).min(1.))
        });
    }

    // A pale plane with a notched upper edge, repeated as an angel ring.
    fn sheen(c: &mut Canvas, light: Ink, y: f32, height: f32, teeth: usize) {
        let w = c.size.x;
        let ink = light;
        let mut path = Vec::new();
        for i in 0..=teeth * 2 {
            let x = w * (0.10 + 0.80 * i as f32 / (teeth * 2) as f32);
            let up = if i % 2 == 0 { 0.0 } else { 1.0 };
            path.push(v(
                x,
                y + height * (0.34 * up - 0.18 * (i as f32 * 1.7).sin()),
            ));
        }
        for i in (0..=teeth * 2).rev() {
            let x = w * (0.10 + 0.80 * i as f32 / (teeth * 2) as f32);
            let up = if i % 2 == 0 { 0.52 } else { 1.0 };
            path.push(v(x, y + height * (up + 0.13 * (i as f32 * 2.9).sin())));
        }
        c.fill(&path, ink);
    }

    /// A few long planes of light with crisp edges, then thin slits that part
    /// the lock towards its point.
    fn strands(&self, c: &mut Canvas, p: &Palette, planes: &[[f32; 6]], slits: &[[f32; 6]]) {
        let (w, h) = (c.size.x, c.size.y);
        let tips = self.tips;
        let glow = mix(p.hair_tip, hex(0xffffff), 0.12);
        let plain = Place {
            origin: Vec2::ZERO,
            size: 1.,
            angle: 0.,
            flip: false,
        };
        let cut = |[x0, y0, x1, y1, k, bend]: [f32; 6]| {
            let (from, to) = (v(w * x0, h * y0), v(w * x1, h * y1));
            leaf_path(plain, from, to, k / from.distance(to), bend)
        };
        let fade = |y: f32| ((y / h - 0.42) / 0.5).clamp(0., 1.) * tips;
        for &plane in planes {
            c.shape(&cut(plane), |q| {
                alpha(mix(p.hair_light, glow, fade(q.y)), 0.34)
            });
        }
        for &slit in slits {
            c.shape(&cut(slit), |q| {
                alpha(mix(p.hair_dark, tone(p.hair_tip, -0.34), fade(q.y)), 0.85)
            });
        }
    }

    fn fringe(&self, c: &mut Canvas) {
        let h = c.size.y;
        let p = &self.hair;
        self.hair_base(c, p, [0.88, 1.5]);
        self.strands(
            c,
            p,
            &[
                [0.36, 0.16, 0.52, 1.00, 86., 0.05],
                [0.72, 0.30, 0.60, 0.92, 40., -0.04],
            ],
            &[[0.80, 0.34, 0.62, 0.98, 5.5, -0.05]],
        );
        let ring = Tile::Fringe.ring() - 0.045;
        Self::sheen(c, alpha(p.hair_light, 0.42), h * ring, h * 0.09, 3);
        Self::hair_edges(c, p);
    }

    fn hair_edges(c: &mut Canvas, p: &Palette) {
        let (w, h) = (c.size.x, c.size.y);
        let dark = alpha(p.hair_dark, 0.6);
        for (x, k) in [(0., 1.), (w, -1.)] {
            let path = [
                v(x, 0.),
                v(x + 6. * k, h * 0.2),
                v(x + 3. * k, h * 0.5),
                v(x + 6. * k, h * 0.8),
                v(x, h),
            ];
            c.fill(&path, dark);
        }
    }

    fn lock(&self, c: &mut Canvas, p: &Palette, seed: f32) {
        let h = c.size.y;
        self.hair_base(c, p, [0.40, 1.2]);
        let turn = |s: [f32; 6]| {
            if seed > 0. {
                [1. - s[0], s[1], 1. - s[2], s[3], s[4], -s[5]]
            } else {
                s
            }
        };
        let planes = [
            [0.30, 0.02, 0.38, 0.70, 62., 0.03],
            [0.62, 0.28, 0.52, 1.00, 58., -0.03],
        ];
        let slits = [
            [0.76, 0.30, 0.60, 0.99, 6., -0.03],
            [0.26, 0.56, 0.42, 1.00, 5., 0.03],
        ];
        self.strands(c, p, &planes.map(turn), &slits.map(turn));
        let light = alpha(p.hair_light, 0.34);
        let ring = if seed > 0. { Tile::LockB } else { Tile::LockA }.ring();
        Self::sheen(c, light, h * (ring - 0.025), h * 0.05, 3);
        Self::hair_edges(c, p);
    }

    fn cap(&self, c: &mut Canvas) {
        let (w, h) = (c.size.x, c.size.y);
        let p = &self.hair;
        c.wash(|q, _| mix(p.hair, p.hair_dark, 0.50 * q.y * q.y));
        for i in 0..9 {
            let x = w * (i as f32 + 0.5) / 9.;
            crease(
                c,
                v(x, h * 0.10),
                v(x + 8. * (i as f32 * 2.3).sin(), h),
                4.0,
                0.02,
                alpha(p.hair_dark, 0.55),
            );
        }
        Self::sheen(c, alpha(p.hair_light, 0.40), h * 0.42, h * 0.12, 14);
    }

    fn iris(&self, c: &mut Canvas, eye: usize) {
        let s = c.size.x;
        let [deep, body, glow] = self.iris[eye];
        let k = 0.5 * super::eyes::IRIS;
        let at = |x: f32, y: f32| v(0.5 + k * x, 0.5 + k * y) * s;
        let r = |w: f32, h: f32| v(w, h) * (k * s);
        let black = mix(deep, hex(0x12060a), 0.55);
        // The white is a cool grey, so the highlights stay the brightest spot.
        c.fill(&rect(Vec2::ZERO, c.size), hex(0xf3edee));
        c.fill(&ellipse(at(0., 0.), r(1.0, 1.0)), black);
        c.shape(&ellipse(at(0., 0.02), r(0.90, 0.92)), |q| {
            let t = ((q.y / s - 0.5) / k * 0.72 + 0.34).clamp(0., 1.);
            mix(deep, body, t * t * (3. - 2. * t))
        });
        // Lit bowl in the lower half, with a crisp upper lip.
        let bowl: Vec<_> = (0..=40)
            .map(|i| 0.06 + i as f32 / 40. * (PI - 0.12))
            .map(|a| at(0.80 * a.cos(), 0.02 + 0.82 * a.sin()))
            .chain((0..=20).map(|i| {
                let t = 1. - i as f32 / 10.;
                at(-0.80 * t, 0.06 + 0.15 * (1. - t * t))
            }))
            .collect();
        c.shape(&bowl, |q| {
            let t = ((q.y / s - 0.5) / k - 0.05) / 0.75;
            alpha(mix(body, glow, t.clamp(0., 1.)), 0.94)
        });
        c.glow(
            at(0., 0.60),
            r(0.46, 0.34),
            alpha(mix(glow, hex(0xfff2c8), 0.4), 0.70),
        );
        c.fill(
            &ellipse(at(0., 0.63), r(0.46, 0.19)),
            alpha(tone(glow, 0.34), 0.70),
        );
        for i in -3..=3 {
            let a = i as f32 * 0.27;
            let (x, y) = (a.sin(), a.cos());
            c.stroke(
                &[(at(0.42 * x, 0.50 * y), 0.7), (at(0.76 * x, 0.78 * y), 1.7)],
                alpha(body, 0.60),
            );
        }
        // Reflected sky under the lid and two small side lights.
        c.fill(&ellipse(at(0., -0.58), r(0.46, 0.13)), alpha(body, 0.75));
        c.fill(
            &ellipse(at(0., -0.61), r(0.36, 0.07)),
            alpha(mix(body, glow, 0.35), 0.85),
        );
        self.pupil(
            c,
            at(0., -0.02),
            k * s * self.pupil,
            mix(glow, hex(0xfff6e6), 0.90),
            black,
        );
        for (x, y, w, h, a) in [
            (-0.45, -0.40, 0.19, 0.125, -0.55),
            (0.46, 0.46, 0.105, 0.075, -0.5),
            (0.57, 0.25, 0.05, 0.045, 0.),
        ] {
            let path: Vec<_> = ellipse(Vec2::ZERO, r(w, h))
                .into_iter()
                .map(|q| at(x, y) + Vec2::from_angle(a).rotate(q))
                .collect();
            c.fill(&path, hex(0xffffff));
        }
    }

    fn pupil(&self, c: &mut Canvas, center: Vec2, r: f32, light: Ink, dark: Ink) {
        let plain = |x: f32, y: f32| ellipse(center + v(0., 0.02 * r), v(x, y) * r);
        match self.motif {
            Motif::Round => {
                c.fill(&plain(0.42, 0.47), alpha(dark, 0.45));
                return c.fill(&plain(0.35, 0.40), alpha(dark, 0.94));
            }
            Motif::Slit => {
                let edge = |i: i32, k: f32| {
                    let t = i as f32 / 20.;
                    center + v(k * (1. - t * t).powf(0.8), 0.02 + 0.66 * t) * r
                };
                let slit = |k: f32| -> Vec<_> {
                    let back = (-20..=20).rev().map(|i| edge(i, -k));
                    (-20..=20).map(|i| edge(i, k)).chain(back).collect()
                };
                c.fill(&slit(0.23), alpha(dark, 0.45));
                return c.fill(&slit(0.15), alpha(dark, 0.95));
            }
            _ => c.fill(&plain(0.40, 0.44), alpha(dark, 0.50)),
        }
        let around = |n: usize, f: &dyn Fn(f32) -> f32| -> Vec<Vec2> {
            (0..n)
                .map(|i| TAU * i as f32 / n as f32)
                .map(|a| center + v(a.sin(), -a.cos()) * f(a) * r)
                .collect()
        };
        let path = match self.motif {
            Motif::Blossom => around(120, &|a| {
                let petal = (2.5 * a).cos().abs().powf(0.62);
                0.115 + 0.225 * petal
            }),
            Motif::Star => around(8, &|a| {
                if ((a / (PI / 4.)).round() as i32) % 2 == 0 {
                    0.42
                } else {
                    0.105
                }
            }),
            Motif::Diamond => vec![
                center + v(0., -0.42) * r,
                center + v(0.23, 0.) * r,
                center + v(0., 0.42) * r,
                center + v(-0.23, 0.) * r,
            ],
            Motif::Crescent => (0..=30)
                .map(|i| 0.62 + i as f32 / 30. * 4.8)
                .map(|a| center + v(a.cos(), -a.sin()) * 0.32 * r)
                .chain(
                    (0..=30)
                        .rev()
                        .map(|i| 0.92 + i as f32 / 30. * 4.2)
                        .map(|a| center + (v(0.13, 0.) + v(a.cos(), -a.sin()) * 0.25) * r),
                )
                .collect(),
            Motif::Round | Motif::Slit => return,
        };
        c.fill(&path, light);
    }

    fn swatches(&self, c: &mut Canvas) {
        let p = &self.p;
        for d in Dab::ALL {
            let i = d as u32;
            let lo = v((32 * (i % 4)) as f32, (32 * (i / 4)) as f32);
            let area = rect(lo, lo + Vec2::splat(32.));
            let (ink, metal) = match d {
                Dab::Metal => (p.metal[1], true),
                Dab::MetalLight => (p.metal[0], true),
                Dab::MetalDark => (p.metal[2], true),
                Dab::Cloth => (p.cloth, false),
                Dab::Deep => (p.deep, false),
                Dab::Accent => (p.accent, false),
                Dab::Cream => (p.cream, false),
                Dab::Tassel => (p.tassel, false),
                Dab::Twig => (hex(0x4a352b), false),
                Dab::Bloom => (p.bloom, false),
                Dab::Stocking => (p.stocking, false),
                Dab::Lining => (p.lining, false),
            };
            if metal {
                c.gild(&area, |_| ink);
            } else {
                c.fill(&area, ink);
            }
        }
    }
}

/// One part of the atlas, painted on its own.
#[derive(Clone, Copy)]
enum Job {
    Tile(Tile),
    Patch(Patch),
}

impl Job {
    fn area(self) -> [u32; 4] {
        match self {
            Self::Tile(tile) => tile.area(),
            Self::Patch(patch) => patch.area(),
        }
    }
}

impl Atlas {
    /// Changes exactly when the drawing changes: it covers all the paints and
    /// the choice of drawings, whatever settings they came from.
    #[must_use]
    pub fn key(params: &CausalDeformParams) -> u32 {
        let artist = Artist::new(params);
        let paints = [artist.p, artist.hair, artist.streak];
        let inks = paints.iter().flat_map(Palette::inks);
        let hash = inks
            .chain(artist.iris.into_iter().flatten())
            .flatten()
            .chain([
                artist.tips,
                artist.pupil,
                f32::from(artist.design.pattern as u8),
                f32::from(artist.motif as u8),
            ])
            .fold(2_166_136_261, crate::blender_asset::fnv1a_f32);
        params
            .closet()
            .map_or(hash, |closet| closet.paint_key(hash))
    }

    #[must_use]
    pub fn render(params: &CausalDeformParams, size: u32) -> Self {
        let size = size.clamp(128, 4096);
        let scale = size as f32 / UNITS as f32;
        let artist = Artist::new(params);
        let mut rgba8 = vec![0u8; (size * size * 4) as usize];
        let workers = std::thread::available_parallelism()
            .map_or(4, usize::from)
            .min(8);
        let closet = params.closet();
        let mut jobs: Vec<Job> = Tile::ALL
            .into_iter()
            .filter(|tile| closet.is_none() || tile.is_shared())
            .map(Job::Tile)
            .collect();
        if let Some(closet) = closet {
            jobs.extend(Patch::worn(closet).into_iter().map(Job::Patch));
        }
        let wardrobe = closet.map(Wardrobe);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let drawn = std::sync::Mutex::new(Vec::with_capacity(jobs.len()));
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&job) = jobs.get(i) else { break };
                    let [_, _, w, h] = job.area();
                    let size = v(w as f32, h as f32);
                    let c = match (job, &wardrobe) {
                        (Job::Tile(tile), _) => {
                            let mut c = Canvas::new(size, scale, artist.base(tile));
                            artist.draw(tile, &mut c);
                            c
                        }
                        (Job::Patch(patch), Some(wardrobe)) => {
                            let mut c = Canvas::new(size, scale, wardrobe.base(patch));
                            wardrobe.draw(patch, &mut c);
                            c
                        }
                        (Job::Patch(_), None) => continue,
                    };
                    drawn
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((job, c));
                });
            }
        });
        let drawn = drawn
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (job, c) in drawn {
            let [x0, y0, ..] = job.area();
            let (x0, y0) = (
                (x0 as f32 * scale).round() as usize,
                (y0 as f32 * scale).round() as usize,
            );
            let (w, h) = c.pixels();
            for y in 0..h.min(size as usize - y0) {
                for x in 0..w.min(size as usize - x0) {
                    let i = ((y0 + y) * size as usize + x0 + x) * 4;
                    rgba8[i..i + 4].copy_from_slice(&c.byte(x, y));
                }
            }
        }
        Self { size, rgba8 }
    }

    /// One eye with a margin of its white, for models that shift the picture
    /// to look around.
    pub fn eye(params: &CausalDeformParams, eye: usize, size: u32) -> Self {
        let size = size.clamp(64, 4096);
        let artist = Artist::new(params);
        let tile = if eye == 0 { Tile::IrisL } else { Tile::IrisR };
        let [.., w, h] = tile.area();
        let units = v(w as f32, h as f32);
        let mut c = Canvas::new(
            units,
            super::eyes::PICTURE * size as f32 / units.x,
            artist.base(tile),
        );
        artist.draw(tile, &mut c);
        let (w, h) = c.pixels();
        let margin = (size as usize - w) / 2;
        let inside = |k: u32, n: usize| (k as usize).saturating_sub(margin).min(n - 1);
        let rgba8 = (0..size * size)
            .flat_map(|i| c.byte(inside(i % size, w), inside(i / size, h)))
            .collect();
        Self { size, rgba8 }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Pattern, Scheme};
    use super::*;

    #[test]
    fn tiles_stay_inside_the_atlas_without_overlap() {
        for (i, a) in Tile::ALL.iter().enumerate() {
            let [x, y, w, h] = a.area();
            assert!(x + w <= UNITS && y + h <= UNITS, "{a:?}");
            for b in &Tile::ALL[..i] {
                let [p, q, r, s] = b.area();
                let apart = x + w <= p || p + r <= x || y + h <= q || q + s <= y;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
            for corner in [a.uv(-1., -1.), a.uv(2., 2.)] {
                let px = corner * UNITS as f32;
                assert!(px.x > x as f32 && px.x < (x + w) as f32);
                assert!(px.y > y as f32 && px.y < (y + h) as f32);
            }
        }
    }

    #[test]
    fn every_choice_repaints_the_atlas_and_only_metal_is_polished() {
        let base = CausalDeformParams::illustrated(Scheme::Peony);
        let first = Atlas::render(&base, 256);
        assert_eq!(
            first,
            Atlas::render(&base, 256),
            "drawing must be repeatable"
        );
        let mut seen = vec![(Atlas::key(&base), first.clone())];
        let mut check = |p: &CausalDeformParams| {
            let next = (Atlas::key(p), Atlas::render(p, 256));
            for old in &seen {
                assert_ne!(old.0, next.0);
                assert_ne!(old.1, next.1);
            }
            seen.push(next);
        };
        for scheme in [Scheme::Lotus, Scheme::Iris, Scheme::Maple] {
            let mut p = base.clone();
            p.design.cloth = scheme;
            check(&p);
            p.design.cloth = Scheme::Peony;
            p.design.hair = scheme;
            check(&p);
        }
        for pattern in [Pattern::Lotus, Pattern::Cloud] {
            let mut p = base.clone();
            p.design.pattern = pattern;
            check(&p);
        }
        for motif in Motif::ALL.into_iter().filter(|&m| m != base.motif) {
            let mut p = base.clone();
            p.motif = motif;
            check(&p);
        }
        let mut p = base.clone();
        p.design.tips = 0.;
        check(&p);
        let polish = |uv: Vec2| {
            let q = uv * first.size as f32;
            first.rgba8[((q.y as u32 * first.size + q.x as u32) * 4 + 3) as usize]
        };
        assert_eq!(polish(Dab::Metal.uv()), 255);
        assert_eq!(polish(Dab::Cloth.uv()), 0);
        assert_eq!(polish(Tile::LockA.uv(0.5, 0.5)), 0);
    }
}
