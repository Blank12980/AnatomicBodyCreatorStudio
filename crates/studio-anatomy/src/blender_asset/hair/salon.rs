//! The hair designer. Fringe, sides and back are chosen on their own and
//! shaped by a few measures. All of it is laid over the measured skull, so
//! any combination fits any face.
use super::super::couture::closet::dye;
use super::super::couture::{Dab, Tile};
use super::super::{smoothstep01, CausalDeformParams, Vec3};
use super::locks::{centreline, Clump, Cut, Hold, HEAD, STEPS};
use super::relief::{axis, Relief};
use super::skull::{angles, ray, Skull};
use super::Zone;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Bangs {
    /// Combed back from the forehead.
    Open,
    /// An even line over the brows.
    Blunt,
    /// Two curtains that leave the forehead free.
    Curtain,
    /// One sweep from the parting to the other side.
    #[default]
    Swept,
    /// Pointed locks of uneven length, the longest between the eyes.
    Pointed,
    /// Thin strands that let the forehead show.
    Airy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Sides {
    None,
    /// Tapering locks in front of the ears.
    #[default]
    Locks,
    /// Wide locks with a straight cut.
    Hime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Back {
    Crop,
    #[default]
    Bob,
    Layers,
    Long,
    Ponytail,
    LowTail,
    Braid,
    TwinTails,
    Buns,
}

impl Bangs {
    pub const ALL: [Self; 6] = [
        Self::Open,
        Self::Blunt,
        Self::Curtain,
        Self::Swept,
        Self::Pointed,
        Self::Airy,
    ];
}

impl Sides {
    pub const ALL: [Self; 3] = [Self::None, Self::Locks, Self::Hime];
}

impl Back {
    pub const ALL: [Self; 9] = [
        Self::Crop,
        Self::Bob,
        Self::Layers,
        Self::Long,
        Self::Ponytail,
        Self::LowTail,
        Self::Braid,
        Self::TwinTails,
        Self::Buns,
    ];

    /// Hair that is gathered at a tie leaves the neck free.
    #[must_use]
    pub fn is_tied(self) -> bool {
        matches!(
            self,
            Self::Ponytail | Self::LowTail | Self::Braid | Self::TwinTails | Self::Buns
        )
    }
}

/// One setting of a [`HairDesign`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HairMeasure {
    Fringe,
    Temples,
    Length,
    Volume,
    Wave,
    Curl,
    Parting,
    Chunk,
    Point,
    Ahoge,
    Fade,
    Streaks,
}

impl HairMeasure {
    pub const ALL: [Self; 12] = [
        Self::Fringe,
        Self::Temples,
        Self::Length,
        Self::Volume,
        Self::Wave,
        Self::Curl,
        Self::Parting,
        Self::Chunk,
        Self::Point,
        Self::Ahoge,
        Self::Fade,
        Self::Streaks,
    ];
}

/// Ready hairstyles to start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Haircut {
    Pixie,
    SleekBob,
    Wolf,
    Hime,
    Waves,
    HighTail,
    Braid,
    TwinTails,
}

impl Haircut {
    pub const ALL: [Self; 8] = [
        Self::Pixie,
        Self::SleekBob,
        Self::Wolf,
        Self::Hime,
        Self::Waves,
        Self::HighTail,
        Self::Braid,
        Self::TwinTails,
    ];
}

/// One hairstyle. Shares run from 0 to 1, signed values from -1 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HairDesign {
    pub bangs: Bangs,
    pub sides: Sides,
    pub back: Back,
    /// Length of the fringe, signed.
    pub fringe: f32,
    /// Length of the locks in front of the ears.
    pub temples: f32,
    /// Length of the back or of the tails.
    pub length: f32,
    pub volume: f32,
    /// Waves along the free part.
    pub wave: f32,
    /// Ends turned towards the neck or away from it, signed.
    pub curl: f32,
    /// Side of the parting, signed.
    pub parting: f32,
    /// From many fine locks to a few wide ones.
    pub chunk: f32,
    /// From a straight cut to long points.
    pub point: f32,
    /// Size of the lone lock on the crown.
    pub ahoge: f32,
    /// Colour of the ends in linear light, and how far it reaches.
    pub tip_color: [f32; 3],
    pub fade: f32,
    /// Share of the locks in the colour of the ends.
    pub streaks: f32,
}

impl Default for HairDesign {
    fn default() -> Self {
        Self {
            bangs: Bangs::Swept,
            sides: Sides::Locks,
            back: Back::Bob,
            fringe: 0.0,
            temples: 0.16,
            length: 0.35,
            volume: 0.5,
            wave: 0.0,
            curl: 0.45,
            parting: 0.35,
            chunk: 0.5,
            point: 0.7,
            ahoge: 0.0,
            tip_color: [0.26, 0.05, 0.07],
            fade: 0.0,
            streaks: 0.0,
        }
    }
}

impl HairDesign {
    pub const CROP: u8 = 1;
    pub const BOB: u8 = 2;
    pub const LONG: u8 = 3;

    /// Colours offered next to the free sliders, linear.
    pub const DYES: [[f32; 3]; 12] = [
        dye(0x1c1a22),
        dye(0x3d2c28),
        dye(0x6d4a39),
        dye(0xa97b52),
        dye(0xe2c08c),
        dye(0xf0ebe4),
        dye(0xa7b4c8),
        dye(0x8f3a38),
        dye(0xdb8296),
        dye(0x7f67bd),
        dye(0x3f72b8),
        dye(0x3f9c8f),
    ];

    /// The three ready cuts that need no settings.
    #[must_use]
    pub fn ready(style: u8) -> Self {
        match style {
            Self::CROP => Self {
                bangs: Bangs::Pointed,
                sides: Sides::None,
                back: Back::Crop,
                temples: 0.0,
                volume: 0.6,
                curl: -0.2,
                chunk: 0.45,
                ..Self::default()
            },
            Self::LONG => Self {
                back: Back::Long,
                temples: 0.55,
                length: 0.45,
                curl: 0.0,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }

    #[must_use]
    pub fn haircut(kind: Haircut) -> Self {
        let plain = Self::default();
        match kind {
            Haircut::Pixie => Self {
                bangs: Bangs::Swept,
                sides: Sides::None,
                back: Back::Crop,
                fringe: -0.15,
                temples: 0.0,
                volume: 0.55,
                curl: 0.1,
                chunk: 0.35,
                point: 0.8,
                ..plain
            },
            Haircut::SleekBob => Self {
                bangs: Bangs::Blunt,
                sides: Sides::Hime,
                back: Back::Bob,
                temples: 0.2,
                length: 0.4,
                volume: 0.35,
                curl: 0.6,
                parting: 0.0,
                chunk: 0.6,
                point: 0.15,
                ..plain
            },
            Haircut::Wolf => Self {
                bangs: Bangs::Curtain,
                back: Back::Layers,
                temples: 0.3,
                length: 0.5,
                volume: 0.8,
                wave: 0.25,
                curl: -0.45,
                parting: 0.0,
                chunk: 0.4,
                point: 0.9,
                ..plain
            },
            Haircut::Hime => Self {
                bangs: Bangs::Blunt,
                sides: Sides::Hime,
                back: Back::Long,
                temples: 0.35,
                length: 0.7,
                volume: 0.35,
                curl: 0.0,
                parting: 0.0,
                chunk: 0.65,
                point: 0.1,
                ..plain
            },
            Haircut::Waves => Self {
                bangs: Bangs::Curtain,
                back: Back::Long,
                temples: 0.6,
                length: 0.55,
                volume: 0.7,
                wave: 0.7,
                curl: 0.2,
                parting: 0.2,
                point: 0.8,
                ..plain
            },
            Haircut::HighTail => Self {
                back: Back::Ponytail,
                temples: 0.35,
                length: 0.6,
                wave: 0.15,
                curl: 0.0,
                ..plain
            },
            Haircut::Braid => Self {
                bangs: Bangs::Airy,
                back: Back::Braid,
                temples: 0.4,
                length: 0.6,
                curl: 0.0,
                chunk: 0.4,
                ..plain
            },
            Haircut::TwinTails => Self {
                bangs: Bangs::Pointed,
                back: Back::TwinTails,
                temples: 0.3,
                length: 0.8,
                wave: 0.15,
                curl: 0.0,
                parting: 0.0,
                ahoge: 0.5,
                ..plain
            },
        }
    }

    pub fn measure(&mut self, what: HairMeasure) -> &mut f32 {
        match what {
            HairMeasure::Fringe => &mut self.fringe,
            HairMeasure::Temples => &mut self.temples,
            HairMeasure::Length => &mut self.length,
            HairMeasure::Volume => &mut self.volume,
            HairMeasure::Wave => &mut self.wave,
            HairMeasure::Curl => &mut self.curl,
            HairMeasure::Parting => &mut self.parting,
            HairMeasure::Chunk => &mut self.chunk,
            HairMeasure::Point => &mut self.point,
            HairMeasure::Ahoge => &mut self.ahoge,
            HairMeasure::Fade => &mut self.fade,
            HairMeasure::Streaks => &mut self.streaks,
        }
    }

    /// Whether this cut has hair that the setting changes.
    #[must_use]
    pub fn answers_to(&self, what: HairMeasure) -> bool {
        let fringe = self.bangs != Bangs::Open;
        let front = self.sides != Sides::None;
        // A braid and buns are wound up to their ends.
        let wound = matches!(self.back, Back::Braid | Back::Buns);
        match what {
            HairMeasure::Fringe => fringe,
            HairMeasure::Temples => front,
            HairMeasure::Length => self.back != Back::Buns,
            HairMeasure::Wave => front || !wound,
            HairMeasure::Curl => self.sides == Sides::Locks || !wound,
            HairMeasure::Parting => fringe || front || !self.back.is_tied(),
            HairMeasure::Chunk => fringe || !self.back.is_tied(),
            HairMeasure::Point => fringe || self.sides == Sides::Locks || !wound,
            HairMeasure::Volume | HairMeasure::Ahoge | HairMeasure::Fade | HairMeasure::Streaks => {
                true
            }
        }
    }

    /// Whether the locks are cut like another design, whatever the colours.
    #[must_use]
    pub fn cut_like(&self, other: &Self) -> bool {
        Self {
            streaks: other.streaks,
            ..self.shape()
        } == other.shape()
    }

    /// The settings that shape the locks, within their limits. Colours are
    /// painted and leave the cut alone.
    pub(super) fn shape(mut self) -> Self {
        for v in [
            &mut self.temples,
            &mut self.length,
            &mut self.volume,
            &mut self.wave,
            &mut self.chunk,
            &mut self.point,
            &mut self.ahoge,
            &mut self.streaks,
        ] {
            *v = v.clamp(0.0, 1.0);
        }
        for v in [&mut self.fringe, &mut self.curl, &mut self.parting] {
            *v = v.clamp(-1.0, 1.0);
        }
        (self.tip_color, self.fade) = ([0.0; 3], 0.0);
        self
    }

    /// Every choice as a number, for change detection.
    #[must_use]
    pub fn values(&self) -> [f32; 18] {
        let [r, g, b] = self.tip_color;
        [
            f32::from(self.bangs as u8),
            f32::from(self.sides as u8),
            f32::from(self.back as u8),
            self.fringe,
            self.temples,
            self.length,
            self.volume,
            self.wave,
            self.curl,
            self.parting,
            self.chunk,
            self.point,
            self.ahoge,
            r,
            g,
            b,
            self.fade,
            self.streaks,
        ]
    }
}

impl CausalDeformParams {
    /// Hair cut by the settings in `hair`.
    pub const DESIGNED_HAIR: u8 = 5;

    /// The design behind the worn style. The illustrated cut has none.
    #[must_use]
    pub fn hair_design(&self) -> HairDesign {
        match self.hair_style {
            Self::DESIGNED_HAIR => self.hair,
            style => HairDesign::ready(style),
        }
    }
}

/// A number between -1 and 1 that is always the same for the same place.
fn chance(i: usize, seed: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 32767.5 - 1.0
}

fn curve(points: &[(f32, f32)], x: f32) -> f32 {
    let k = points
        .windows(2)
        .position(|w| x <= w[1].0)
        .unwrap_or(points.len() - 2);
    let [(a, y0), (b, y1)] = [points[k], points[k + 1]];
    y0 + (y1 - y0) * smoothstep01((x - a) / (b - a))
}

/// Angle from the crown at which hair begins, by the angle from the face.
const HAIRLINE: [(f32, f32); 9] = [
    (0.0, 60.0),
    (28.0, 60.0),
    (48.0, 66.0),
    (62.0, 80.0),
    (76.0, 93.0),
    (96.0, 99.0),
    (120.0, 118.0),
    (150.0, 133.0),
    (180.0, 137.0),
];

/// Uneven widths look cut by hand, even ones like a comb.
const WIDTHS: [f32; 7] = [1.18, 0.82, 1.06, 0.72, 1.22, 0.92, 1.08];

/// A lock drawn over the face: half-width, distance from the hair volume and
/// the path as width and height over the eyes. Millimetres on the female canon.
type Stroke = (f32, f32, [(f32, f32); 5]);

/// One lock of the back.
#[derive(Clone, Copy)]
struct Fall {
    /// Angle from the face and the arc to the next lock, degrees.
    yaw: f32,
    spread: f32,
    /// Over the hair volume, millimetres.
    lift: f32,
    /// Height of the end over the eyes, and that of the longest layer there,
    /// millimetres.
    end: f32,
    lowest: f32,
    /// How far the end turns to the neck.
    curl: f32,
    /// On which side of the middle lock it lies, from there towards the face.
    side: f32,
    layer: usize,
    k: usize,
}

struct Salon<'a> {
    cut: &'a mut Cut,
    skull: &'a Skull,
    d: HairDesign,
    /// Whorl on the back of the crown.
    whorl: Vec3,
    /// Size of the head next to the female canon.
    unit: f32,
    /// Half-axes of the hair volume.
    hull: Vec3,
}

pub(super) fn cut(cut: &mut Cut, skull: &Skull, design: HairDesign) {
    let d = design.shape();
    let whorl = ray(180.0 - 40.0 * d.parting, 16.0);
    let breadth = 0.483 * (skull.at(90.0, 75.0) + skull.at(270.0, 75.0));
    let depth = 0.5 * (skull.at(0.0, 80.0) + skull.at(180.0, 80.0));
    // Tied hair lies closer to the head, and the front follows it.
    let loose = if d.back.is_tied() { 0.62 } else { 1.0 };
    let fluff = (6.0 + 22.0 * d.volume) * loose;
    let hull = Vec3::new(
        breadth + 2.0 + fluff,
        skull.at(0.0, 0.0) + 5.0 + 0.6 * fluff,
        depth + 0.45 * fluff,
    );
    let mut salon = Salon {
        cut,
        skull,
        d,
        whorl,
        unit: breadth / 79.0,
        hull,
    };
    salon.cap();
    match d.back {
        Back::Crop | Back::Bob | Back::Layers | Back::Long => salon.loose(),
        Back::Ponytail => salon.gather(&[(180.0, 52.0)]),
        Back::LowTail | Back::Braid => salon.gather(&[(180.0, 118.0)]),
        Back::TwinTails => salon.gather(&[(118.0, 58.0), (-118.0, 58.0)]),
        Back::Buns => salon.gather(&[(138.0, 42.0), (-138.0, 42.0)]),
    }
    salon.sides();
    salon.bangs();
    salon.ahoge();
}

impl Salon<'_> {
    /// Way over the scalp between two directions.
    fn arc(&self, from: Vec3, to: Vec3, s: f32, lift: f32) -> Vec3 {
        self.skull.over(slerp(from, to, s), lift)
    }

    /// A point of the hair volume, never closer to the skin than a lock.
    fn shell(&self, d: Vec3, lift: f32) -> Vec3 {
        let d = d.normalize_or(Vec3::Y);
        let (yaw, polar) = angles(d);
        let volume = 1.0 / (d / self.hull).length() + lift;
        d * volume.max(self.skull.at(yaw, polar) + 3.0 + 0.3 * lift)
    }

    /// The hair volume seen from the front, at a width and a height. Below
    /// the brows it leans in to the cheeks.
    fn veil(&self, x: f32, y: f32, lift: f32) -> Vec3 {
        let r = self.hull + Vec3::splat(lift);
        let up = (y.max(0.0) / r.y).min(0.995);
        let side = (x / r.x).clamp(-0.98, 0.98);
        let z = r.z * (1.0 - (up * up + side * side).min(0.985)).sqrt();
        let below = ((self.up(40.0) - y) / self.unit).max(0.0);
        let free = z - 0.0036 * below * below * self.unit;
        let skin = if x.abs() < 60.0 * self.unit {
            self.skull.ahead(x, y, 3.0 + 0.3 * lift).z
        } else {
            0.0
        };
        Vec3::new(x, y, free.max(skin))
    }

    /// Height over the eyes, millimetres.
    fn up(&self, mm: f32) -> f32 {
        self.skull.eyes + mm * self.unit
    }

    /// A streak takes the colour of the ends.
    fn tile(&self, plain: Tile, i: usize, seed: u32) -> Tile {
        let streak = 0.5 + 0.5 * chance(i, seed) < self.d.streaks;
        if streak {
            Tile::LockB
        } else {
            plain
        }
    }

    /// Length share at which locks begin to run to a point, and what is left
    /// of the width at the end.
    fn tip(&self, taper: f32) -> (f32, f32) {
        let p = self.d.point;
        (
            taper + 0.30 * (0.7 - p),
            0.85 * (1.0 - p / 0.7).max(0.0).powf(1.4),
        )
    }

    /// The layer of hair under all locks. Loose hair fills the volume at the
    /// crown, so the locks leave it without a step. Tied hair lies flat.
    fn under(&self, d: Vec3) -> Vec3 {
        let d = d.normalize_or(Vec3::Y);
        let (yaw, polar) = angles(d);
        let skin = self.skull.at(yaw, polar);
        let t = polar / curve(&HAIRLINE, yaw.abs());
        let mut lift = 2.4 - 1.2 * t * t;
        if !self.d.back.is_tied() {
            let full = 1.0 / (d / self.hull).length() - 5.0 - skin;
            lift += (full - lift).max(0.0) * (1.0 - smoothstep01((t - 0.30) / 0.55));
        }
        d * (skin + lift)
    }

    fn cap(&mut self) {
        const ROWS: u32 = 15;
        let bare = self.d.back.is_tied() || self.d.bangs == Bangs::Open;
        let shade = if bare { 0.94 } else { 0.86 };
        let mut rows = Vec::new();
        for j in 0..=ROWS {
            for i in 0..=72 {
                let yaw = 5.0 * i as f32 - 180.0;
                let t = (j as f32 / (ROWS - 1) as f32).min(1.0);
                let d = ray(yaw, 0.05 + t * curve(&HAIRLINE, yaw.abs()));
                // The last row is a wall. It meets the skin at a clean line.
                rows.push(if j == ROWS {
                    self.skull.over(d, -3.0)
                } else {
                    self.under(d)
                });
            }
        }
        self.cut.sheet(ROWS, 72, |j, i| {
            let t = (j as f32 / (ROWS - 1) as f32).min(1.0);
            let p = rows[(j * 73 + i) as usize];
            (p, Tile::Cap.uv(i as f32 / 72.0, t), shade)
        });
    }

    /// Where a lock comes out from under its neighbours.
    fn root(&self, d: Vec3) -> Vec3 {
        let p = self.under(d);
        p - p.normalize_or(Vec3::Y) * 5.0
    }

    /// Short hair on the neck: a smooth layer with a thickness, cut into soft
    /// points along the hairline.
    fn nape(&mut self) {
        const COLS: u32 = 72;
        const ROWS: u32 = 8;
        const REACH: f32 = 96.0;
        let skull = self.skull;
        // Down the outside, around the cut edge and up the inside.
        self.cut.sheet(2 * ROWS + 1, COLS, |j, i| {
            let inside = j > ROWS;
            let t = if inside { 2 * ROWS + 1 - j } else { j } as f32 / ROWS as f32;
            let u = i as f32 / COLS as f32;
            let around = REACH * (2.0 * u - 1.0);
            let yaw = 180.0 + around;
            // Points of uneven width and length.
            let place = 9.0 * u + 0.22 * (TAU * 2.0 * u + 0.6).sin();
            let tooth = 1.0 - (2.0 * place.fract() - 1.0).abs();
            let long = 5.0 + 1.6 * (2.4 * place.floor()).sin();
            let end = curve(&HAIRLINE, 180.0 - around.abs()) - 1.0 + long * tooth.powf(0.75);
            let start = 62.0;
            let lift = 2.6 - if inside { 5.0 } else { 0.8 * t };
            (
                skull.over(ray(yaw, start + (end - start) * t), lift),
                Tile::Cap.uv(u, 0.30 + 0.62 * t),
                if inside { 0.62 } else { 0.92 },
            )
        });
    }

    /// Loose hair from ear to ear around the back of the head.
    fn loose(&mut self) {
        let d = self.d;
        // From the back of the head towards the face.
        type End = fn(&HairDesign, f32) -> f32;
        // First angle from the face, locks, lift, end by the share of the way
        // to the back, and curl.
        let rows: &[(f32, f32, f32, End, f32)] = match d.back {
            Back::Crop => &[
                (
                    74.0,
                    11.0,
                    0.0,
                    |d, b| -4.0 - 74.0 * (d.length - 0.35) - 30.0 * b,
                    0.55,
                ),
                (
                    70.0,
                    8.0,
                    6.0,
                    |d, b| 22.0 - 60.0 * (d.length - 0.35) - 12.0 * b,
                    0.30,
                ),
            ],
            Back::Bob => &[
                (
                    96.0,
                    8.0,
                    -7.0,
                    |d, _| -64.0 - 60.0 * (d.length - 0.35),
                    0.8,
                ),
                (
                    72.0,
                    11.0,
                    0.0,
                    |d, b| -80.0 - 60.0 * (d.length - 0.35) + 14.0 * b,
                    1.0,
                ),
                (
                    80.0,
                    6.0,
                    4.0,
                    |d, b| -60.0 - 50.0 * (d.length - 0.35) + 8.0 * b,
                    0.9,
                ),
            ],
            Back::Layers => &[
                (
                    86.0,
                    8.0,
                    -6.0,
                    |d, b| -120.0 - 110.0 * d.length - 26.0 * b,
                    0.6,
                ),
                (
                    72.0,
                    9.0,
                    0.0,
                    |d, b| -92.0 - 80.0 * d.length - 10.0 * b,
                    0.9,
                ),
                (
                    78.0,
                    7.0,
                    5.0,
                    |d, b| -58.0 - 44.0 * d.length - 6.0 * b,
                    0.8,
                ),
            ],
            _ => &[
                (
                    80.0,
                    8.0,
                    -5.0,
                    |d, b| -190.0 - 440.0 * d.length - 26.0 * b,
                    0.7,
                ),
                (
                    76.0,
                    8.0,
                    1.0,
                    |d, b| -165.0 - 390.0 * d.length - 34.0 * b,
                    1.0,
                ),
                (
                    82.0,
                    5.0,
                    6.0,
                    |d, b| -110.0 - 250.0 * d.length - 20.0 * b,
                    0.8,
                ),
            ],
        };
        if d.back == Back::Crop {
            self.nape();
        }
        // Hair that is cut off straight has one length, its layers do not show.
        let one = match d.back {
            Back::Layers => 0.0,
            _ => (self.tip(0.0).1 / 0.6).min(1.0),
        };
        let mut pile = Pile::default();
        for (layer, &(first, count, lift, end, curl)) in rows.iter().enumerate() {
            let count = (count * (1.35 - 0.7 * d.chunk)).round().max(4.0) as usize;
            let width = |k: usize| WIDTHS[(k + 3 * layer) % WIDTHS.len()];
            let whole: f32 = (0..count).map(width).sum();
            let arc = 360.0 - 2.0 * first;
            let mut turn = first;
            let places = (0..count).map(|k| {
                let spread = arc * width(k) / whole;
                turn += spread;
                [turn - 0.5 * spread, spread]
            });
            let places: Vec<_> = places.collect();
            let aside = |k: usize| (places[k][0] - 180.0).abs();
            // The lock in the middle comes last and lies on all others.
            let mut order: Vec<usize> = (0..count).collect();
            order.sort_by(|&a, &b| aside(b).total_cmp(&aside(a)));
            let middle = order[count - 1];
            pile.beside = Relief::default();
            for k in order {
                let [yaw, spread] = places[k];
                let behind = 0.5 - 0.5 * yaw.to_radians().cos();
                let uneven = chance(k, 32 + 7 * layer as u32);
                // Every other lock is cut shorter, the top layer most of all.
                let step = [5.0, 9.0, 20.0][layer] * (k % 2) as f32;
                let long = if d.back == Back::Long { 2.0 } else { 1.0 };
                let ends = rows.iter().map(|row| (row.3)(&d, behind));
                let lowest = ends.fold(f32::MAX, f32::min);
                let end = end(&d, behind) + step * long;
                let end = end + (lowest - end) * one;
                let uneven = uneven * (1.0 - 0.85 * one);
                let lock = Fall {
                    yaw,
                    spread,
                    lift: lift + 1.2 * uneven,
                    end: end + 0.055 * (end - 60.0) * uneven,
                    lowest,
                    curl: curl * d.curl,
                    side: (k as f32 - middle as f32).clamp(-1.0, 1.0),
                    layer,
                    k,
                };
                let start = self.cut.indices.len();
                self.back_lock(lock, &pile);
                pile.beside.add(self.cut, start);
            }
            pile.below.merge(&pile.beside);
        }
    }

    fn back_lock(&mut self, lock: Fall, pile: &Pile) {
        let d = self.d;
        let Fall { yaw, layer, k, .. } = lock;
        let seed = 31 + 7 * layer as u32;
        let [a, c] = [chance(k, seed), chance(k, seed + 2)];
        let around = yaw.to_radians();
        let out = Vec3::new(around.sin(), 0.0, around.cos());
        let along = Vec3::new(out.z, 0.0, -out.x);
        // Neighbours leave the whorl side by side.
        let root = (self.whorl + 0.12 * ray(yaw, 90.0)).normalize();
        let to = ray(yaw, 90.0);
        let end = self.up(lock.end);
        // A lock bends to one side and back again.
        let gesture = |u: f32| 5.0 * a * (PI * u).sin();
        let mut points = vec![self.root(root)];
        let short = d.back == Back::Crop;
        let on_head = if short { 0.80 } else { 1.0 };
        // Half of the arc to the next lock and a generous overlap.
        let wide = self.shell(slerp(root, to, on_head), lock.lift);
        let gap = wide.with_y(0.0).length() * lock.spread.to_radians();
        let mut shape = Clump::new(self.tile(Tile::LockA, k, seed + 3), 0.66 * gap + 2.0);
        // A wide lock is a plate and not a cushion.
        shape.depth = 1.8 + 6.5 * (1.0 - (-0.026 * shape.width).exp());
        // Short hair has no room to fall in waves, so it bends on the head. A
        // wide lock bends less.
        let bend = |step: f32| {
            let phase = 1.9 * step + 0.45 * k as f32 + 1.9 * layer as f32;
            let size = 11.0 * d.wave * (20.0 / lock.spread).min(1.0);
            if short {
                size * phase.sin()
            } else {
                0.0
            }
        };
        for (i, (s, rise)) in [(0.30, 0.55), (0.64, 1.0), (1.0, 1.0)].iter().enumerate() {
            let lift = lock.lift * rise - 3.0 * (1.0 - rise);
            let aside = along * (s * bend(i as f32) / self.hull.y);
            let way = slerp(root, to, s * on_head) + aside;
            points.push(self.shell(way, lift));
        }
        let edge = points[3];
        let drop = (edge.y - end).max(10.0 * self.unit);
        let mut pinned = 0.52;
        match d.back {
            Back::Crop => {
                // The ends stand off the head a little, or lie close to it. A
                // short way leaves no room for a deep bend.
                let room = (drop / (50.0 * self.unit)).min(1.0);
                for (u, close) in [(0.5, 0.55), (1.0, 0.0)] {
                    let q = Vec3::new(edge.x, edge.y - drop * u, edge.z);
                    let near = self.skull.over(q, 3.0);
                    let far = self.shell(q, lock.lift);
                    let flick = (0.5 - 0.9 * lock.curl * u).clamp(0.0, 1.3);
                    let p = near.lerp(far, close + (1.0 - close) * flick);
                    let p = far + (p - far).clamp_length_max(0.6 * drop * u);
                    let swing = bend(2.0) + (bend(2.0 + 2.0 * u) - bend(2.0)) * room;
                    let aside = (gesture(u) + 7.0 * c * u) * room + swing;
                    points.push(p + along * aside);
                }
                pinned = 0.60;
            }
            Back::Bob | Back::Layers => {
                // A bob turns in to the neck as one, so a shorter layer has
                // less of the bend. In a layered cut every end has its own.
                let (tuck, turn, whole) = if d.back == Back::Bob {
                    (9.0, 34.0, drop.max(edge.y - self.up(lock.lowest)))
                } else {
                    (0.0, 36.0, drop)
                };
                for i in 1..=4 {
                    let u = i as f32 / 4.0;
                    let bulge = 5.0 * (PI * u).sin() * (0.4 + d.volume);
                    let bend = (u * drop / whole).powi(3) * (1.0 + 0.2 * c);
                    let curl = -(tuck + turn * lock.curl) * bend;
                    let (x, z) = self.wave(u * drop, k, layer);
                    let side = along * (x + gesture(u) + 5.0 * c * u * u);
                    points.push(edge + out * (bulge + curl + z) + side - Vec3::Y * (drop * u));
                }
            }
            _ => {
                // Behind the shoulders to the back, where the locks lie side
                // by side. Towards the ends they gather a little.
                let across = (yaw - 180.0) / 104.0;
                let line = |fall: f32| {
                    let x = [(0.0, 84.0), (170.0, 99.0), (330.0, 100.0), (600.0, 82.0)];
                    let z = [(0.0, 104.0), (170.0, 118.0), (330.0, 126.0), (600.0, 118.0)];
                    let front = curve(&[(0.0, 80.0), (170.0, 40.0), (330.0, 26.0)], fall);
                    let mm = fall / self.unit;
                    Vec3::new(
                        -across * curve(&x, mm),
                        0.0,
                        across * across * front - curve(&z, mm) - 0.8 * lock.lift,
                    ) * self.unit
                };
                for u in [0.13, 0.30, 0.53, 0.77, 1.0] {
                    let fall = drop * u;
                    let sweep = smoothstep01(fall / (130.0 * self.unit));
                    let (x, z) = self.wave(fall, k, layer);
                    let curl = 26.0 * lock.curl * f32::powi(u, 6);
                    let at = edge.with_y(0.0).lerp(line(fall), sweep);
                    let side = x + 2.0 * gesture(u) - 6.0 * across * lock.curl * f32::powi(u, 6);
                    points.push(at + Vec3::new(side, edge.y - fall, curl - z));
                }
                pinned = 0.24;
            }
        }
        shape.layer = layer as u8;
        shape.shade = 0.88 + 0.05 * layer as f32 + 0.03 * c;
        shape.flip = (k + layer) % 2 == 0;
        let long = matches!(d.back, Back::Long);
        (shape.taper, shape.blunt) = self.tip(if long { 0.70 } else { 0.56 } - 0.05 * a);
        if long {
            shape.wrap = [HEAD, 170.0];
            shape.face = (-35.0, 130.0);
        }
        // Neighbours part on the way from the whorl. However long they are,
        // they have to close the head.
        let whole: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        shape.full = shape.full.min(80.0 * self.unit / whole);
        if long {
            // Behind the back they move closer together than on the head: a
            // millimetre for each degree.
            let over_head = whole - drop;
            let close = 0.98 * self.unit * lock.spread / gap;
            shape.narrow = [
                over_head / whole,
                (over_head + 120.0 * self.unit) / whole,
                close.min(1.0),
            ];
        }
        shape.shine = 72.0;
        // On the back a lock turns its flat side to the body, or the edges of
        // the outer ones would cut into the shoulders.
        let hang = if long {
            Vec3::new(0.5 * out.x, 0.0, out.z.min(0.0) - 0.7)
        } else {
            out.with_z(out.z - 0.2)
        };
        let points = pile.lay(&points, hang, &mut shape, lock.side);
        self.cut
            .clump(Hold::Loose(Zone::Back, pinned), &points, hang, shape);
    }

    /// Sideways and outward offset of a wavy lock after a way of `mm`.
    fn wave(&self, mm: f32, k: usize, layer: usize) -> (f32, f32) {
        let ease = if self.d.back == Back::Long {
            150.0
        } else {
            90.0
        };
        let start = smoothstep01((mm - 10.0) / ease);
        let size = 15.0 * self.d.wave * start;
        // Locks side by side run almost in step. They rise and fall together,
        // or they would pass through each other.
        let turn = TAU * mm / (150.0 - 30.0 * self.d.wave) + 1.9 * layer as f32;
        let k = k as f32;
        (
            size * (turn + 0.45 * k).sin(),
            0.75 * size * (turn + 0.06 * k).cos(),
        )
    }

    /// Hair combed over the head to one or two ties, and what hangs there.
    fn gather(&mut self, ties: &[(f32, f32)]) {
        let d = self.d;
        let puff = 2.0 + 6.0 * d.volume;
        self.nape();
        for (n, &(tie_yaw, tie_polar)) in ties.iter().enumerate() {
            let tie = ray(tie_yaw, tie_polar);
            // Each tie takes the hair of its own side.
            let (from, reach) = if ties.len() == 1 {
                (-180.0, 360.0)
            } else {
                (if n == 0 { 0.0 } else { -180.0 }, 180.0)
            };
            let count = if ties.len() == 1 { 20 } else { 12 };
            for k in 0..count {
                let yaw = from + reach * (k as f32 + 0.5) / count as f32;
                let edge = ray(yaw, curve(&HAIRLINE, yaw.abs()) - 2.0);
                let [a, b] = [chance(k, 51), chance(k, 52)];
                let lift = puff + 1.2 * a;
                let mut points = vec![
                    self.arc(edge, tie, 0.0, -1.5),
                    self.arc(edge, tie, 0.14, 0.55 * lift + 1.0),
                    self.arc(edge, tie, 0.5, lift + 1.5),
                    self.arc(edge, tie, 0.8, lift + 1.0),
                ];
                points.push(self.skull.over(tie, 7.0));
                let far = edge.dot(tie).clamp(-1.0, 1.0).acos();
                let mut shape = Clump::new(Tile::LockA, 0.0);
                // Wide at the hairline, narrow at the tie.
                shape.width = (reach / count as f32).to_radians() * 74.0 + 4.0 + 5.0 * far;
                (shape.root, shape.taper, shape.blunt) = (0.85, 0.36, 0.20);
                (shape.depth, shape.span) = (4.0, 0.42);
                (shape.flip, shape.shade) = (k % 2 == 0, 0.96 + 0.04 * b);
                self.cut.clump(Hold::Still, &points, Vec3::NEG_Z, shape);
            }
            let side = if ties.len() == 1 {
                0.0
            } else if n == 0 {
                1.0
            } else {
                -1.0
            };
            let base = self.skull.over(tie, 9.0);
            match d.back {
                Back::Buns => self.bun(base, tie, side),
                Back::Braid => self.braid(base),
                _ => self.tail(base, tie, side),
            }
            if d.back != Back::Buns {
                let axis = (tie + 0.35 * Vec3::NEG_Y).normalize();
                let size = if ties.len() == 1 { 15.0 } else { 13.0 };
                self.band(base + axis * 3.0, axis, size);
            }
        }
    }

    /// A cord around gathered hair in the accent colour of the clothes.
    fn band(&mut self, at: Vec3, axis: Vec3, radius: f32) {
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        self.cut.sheet(8, 20, |j, i| {
            let (s, c) = (TAU * i as f32 / 20.0).sin_cos();
            let (h, w) = (TAU * j as f32 / 8.0).sin_cos();
            let ring = u * c + v * s;
            let p = at + ring * (radius + 3.8 * w) - axis * (5.0 * h);
            (p, Dab::Accent.uv(), 1.0)
        });
    }

    /// Several masses that hang from a tie on guides of their own.
    fn tail(&mut self, base: Vec3, tie: Vec3, side: f32) {
        let d = self.d;
        let low = d.back == Back::LowTail;
        let long = (150.0 + 480.0 * d.length) * self.unit;
        let full = 0.80 + 0.5 * d.volume;
        // Offset from the middle, share of the length, half-width, thickness,
        // from the inside out.
        let masses = [
            (4.0, -17.0, 0.78, 27.0, 12.0, 3),
            (0.0, 0.0, 1.00, 36.0, 21.0, 0),
            (19.0, -3.0, 0.86, 24.0, 14.0, 1),
            (-19.0, -5.0, 0.93, 24.0, 14.0, 2),
            (-6.0, 15.0, 0.70, 20.0, 11.0, 4),
        ];
        let out = tie.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let along = Vec3::new(out.z, 0.0, -out.x);
        for (dx, dz, share, width, depth, k) in masses {
            let reach = long * share;
            let throw = if low { 8.0 } else { 36.0 };
            // Ends swing to one side, each mass a little differently.
            let swing = [10.0, 24.0, -20.0, 6.0, -12.0][k];
            let points: Vec<_> = [0.0, 0.10, 0.30, 0.52, 0.76, 1.0]
                .into_iter()
                .map(|u| {
                    let fall = reach * u;
                    let open = smoothstep01(fall / 120.0);
                    // Up and out of the tie, then straight down.
                    let rise = if low {
                        0.0
                    } else {
                        18.0 * (PI * (u / 0.2).min(1.0)).sin()
                    };
                    let away = throw * smoothstep01(fall / 70.0);
                    let (x, z) = self.wave(fall, k, 0);
                    // Two tails part at the shoulders and run down behind them.
                    let spread = side.abs() * smoothstep01((fall - 60.0) / 260.0);
                    let curl = -30.0 * d.curl * u.powi(4);
                    let bow = swing * smoothstep01((u - 0.45) / 0.55);
                    let q = base
                        + out * (away + dz * full * open + z + curl)
                        + along * (dx * full * open + x + bow)
                        + Vec3::Y * (rise - fall);
                    q + Vec3::new(18.0 * side, 0.0, -34.0) * spread
                })
                .collect();
            let mut shape = Clump::new(self.tile(Tile::LockA, k, 61), width * full);
            (shape.root, shape.wrap) = (0.30, [240.0; 2]);
            shape.depth = depth * full;
            (shape.taper, shape.blunt) = self.tip(0.50);
            (shape.flip, shape.shade) = (k % 2 == 0, 1.0 - 0.02 * k as f32);
            let hold = Hold::Loose(Zone::Tail, 0.03);
            self.cut.clump(hold, &points, out, shape);
        }
    }

    /// Three strands woven around one guide.
    fn braid(&mut self, base: Vec3) {
        let d = self.d;
        let long = (190.0 + 330.0 * d.length) * self.unit;
        let full = 0.95 + 0.45 * d.volume;
        let turn = TAU * (long / (72.0 * full)).round();
        let center = |u: f32| base + Vec3::new(0.0, -long * u, -12.0 * (PI * u).sin());
        let mut guide = None;
        for k in 0..3 {
            let points: Vec<_> = (0..=48)
                .map(|i| {
                    let u = i as f32 / 48.0;
                    let phase = turn * u + TAU * k as f32 / 3.0;
                    let thin = 1.0 - 0.45 * u * u;
                    let size = 13.0 * full * thin * smoothstep01(u / 0.04);
                    let weave = Vec3::new(phase.sin(), 0.0, -0.55 * (2.0 * phase).sin());
                    center(u) + weave * size
                })
                .collect();
            let mut shape = Clump::new(Tile::LockA, 13.5 * full);
            (shape.root, shape.taper, shape.blunt) = (0.6, 0.55, 0.45);
            (shape.depth, shape.wrap, shape.samples) = (8.5 * full, [40.0; 2], 10);
            (shape.flip, shape.shade) = (k % 2 == 0, 1.0 - 0.03 * k as f32);
            let hold = guide.map_or(Hold::Loose(Zone::Tail, 0.03), |g| Hold::With(g, 0.03));
            guide = Some(self.cut.clump(hold, &points, Vec3::NEG_Z, shape));
        }
        // A tuft below the last crossing.
        if let Some(guide) = guide {
            let end = center(0.96);
            for k in 0..3 {
                let x = 7.0 * (k as f32 - 1.0);
                let points = [
                    center(0.0),
                    center(0.5),
                    end,
                    end + Vec3::new(0.7 * x, -22.0, 0.0),
                    end + Vec3::new(1.4 * x, -52.0, 3.0),
                ];
                let mut shape = Clump::new(self.tile(Tile::LockA, k, 71), 9.0 * full);
                (shape.root, shape.taper, shape.depth) = (0.1, 0.92, 5.0);
                shape.samples = 10;
                self.cut
                    .clump(Hold::With(guide, 0.03), &points, Vec3::NEG_Z, shape);
            }
        }
    }

    /// Locks wound around a ball.
    fn bun(&mut self, base: Vec3, tie: Vec3, side: f32) {
        let size = 25.0 * (0.8 + 0.5 * self.d.volume) * self.unit;
        let middle = base + tie * (0.55 * size);
        let u = tie.any_orthonormal_vector();
        let v = tie.cross(u);
        let on = |turn: f32, polar: f32, r: f32| {
            let (s, c) = turn.sin_cos();
            let (out, up) = polar.sin_cos();
            middle + (u * (c * out) + v * (s * out) + tie * up) * r
        };
        self.cut.sheet(10, 20, |j, i| {
            let (t, a) = (j as f32 / 10.0, i as f32 / 20.0);
            let p = on(TAU * a, 0.02 + 2.5 * t, 0.97 * size);
            (p, Tile::Cap.uv(a, t), 0.88)
        });
        for k in 0..5 {
            // From the tie up to the tip, a little more than once around.
            let points: Vec<_> = (0..=9)
                .map(|i| {
                    let t = i as f32 / 9.0;
                    let turn = side * (TAU * k as f32 / 5.0 + 3.9 * t);
                    on(turn, 2.05 - 1.85 * t, size * (0.96 + 0.06 * (PI * t).sin()))
                })
                .collect();
            let mut shape = Clump::new(Tile::LockA, 0.40 * size);
            (shape.root, shape.taper, shape.blunt) = (0.6, 0.55, 0.25);
            (shape.depth, shape.wrap, shape.span) = (0.17 * size, [size; 2], 0.6);
            (shape.flip, shape.shade) = (k % 2 == 0, 0.97 + 0.03 * chance(k, 81));
            shape.samples = 5;
            self.cut.clump(Hold::Still, &points, tie, shape);
        }
    }

    /// Locks from the parting past the temples, in front of the ears.
    fn sides(&mut self) {
        let d = self.d;
        if d.sides == Sides::None {
            return;
        }
        // Height, distance from the middle and depth along the way.
        type River = [(f32, f32, f32); 8];
        const MAIN: River = [
            (98.0, 72.0, 30.0),
            (38.0, 92.0, 32.0),
            (-30.0, 86.0, 42.0),
            (-96.0, 78.0, 58.0),
            (-162.0, 82.0, 80.0),
            (-230.0, 74.0, 90.0),
            (-300.0, 70.0, 94.0),
            (-400.0, 66.0, 94.0),
        ];
        const REAR: River = [
            (98.0, 72.0, 18.0),
            (36.0, 95.0, 12.0),
            (-34.0, 95.0, 20.0),
            (-92.0, 90.0, 40.0),
            (-150.0, 98.0, 64.0),
            (-206.0, 92.0, 80.0),
            (-300.0, 88.0, 88.0),
            (-400.0, 84.0, 88.0),
        ];
        let along = |river: &River, y: f32| {
            let last = river.len() - 2;
            let k = (0..last).find(|&k| y >= river[k + 1].0).unwrap_or(last);
            let [(a, x0, z0), (b, x1, z1)] = [river[k], river[k + 1]];
            let t = ((y - a) / (b - a)).clamp(0.0, 1.0);
            (x0 + (x1 - x0) * t, z0 + (z1 - z0) * t)
        };
        let end = -64.0 - 276.0 * d.temples;
        // Number, half-width, way, length share, lift, shade, from the inside
        // out.
        let locks: &[(usize, f32, &River, f32, f32, f32)] = match d.sides {
            Sides::Hime => &[
                (1, 24.0, &REAR, 0.98, 0.0, 0.93),
                (0, 27.0, &MAIN, 1.0, 2.0, 1.0),
            ],
            _ => &[
                (1, 13.0, &REAR, 0.86, 0.0, 0.95),
                (0, 19.0, &MAIN, 1.0, 1.5, 1.0),
                (2, 6.0, &MAIN, 0.66, 7.0, 1.0),
            ],
        };
        for side in [1.0f32, -1.0] {
            for &(k, width, river, share, lift, shade) in locks {
                let [a, b] = [chance(k, 91), chance(k, 92 + u32::from(side > 0.0))];
                let end = end * share * (1.0 + 0.05 * b);
                let puff = 1.0 + (self.hull.x - 98.0 * self.unit) / 98.0;
                let peak = Vec3::new(0.24 * d.parting + 0.34 * side, 1.0, 0.16);
                let mut points = vec![self.root(peak)];
                let over = 98.0;
                for i in 0..=5 {
                    let u = i as f32 / 5.0;
                    // Closer steps on the head, longer ones below.
                    let y = over + (end - over) * (0.75 * u + 0.25 * u * u);
                    let (x, z) = along(river, y);
                    let free = smoothstep01((20.0 - y) / 60.0);
                    let (wx, wz) = self.wave((over - y) * free, k, 2);
                    let hime = d.sides == Sides::Hime;
                    let curl = if hime {
                        4.0
                    } else {
                        20.0 * d.curl.max(-0.6) + 4.0
                    };
                    let turn = curl * smoothstep01((u - 0.55) / 0.45);
                    let x = (x + lift) * puff + (wx - turn + 3.0 * a * u) * free;
                    points.push(Vec3::new(
                        side * x * self.unit,
                        self.up(y),
                        (z + lift + 0.6 * wz * free + 0.35 * turn) * self.unit,
                    ));
                }
                let plain = self.tile(Tile::LockA, k + 9 * usize::from(side > 0.0), 93);
                let mut shape = Clump::new(plain, width * self.unit);
                (shape.root, shape.depth, shape.wrap) = (0.55, 0.22 * width + 1.5, [120.0; 2]);
                (shape.flip, shape.shade, shape.shine) = (side < 0.0, shade, 80.0);
                (shape.taper, shape.blunt) = if d.sides == Sides::Hime {
                    (0.97, 0.94)
                } else {
                    self.tip(0.52)
                };
                let total: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
                let on_head = 175.0 * self.unit;
                let hold = Hold::Loose(Zone::Temple, (on_head / total).min(0.68));
                shape.face = (70.0, 90.0);
                let hang = Vec3::new(0.56 * side, 0.0, 0.83);
                self.cut.clump(hold, &points, hang, shape);
            }
        }
    }

    fn bangs(&mut self) {
        let d = self.d;
        // Drawn for a parting on the right of the picture.
        const BLUNT: &[Stroke] = &[
            (
                10.5,
                8.0,
                [
                    (0.0, 108.0),
                    (0.0, 78.0),
                    (0.0, 50.0),
                    (0.0, 32.0),
                    (0.0, 16.0),
                ],
            ),
            (
                10.5,
                9.5,
                [
                    (-6.0, 108.0),
                    (-11.0, 78.0),
                    (-14.0, 50.0),
                    (-15.0, 32.0),
                    (-15.0, 15.0),
                ],
            ),
            (
                10.5,
                9.5,
                [
                    (6.0, 108.0),
                    (11.0, 78.0),
                    (14.0, 50.0),
                    (15.0, 32.0),
                    (15.0, 15.0),
                ],
            ),
            (
                10.5,
                8.0,
                [
                    (-11.0, 107.0),
                    (-22.0, 78.0),
                    (-28.0, 50.0),
                    (-30.0, 32.0),
                    (-30.0, 14.0),
                ],
            ),
            (
                10.5,
                8.0,
                [
                    (11.0, 107.0),
                    (22.0, 78.0),
                    (28.0, 50.0),
                    (30.0, 32.0),
                    (30.0, 14.0),
                ],
            ),
            (
                10.5,
                9.0,
                [
                    (-17.0, 106.0),
                    (-34.0, 76.0),
                    (-42.0, 49.0),
                    (-45.0, 30.0),
                    (-45.0, 11.0),
                ],
            ),
            (
                10.5,
                9.0,
                [
                    (17.0, 106.0),
                    (34.0, 76.0),
                    (42.0, 49.0),
                    (45.0, 30.0),
                    (45.0, 11.0),
                ],
            ),
            (
                11.5,
                7.0,
                [
                    (-26.0, 105.0),
                    (-46.0, 74.0),
                    (-56.0, 46.0),
                    (-60.0, 24.0),
                    (-60.0, 3.0),
                ],
            ),
            (
                11.5,
                7.0,
                [
                    (26.0, 105.0),
                    (46.0, 74.0),
                    (56.0, 46.0),
                    (60.0, 24.0),
                    (60.0, 3.0),
                ],
            ),
        ];
        const CURTAIN: &[Stroke] = &[
            (
                16.0,
                7.5,
                [
                    (-7.0, 109.0),
                    (-28.0, 82.0),
                    (-55.0, 49.0),
                    (-78.0, 9.0),
                    (-75.0, -36.0),
                ],
            ),
            (
                16.0,
                7.5,
                [
                    (7.0, 109.0),
                    (28.0, 82.0),
                    (55.0, 49.0),
                    (78.0, 9.0),
                    (75.0, -36.0),
                ],
            ),
            (
                13.0,
                11.0,
                [
                    (-5.0, 109.0),
                    (-18.0, 86.0),
                    (-37.0, 58.0),
                    (-54.0, 33.0),
                    (-69.0, 6.0),
                ],
            ),
            (
                13.0,
                11.0,
                [
                    (5.0, 109.0),
                    (18.0, 86.0),
                    (37.0, 58.0),
                    (54.0, 33.0),
                    (69.0, 6.0),
                ],
            ),
            (
                4.5,
                13.0,
                [
                    (-3.0, 109.0),
                    (-11.0, 88.0),
                    (-23.0, 63.0),
                    (-35.0, 43.0),
                    (-51.0, 22.0),
                ],
            ),
            (
                4.5,
                13.0,
                [
                    (3.0, 109.0),
                    (12.0, 87.0),
                    (26.0, 61.0),
                    (39.0, 40.0),
                    (54.0, 17.0),
                ],
            ),
        ];
        const SWEPT: &[Stroke] = &[
            (
                16.0,
                6.0,
                [
                    (-14.0, 105.0),
                    (-42.0, 78.0),
                    (-61.0, 46.0),
                    (-72.0, 14.0),
                    (-71.0, -16.0),
                ],
            ),
            (
                20.0,
                9.0,
                [
                    (5.0, 108.0),
                    (-10.0, 80.0),
                    (-28.0, 52.0),
                    (-44.0, 30.0),
                    (-60.0, 9.0),
                ],
            ),
            (
                18.0,
                11.0,
                [
                    (12.0, 108.0),
                    (6.0, 82.0),
                    (-6.0, 56.0),
                    (-21.0, 34.0),
                    (-42.0, 15.0),
                ],
            ),
            (
                13.0,
                12.5,
                [
                    (16.0, 108.0),
                    (15.0, 84.0),
                    (9.0, 60.0),
                    (-2.0, 37.0),
                    (-19.0, 16.0),
                ],
            ),
            (
                9.0,
                11.0,
                [
                    (18.0, 108.0),
                    (22.0, 85.0),
                    (20.0, 62.0),
                    (13.0, 39.0),
                    (0.0, 10.0),
                ],
            ),
            (
                15.0,
                7.0,
                [
                    (24.0, 107.0),
                    (43.0, 80.0),
                    (60.0, 49.0),
                    (72.0, 17.0),
                    (73.0, -14.0),
                ],
            ),
            (
                11.0,
                11.0,
                [
                    (21.0, 108.0),
                    (33.0, 85.0),
                    (44.0, 60.0),
                    (50.0, 38.0),
                    (50.0, 14.0),
                ],
            ),
            (
                4.5,
                12.5,
                [
                    (20.0, 108.0),
                    (27.0, 86.0),
                    (32.0, 64.0),
                    (33.0, 44.0),
                    (28.0, 24.0),
                ],
            ),
        ];
        const POINTED: &[Stroke] = &[
            (
                15.0,
                6.5,
                [
                    (-20.0, 105.0),
                    (-46.0, 74.0),
                    (-62.0, 43.0),
                    (-72.0, 14.0),
                    (-72.0, -14.0),
                ],
            ),
            (
                15.0,
                6.5,
                [
                    (20.0, 105.0),
                    (47.0, 74.0),
                    (63.0, 43.0),
                    (73.0, 12.0),
                    (73.0, -18.0),
                ],
            ),
            (
                16.0,
                9.0,
                [
                    (-11.0, 107.0),
                    (-27.0, 78.0),
                    (-38.0, 50.0),
                    (-42.0, 29.0),
                    (-37.0, 9.0),
                ],
            ),
            (
                16.0,
                9.0,
                [
                    (11.0, 107.0),
                    (30.0, 78.0),
                    (42.0, 50.0),
                    (47.0, 28.0),
                    (43.0, 7.0),
                ],
            ),
            (
                13.0,
                10.0,
                [
                    (4.0, 108.0),
                    (11.0, 80.0),
                    (18.0, 54.0),
                    (22.0, 32.0),
                    (20.0, 11.0),
                ],
            ),
            (
                17.0,
                11.0,
                [
                    (-3.0, 108.0),
                    (-9.0, 78.0),
                    (-12.0, 47.0),
                    (-9.0, 18.0),
                    (2.0, -16.0),
                ],
            ),
            (
                4.5,
                13.0,
                [
                    (-7.0, 108.0),
                    (-18.0, 80.0),
                    (-25.0, 54.0),
                    (-27.0, 34.0),
                    (-22.0, 16.0),
                ],
            ),
            (
                4.5,
                12.5,
                [
                    (8.0, 108.0),
                    (24.0, 80.0),
                    (32.0, 56.0),
                    (34.0, 36.0),
                    (30.0, 18.0),
                ],
            ),
        ];
        const AIRY: &[Stroke] = &[
            (
                12.0,
                6.5,
                [
                    (-22.0, 105.0),
                    (-47.0, 75.0),
                    (-63.0, 43.0),
                    (-73.0, 11.0),
                    (-73.0, -24.0),
                ],
            ),
            (
                12.0,
                6.5,
                [
                    (22.0, 105.0),
                    (47.0, 75.0),
                    (63.0, 43.0),
                    (73.0, 11.0),
                    (73.0, -24.0),
                ],
            ),
            (
                7.0,
                9.0,
                [
                    (-14.0, 107.0),
                    (-33.0, 78.0),
                    (-46.0, 50.0),
                    (-51.0, 28.0),
                    (-48.0, 4.0),
                ],
            ),
            (
                7.0,
                9.0,
                [
                    (14.0, 107.0),
                    (33.0, 78.0),
                    (46.0, 50.0),
                    (52.0, 28.0),
                    (50.0, 5.0),
                ],
            ),
            (
                5.0,
                8.0,
                [
                    (-11.0, 108.0),
                    (-26.0, 80.0),
                    (-36.0, 54.0),
                    (-39.0, 34.0),
                    (-35.0, 13.0),
                ],
            ),
            (
                5.5,
                9.0,
                [
                    (-7.0, 108.0),
                    (-16.0, 80.0),
                    (-22.0, 54.0),
                    (-22.0, 32.0),
                    (-16.0, 10.0),
                ],
            ),
            (
                4.0,
                8.0,
                [
                    (-4.0, 108.0),
                    (-9.0, 80.0),
                    (-11.0, 54.0),
                    (-9.0, 34.0),
                    (-4.0, 14.0),
                ],
            ),
            (
                6.0,
                9.0,
                [
                    (1.0, 108.0),
                    (3.0, 80.0),
                    (4.0, 52.0),
                    (7.0, 28.0),
                    (13.0, 2.0),
                ],
            ),
            (
                4.0,
                8.0,
                [
                    (5.0, 108.0),
                    (13.0, 80.0),
                    (18.0, 56.0),
                    (21.0, 36.0),
                    (24.0, 15.0),
                ],
            ),
            (
                5.0,
                9.0,
                [
                    (9.0, 108.0),
                    (22.0, 80.0),
                    (30.0, 54.0),
                    (34.0, 33.0),
                    (36.0, 12.0),
                ],
            ),
        ];
        // Closes the temple between the fringe and the locks at the ear.
        const TEMPLE: &[Stroke] = &[
            (
                18.0,
                3.0,
                [
                    (-40.0, 104.0),
                    (-64.0, 72.0),
                    (-77.0, 36.0),
                    (-83.0, 0.0),
                    (-78.0, -34.0),
                ],
            ),
            (
                18.0,
                3.0,
                [
                    (40.0, 104.0),
                    (64.0, 72.0),
                    (77.0, 36.0),
                    (83.0, 0.0),
                    (78.0, -34.0),
                ],
            ),
        ];
        let strokes = match d.bangs {
            Bangs::Open => return self.comb(),
            Bangs::Blunt => BLUNT,
            Bangs::Curtain => CURTAIN,
            Bangs::Swept => SWEPT,
            Bangs::Pointed => POINTED,
            Bangs::Airy => AIRY,
        };
        for (k, stroke) in TEMPLE.iter().enumerate() {
            self.stroke(k, stroke, false);
        }
        for (k, stroke) in strokes.iter().enumerate() {
            self.stroke(TEMPLE.len() + k, stroke, d.bangs == Bangs::Blunt);
        }
        self.temples();
    }

    /// Hair between the fringe and the ear. It ends above the cheekbone.
    fn temples(&mut self) {
        for side in [1.0f32, -1.0] {
            for (k, (width, turn, z)) in [(20.0, 0.0, 52.0), (17.0, 5.0, 32.0)]
                .into_iter()
                .enumerate()
            {
                let widen = self.hull.x / 98.0;
                let points = [
                    self.root(Vec3::new(0.40 * side, 1.0, 0.22)),
                    Vec3::new(69.0, 100.0, 0.76 * z),
                    Vec3::new(86.0 + turn, 46.0, z),
                    Vec3::new(84.0 + turn, 2.0, z + 3.0),
                    Vec3::new(72.0 + turn, -40.0, z + 6.0),
                ];
                let points = std::array::from_fn::<_, 5, _>(|i| {
                    if i == 0 {
                        return points[0];
                    }
                    let p = points[i];
                    Vec3::new(side * p.x * widen, self.up(p.y), p.z * self.unit)
                });
                let plain = self.tile(Tile::LockA, k, 121);
                let mut shape = Clump::new(plain, width * self.unit);
                (shape.root, shape.shade, shape.depth) = (0.6, 0.93, 4.5);
                (shape.flip, shape.shine) = (side < 0.0, 80.0);
                (shape.taper, shape.blunt) = self.tip(0.50);
                shape.face = (90.0, 60.0);
                let hang = Vec3::new(0.80 * side, 0.0, 0.60);
                self.cut
                    .clump(Hold::Loose(Zone::Temple, 0.60), &points, hang, shape);
            }
        }
    }

    fn stroke(&mut self, k: usize, &(width, lift, path): &Stroke, straight: bool) {
        let d = self.d;
        let fine = d.chunk < 0.3 && width > 9.0;
        let parts: &[(f32, f32, f32)] = if fine {
            &[(-0.46, 0.60, 1.5), (0.46, 0.62, -2.5)]
        } else {
            &[(0.0, 1.0, 0.0)]
        };
        let mirror = if d.parting < 0.0 { -1.0 } else { 1.0 };
        let swept = d.bangs == Bangs::Swept;
        // Only the sweep is drawn around a parting off the middle.
        let shift = 26.0 * (d.parting.abs() - if swept { 0.5 } else { 0.0 });
        for &(offset, share, rise) in parts {
            let half = width * share * (0.86 + 0.28 * d.chunk) * self.unit;
            let on = |i: usize| {
                let (x, y) = path[i];
                let near = [1.0, 0.66, 0.34, 0.12, 0.0][i];
                let sway = 1.5 * chance(k, 103) * i as f32 / 4.0;
                let x = x + shift * near + offset * width * (0.4 + 0.15 * i as f32) + sway;
                // The length moves the end and draws the rest along.
                let long = -26.0 * d.fringe * (i as f32 / 4.0).powi(2);
                let y = y + (rise + 1.5 * chance(k, 104)) * i as f32 / 4.0 + long;
                let out = lift * [0.30, 0.85, 1.0, 0.85, 0.5][i] * (0.7 + 0.6 * d.volume);
                self.veil(mirror * x * self.unit, self.up(y), out)
            };
            let first = on(0);
            let peak = Vec3::new(0.55 * first.x, first.y + 34.0 * self.unit, 0.32 * first.z);
            let points = [self.root(peak), first, on(1), on(2), on(3), on(4)];
            let mut shape = Clump::new(self.tile(Tile::Fringe, k, 107), half);
            (shape.root, shape.wrap) = (0.45, [96.0; 2]);
            shape.depth = 0.20 * shape.width + 1.4;
            shape.flip = points[5].x < points[1].x;
            (shape.taper, shape.blunt) = if straight {
                (0.95 - 0.16 * d.point, 0.96 - 0.52 * d.point)
            } else {
                self.tip(0.46)
            };
            self.cut
                .clump(Hold::Loose(Zone::Fringe, 0.46), &points, Vec3::Z, shape);
        }
    }

    /// Hair combed back from the forehead. Tied hair already lies that way.
    fn comb(&mut self) {
        if self.d.back.is_tied() {
            return;
        }
        let count = 11;
        for k in 0..count {
            let f = 2.0 * (k as f32 + 0.5) / count as f32 - 1.0;
            let yaw = 74.0 * f;
            let edge = ray(yaw, curve(&HAIRLINE, yaw.abs()) - 2.0);
            // Over the crown, spread along the start of the back hair.
            let to = ray(180.0 - 92.0 * f, 40.0 + 20.0 * f.abs());
            let lift = -2.5 + 1.2 * chance(k, 111);
            let mut points = vec![self.arc(edge, to, 0.0, -1.5)];
            for (s, share) in [(0.10, 0.35), (0.32, 0.85), (0.62, 1.0), (1.0, 0.6)] {
                let d = slerp(edge, to, s);
                points.push(self.under(d).lerp(self.shell(d, lift), share));
            }
            let mut shape = Clump::new(self.tile(Tile::LockA, k, 112), 18.0 * self.unit);
            (shape.root, shape.taper, shape.blunt) = (0.85, 0.7, 0.4);
            (shape.depth, shape.span) = (3.6, 0.6);
            (shape.flip, shape.shade) = (k % 2 == 0, 0.98 + 0.02 * chance(k, 113));
            self.cut.clump(Hold::Still, &points, Vec3::NEG_Z, shape);
        }
    }

    /// One springy lock on the crown, with a thin companion.
    fn ahoge(&mut self) {
        let size = self.d.ahoge;
        if size < 0.02 {
            return;
        }
        let s = if self.d.parting < 0.0 { -1.0 } else { 1.0 };
        let base = self.shell(ray(20.0 * s, 9.0), -3.0);
        for (k, (part, width)) in [(1.0, 5.6), (0.55, 2.6)].into_iter().enumerate() {
            let long = (26.0 + 52.0 * size) * part;
            let lean = if k == 0 { s } else { -0.7 * s };
            let points = [
                (0.0, -9.0, 0.0),
                (0.02, 0.35, 0.05),
                (0.22, 0.80, 0.20),
                (0.62, 0.98, 0.42),
                (1.02, 0.72, 0.60),
            ]
            .map(|(x, y, z)| {
                if y < 0.0 {
                    base + Vec3::Y * y
                } else {
                    base + Vec3::new(lean * x, y, z) * long
                }
            });
            let mut shape = Clump::new(Tile::LockA, width * (0.7 + 0.6 * size));
            (shape.root, shape.taper, shape.span) = (0.55, 0.38, 0.6);
            shape.depth = 0.42 * shape.width;
            self.cut
                .clump(Hold::Loose(Zone::Crest, 0.06), &points, Vec3::Z, shape);
        }
    }
}

/// What a new lock of loose hair comes to lie on.
#[derive(Default)]
struct Pile {
    /// The layers under its own.
    below: Relief,
    /// The locks of its own layer that are nearer to the face.
    beside: Relief,
}

impl Pile {
    /// Lays a lock down. Its thick part may sink into the layers below, the
    /// point comes to lie on them and stays in sight. Towards `side` its edge
    /// lies on the neighbour, a lock in the middle has two of them.
    fn lay(&self, points: &[Vec3], hang: Vec3, shape: &mut Clump, side: f32) -> Vec<Vec3> {
        /// Steepest way out of what lies under a lock.
        const SLOPE: f32 = 0.18;
        let mut line = centreline(points, STEPS);
        let step = line[0].distance(line[1]);
        let axes = shape.axes(&line, hang);
        let mut rise = [0.0_f32; STEPS];
        let mut edge = [0.0_f32; STEPS];
        for (i, &p) in line.iter().enumerate() {
            let v = i as f32 / (STEPS - 1) as f32;
            let [width, depth] = shape.half(v);
            let [across, out] = axes[i];
            // How deep the lock lies under other hair at a share of its width.
            let sunk = |hair: &Relief, k: f32, lean: f32| {
                let x = k * width;
                let q = p + across * x + out * (lean * x + shape.bow(x, p.y));
                hair.at(q, smoothstep01((v - 0.70) / 0.25)) - (q - axis(q)).length()
            };
            let thick = |k: f32| depth * (1.0 - k * k).max(0.0).sqrt();
            let most = |all: [f32; 5]| all.into_iter().fold(f32::MIN, f32::max);
            let own = 0.6 * shape.depth / shape.width * smoothstep01(v / 0.12);
            let need = most([0.4, 0.55, 0.7, 0.85, 1.0].map(|k| {
                let over = |side: f32| sunk(&self.beside, k * side, 0.0) + 0.8 - thick(k);
                if side == 0.0 {
                    over(1.0).max(over(-1.0))
                } else {
                    over(side) / k
                }
            }));
            let need = need.max(own * width) * smoothstep01(v / 0.20);
            if side == 0.0 {
                rise[i] = need;
            } else {
                edge[i] = need.min(0.45 * width);
            }
            // The edge towards the middle is out of sight.
            let (lean, seen) = if side == 0.0 {
                (0.0, [-0.8, -0.4, 0.0, 0.4, 0.8])
            } else {
                let seen = [-0.5, -0.25, 0.0, 0.4, 0.8];
                (side * edge[i] / width, seen.map(|k| k * side))
            };
            let deep = most(seen.map(|k| sunk(&self.below, k, lean) + 1.2 - 0.6 * thick(k)));
            let way = i as f32 * step;
            rise[i] = rise[i].max(deep * smoothstep01((way - 50.0) / 70.0));
        }
        for heights in [&mut rise, &mut edge] {
            for i in (1..STEPS).rev() {
                heights[i - 1] = heights[i - 1].max(heights[i] - SLOPE * step);
            }
            for i in 1..STEPS {
                heights[i] = heights[i].max(heights[i - 1] - SLOPE * step);
            }
        }
        for (i, p) in line.iter_mut().enumerate() {
            let [width, _] = shape.half(i as f32 / (STEPS - 1) as f32);
            shape.lean[i] = side * (edge[i] / width).min(0.45);
            *p += (*p - axis(*p)).normalize_or(Vec3::Z) * rise[i];
        }
        line
    }
}

/// The shortest way between two directions.
fn slerp(from: Vec3, to: Vec3, s: f32) -> Vec3 {
    let (from, to) = (from.normalize(), to.normalize());
    let angle = from.dot(to).clamp(-1.0, 1.0).acos();
    if angle < 1e-3 {
        return from;
    }
    (from * ((1.0 - s) * angle).sin() + to * (s * angle).sin()) / angle.sin().max(1e-3)
}
