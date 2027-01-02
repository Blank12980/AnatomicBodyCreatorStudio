//! Designs of the garments that are cut from the skin: where the edges run,
//! what is sewn to what and how the paint lies on the cloth. All lengths are
//! millimetres on the pattern sheet, see [`super::measure`].
use super::super::super::smoothstep01;
use super::super::super::underwear::athletic_suit;
use super::cut::Panel;
use super::measure::{half_turn, table, Spot, CROTCH};
use super::paint::{Hue, Patch};
use super::{shoes, Bottom, Closet, Part, Socks, Top, Vec2, Wrist};
use std::f32::consts::{FRAC_PI_2, PI};

/// Upper end of the painted body of a top.
pub(super) const COLLAR: f32 = 1436.0;
/// Below this height a top and a trouser leg hang free of the skin.
const TRUNK_END: f32 = 874.0;
const ANKLE: f32 = 94.0;
/// Height of a ribbed hem and of a cuff.
pub(super) const RIB: f32 = 44.0;

pub(super) fn step(x: f32, from: f32, to: f32) -> f32 {
    smoothstep01((x - from) / (to - from))
}

pub(super) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A slider around the designed value: up to `high`, down to `low`.
fn slide(value: f32, low: f32, high: f32, by: f32) -> f32 {
    let by = by.clamp(-1.0, 1.0);
    if by < 0.0 {
        mix(value, low, -by)
    } else {
        mix(value, high, by)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TopCut {
    pub kind: Top,
    /// Zero follows the body, one is oversize.
    pub loose: f32,
    /// Lower end with the ribbing, if there is one.
    pub hem: f32,
    /// End of the sleeve along the arm with its cuff, zero without sleeves.
    pub sleeve: f32,
    pub tucked: bool,
}

impl TopCut {
    pub fn new(c: &Closet) -> Option<Self> {
        let (loose, hem, sleeve) = match c.top {
            Top::None => return None,
            Top::Tank => (0.08, 905.0, 0.0),
            Top::Tee => (0.24, 892.0, 0.58),
            Top::Sweater => (0.36, 876.0, 1.97),
            Top::Cardigan => (0.32, 866.0, 1.97),
            Top::Hoodie => (0.52, 856.0, 1.98),
        };
        // The waistband covers the end of a tucked top.
        let tucked = c.tucked.then(|| Garment::waist(c)).flatten();
        Some(Self {
            kind: c.top,
            loose: slide(loose, 0.0, 1.0, c.fit),
            hem: tucked.map_or_else(|| slide(hem, 1062.0, 742.0, c.length), |waist| waist - 14.0),
            sleeve: if sleeve > 0.0 {
                // Pushed up a little, so that jewellery shows.
                let free = if c.wrists == [Wrist::None; 2] {
                    2.0
                } else {
                    1.82
                };
                slide(sleeve, 0.34, 1.99, c.sleeves).min(free)
            } else {
                0.0
            },
            tucked: tucked.is_some(),
        })
    }

    pub fn ribbed(&self) -> bool {
        matches!(self.kind, Top::Sweater | Top::Cardigan | Top::Hoodie)
    }

    /// Lower end of the plain cloth.
    pub fn edge(&self) -> f32 {
        if self.ribbed() && !self.tucked {
            self.hem + RIB
        } else {
            self.hem
        }
    }

    /// How far one can look into an opening. The wide one of a tank hangs
    /// free between the breasts.
    fn look(&self) -> f32 {
        let wide = if self.kind == Top::Tank { 34.0 } else { 0.0 };
        26.0 + wide + 32.0 * self.loose
    }

    /// Way past the places that one can still see through the openings.
    fn hides(&self, s: &Spot) -> f32 {
        let around = self.around_neck(s).min(self.front(s));
        let ends = if s.sleeve() > 0.0 && self.sleeve > 0.0 {
            (self.sleeve - s.arm.t) * 255.0
        } else if self.sleeve > 0.0 {
            s.p.y - self.hem
        } else {
            self.armhole(s).min(s.p.y - self.hem)
        };
        around.min(ends) - self.look()
    }

    /// End of the plain sleeve along the arm.
    pub fn cuff(&self) -> f32 {
        if self.ribbed() && self.sleeve > 0.0 {
            self.sleeve - 0.17
        } else {
            self.sleeve
        }
    }

    /// Half of the front opening of a cardigan at a height.
    pub fn opening(level: f32) -> f32 {
        let vee = 17.0 + 45.0 * step(level, 1205.0, 1392.0);
        vee + 13.0 * step(level, 1150.0, 860.0)
    }

    /// Distance from the opening around the neck.
    pub fn around_neck(&self, s: &Spot) -> f32 {
        let wide = match self.kind {
            Top::Tank => 1.34,
            Top::Hoodie => 1.12,
            _ => 1.0 + 0.16 * self.loose,
        };
        // An oval opening over the root of the neck, deeper in the front.
        let deep = if self.kind == Top::Tank { 1.62 } else { 1.0 };
        // In the front it leans with the neck, and hollows of the skin above
        // the breastbone do not show in the line.
        let z = s.p.z + 8.0;
        let lean = 0.90 * z - 0.44 * (s.p.y - 1392.0);
        let w = mix(z, lean, step(s.p.z, -25.0, 15.0));
        let far =
            (s.p.x / (62.0 * wide)).hypot(w / if w > 0.0 { 69.0 * deep } else { 51.0 * wide });
        // The waist is slimmer than the opening, so it ends below the neck.
        // Neither does it reach the chin.
        let chin = 1440.0 - 42.0 * step(s.p.z, -6.0, 34.0);
        // The nape stands upright and has a hollow in the middle, which must
        // not pull the collar down.
        let nape = s.nape - s.p.y - 200.0 * step(s.p.z, -44.0, -24.0);
        let line = ((far - 1.0) * 56.0).max(1296.0 - s.p.y).max(nape);
        let line = line.min(chin - s.p.y);
        if self.kind != Top::Tank {
            return line;
        }
        // The straps of a tank frame a round scoop in the front and the back.
        let low = mix(1300.0, 1262.0, step(s.p.z, -40.0, 20.0));
        let up = (1.0 - (s.p.y - low) / 78.0).max(0.0);
        let scoop = ((s.p.x / 61.0).hypot(up) - 1.0) * 52.0;
        // The two lines run into each other without a corner.
        let near = (1.0 - (line - scoop).abs() / 26.0).max(0.0);
        line.min(scoop) - 26.0 * 0.25 * near * near
    }

    /// Way over the cloth from the edge around the neck.
    fn past_neck(&self, s: &Spot) -> f32 {
        // Height of the edge by the angle from the front.
        const EDGE: [(f32, [f32; 1]); 9] = [
            (0.0, [1350.0]),
            (0.5, [1355.0]),
            (1.0, [1366.0]),
            (1.3, [1380.0]),
            (1.6, [1391.0]),
            (1.9, [1397.0]),
            (2.4, [1400.0]),
            (2.7, [1401.0]),
            (PI, [1401.0]),
        ];
        let [edge] = table(s.around(), &EDGE);
        (1.2 * self.around_neck(s).max(0.0)).hypot((edge - s.p.y).max(0.0))
    }

    /// Way over the cloth from the neck and the front edges of a cardigan.
    pub fn past_opening(&self, s: &Spot) -> f32 {
        let neck = self.past_neck(s);
        if s.p.z > -10.0 {
            neck.min((s.p.x - Self::opening(s.p.y)).max(0.0))
        } else {
            neck
        }
    }

    /// Distance from the front edge of a cardigan.
    fn front(&self, s: &Spot) -> f32 {
        if self.kind == Top::Cardigan && s.p.z > -10.0 {
            0.94 * (s.p.x - Self::opening(s.p.y))
        } else {
            200.0
        }
    }

    /// Place on a hood that lies on the shoulders: way from the neck to its
    /// edge, zero to one, and how thick it is there.
    pub fn on_hood(&self, s: &Spot) -> [f32; 2] {
        const SHAPE: [(f32, [f32; 2]); 7] = [
            (0.00, [9.0, 4.0]),
            (0.40, [18.0, 8.0]),
            (0.90, [38.0, 13.0]),
            (1.50, [58.0, 18.0]),
            (2.10, [88.0, 23.0]),
            (2.60, [130.0, 27.0]),
            (PI, [154.0, 29.0]),
        ];
        let around = s.around();
        let [reach, full] = table(around, &SHAPE);
        let full = full * (0.86 + 0.28 * self.loose);
        [self.past_neck(s) / reach, full]
    }

    fn armhole(&self, s: &Spot) -> f32 {
        let seam = -s.sleeve();
        if self.sleeve > 0.0 {
            seam
        } else {
            let edge = 150.0 - 27.0 * step(s.p.y, 1228.0, 1318.0);
            seam.min(edge + 90.0 * step(s.p.y, 1170.0, 1090.0) - s.p.x)
        }
    }

    fn uv(&self, s: &Spot) -> Vec2 {
        let v = (COLLAR - s.p.y) / (COLLAR - self.edge());
        Patch::TopBody.uv(s.around() / PI, v)
    }

    fn panels(self) -> Vec<Panel<'static>> {
        let low = self.edge().max(TRUNK_END);
        let mut out = vec![Panel {
            part: Part::Top,
            inside: Box::new(move |s| {
                let ends = self.around_neck(s).min(s.p.y - low);
                [self.armhole(s), ends, self.front(s)]
            }),
            uv: Box::new(move |s| self.uv(s)),
        }];
        if self.sleeve > 0.0 {
            for (right, part) in [(false, Part::SleeveLeft), (true, Part::SleeveRight)] {
                let end = self.cuff();
                out.push(Panel {
                    part,
                    inside: Box::new(move |s| {
                        let own = if s.right == right && s.p.y > 700.0 {
                            200.0
                        } else {
                            -200.0
                        };
                        [own, s.sleeve(), (end - s.arm.t) * 255.0]
                    }),
                    uv: Box::new(move |s| {
                        Patch::TopSleeve.uv(half_turn(s.arm.a), (s.arm.t + 0.1) / (end + 0.1))
                    }),
                });
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LegCut {
    pub kind: Bottom,
    pub loose: f32,
    pub waist: f32,
    pub cuff: f32,
    /// Upper end of the cloth. A closed top that hangs over it hides the rest
    /// up to the waist.
    pub high: f32,
}

impl LegCut {
    pub fn new(c: &Closet) -> Option<Self> {
        let (loose, waist, cuff, short, long) = match c.bottom {
            Bottom::Shorts => (0.42, 1016.0, 768.0, 822.0, 610.0),
            Bottom::Jeans => (0.30, 1010.0, 84.0, 330.0, 44.0),
            Bottom::WidePants => (0.80, 1030.0, 42.0, 330.0, 26.0),
            Bottom::Leggings => (0.0, 1034.0, 96.0, 560.0, 94.0),
            Bottom::None | Bottom::PleatedSkirt | Bottom::LongSkirt => return None,
        };
        let over = (!c.tucked && c.top != Top::Cardigan).then(|| TopCut::new(c));
        let hidden = over.flatten().map_or(f32::MAX, |top| top.hem + top.look());
        Some(Self {
            kind: c.bottom,
            loose: slide(loose, 0.06, 1.0, c.ease) * f32::from(c.bottom != Bottom::Leggings),
            waist,
            cuff: slide(cuff, short, long, c.drop),
            high: waist.min(hidden + 12.0),
        })
    }

    /// Reaches down to the shoes in loose folds.
    pub fn is_long(&self) -> bool {
        matches!(self.kind, Bottom::Jeans | Bottom::WidePants)
    }

    /// Lies behind the openings so far that nobody sees it.
    fn hides(&self, s: &Spot) -> bool {
        let look = 12.0 + 36.0 * self.loose;
        s.sleeve() < 0.0 && s.p.y > self.cuff + look && s.p.y < self.waist - 14.0
    }

    /// Width of a trouser leg at its lower end, from the middle of the shin.
    pub fn hem_width(&self) -> f32 {
        52.0 + 92.0 * self.loose
    }

    /// The farthest that the cloth stands off the skin of a raised thigh.
    pub fn off_thigh(&self, level: f32) -> f32 {
        let open = match self.kind {
            Bottom::Shorts => (3.0 + 30.0 * self.loose) * step(level, 890.0, 810.0),
            _ => 0.0,
        };
        self.hip_ease(level).max(12.4 + open)
    }

    /// Way of the cloth from the hull around the hips.
    pub fn hip_ease(&self, level: f32) -> f32 {
        if self.kind == Bottom::Leggings {
            return 6.2;
        }
        let suit = 2.4 * step(level, 850.0, 890.0);
        5.0 + suit + (3.0 + 12.0 * self.loose) * step(level, 1000.0, 880.0)
    }

    /// Where the front meets the back along the side and the inner leg.
    fn side(level: f32) -> f32 {
        let hip = mix(8.0, -11.0, step(level, 505.0, 930.0));
        mix(-13.0, hip, step(level, 70.0, 505.0))
    }

    pub fn uv(&self, s: &Spot, front: bool) -> Vec2 {
        let leg = 1.0 - half_turn(s.leg.a);
        let around = s.around();
        let hip = if front { around } else { PI - around } / FRAC_PI_2;
        let u = mix(
            leg,
            hip.clamp(0.0, 1.0),
            step(s.p.y, CROTCH - 30.0, CROTCH + 55.0),
        );
        let v = (self.waist - s.p.y) / (self.waist - self.cuff);
        let patch = if front {
            Patch::LegFront
        } else {
            Patch::LegBack
        };
        patch.uv(u, v)
    }

    fn panels(self) -> Vec<Panel<'static>> {
        let low = self.cuff.max(ANKLE);
        let mut out = Vec::new();
        for right in [false, true] {
            for front in [true, false] {
                out.push(Panel {
                    part: Part::Bottom,
                    inside: Box::new(move |s| {
                        let own = if s.right == right { s.p.x } else { -s.p.x };
                        let face = s.p.z - Self::side(s.p.y);
                        let face = if front { face } else { -face };
                        let ends = (self.high - s.p.y).min(s.p.y - low);
                        [own, face, ends.min(-s.sleeve())]
                    }),
                    uv: Box::new(move |s| self.uv(s, front)),
                });
            }
        }
        out
    }
}

/// The close-fitting layer below everything else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BaseCut {
    /// Ends of the part that other clothes leave open.
    low: f32,
    high: f32,
    /// An open top over it, which shows only what lies behind the opening.
    over: Option<TopCut>,
}

impl BaseCut {
    fn new(c: &Closet) -> Option<Self> {
        let closed = !matches!(c.top, Top::None | Top::Cardigan);
        let legs = LegCut::new(c).is_some();
        (!closed || !legs).then_some(Self {
            low: if legs { 872.0 } else { 0.0 },
            high: if closed { 1000.0 } else { 1440.0 },
            over: TopCut::new(c).filter(|_| !closed),
        })
    }

    fn inside(&self, s: &Spot) -> [f32; 3] {
        let suit = athletic_suit(s.p).min(-s.sleeve());
        let seen = self.over.map_or(200.0, |top| 12.0 - top.hides(s));
        [suit, seen.min(self.high - s.p.y), s.p.y - self.low]
    }

    fn panels(self) -> Vec<Panel<'static>> {
        vec![Panel {
            part: Part::Base,
            inside: Box::new(move |s| self.inside(s)),
            uv: Box::new(|_| Hue::Base.uv()),
        }]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SockCut {
    pub top: f32,
    /// Where a shoe closes over it, above and ahead of the ankle.
    shoe: Option<f32>,
}

impl SockCut {
    /// Where the toes begin on the sheet. They share one cap.
    const TOES: f32 = 112.0;

    fn new(c: &Closet) -> Option<Self> {
        let top: f32 = match c.socks {
            Socks::None => return None,
            Socks::Crew => 192.0,
            Socks::Knee => 432.0,
            Socks::Thigh => 664.0,
        };
        // Under a trouser leg nobody sees where a sock ends.
        let hidden = LegCut::new(c).map_or(f32::MAX, |legs| (legs.cuff + 28.0).max(130.0));
        Some(Self {
            top: top.min(hidden),
            shoe: shoes::shut(c.shoes),
        })
    }

    /// Without shoes a sock ends in a round cap.
    pub fn is_seen_whole(&self) -> bool {
        self.shoe.is_none()
    }

    fn line(&self, s: &Spot) -> f32 {
        self.top + 0.05 * s.p.z + 10.0 * step(s.p.y, 560.0, 640.0) - s.p.y
    }

    fn panels(self) -> Vec<Panel<'static>> {
        [(false, Part::SockLeft), (true, Part::SockRight)]
            .into_iter()
            .map(|(right, part)| Panel {
                part,
                inside: Box::new(move |s| {
                    let own: f32 = if s.right == right { 100.0 } else { -200.0 };
                    let [low, ahead] = match self.shoe {
                        // The little toe begins behind the others.
                        None => [100.0, Self::TOES - 0.18 * (s.p.x - 100.0) - s.p.z],
                        Some(low) => [s.p.y - low + 9.0, shoes::AHEAD + 5.0 - s.p.z],
                    };
                    [self.line(s), own.min(low), ahead]
                }),
                uv: Box::new(move |s| {
                    Patch::Sock.uv(half_turn(s.leg.a), (self.top - s.p.y) / self.top)
                }),
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Garment {
    Base(BaseCut),
    Top(TopCut),
    Legs(LegCut),
    Socks(SockCut),
}

impl Garment {
    pub fn worn(closet: &Closet) -> Vec<Self> {
        [
            BaseCut::new(closet).map(Self::Base),
            TopCut::new(closet).map(Self::Top),
            LegCut::new(closet).map(Self::Legs),
            SockCut::new(closet).map(Self::Socks),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Height of the waistband, when something is worn below.
    pub fn waist(closet: &Closet) -> Option<f32> {
        if closet.bottom.is_skirt() {
            Some(super::skirt::WAIST)
        } else {
            LegCut::new(closet).map(|legs| legs.waist)
        }
    }

    pub fn panels(&self) -> Vec<Panel<'static>> {
        match *self {
            Self::Base(cut) => cut.panels(),
            Self::Top(cut) => cut.panels(),
            Self::Legs(cut) => cut.panels(),
            Self::Socks(cut) => cut.panels(),
        }
    }

    /// A place of the skin that nobody sees below this garment.
    pub fn hides(&self, s: &Spot) -> bool {
        match self {
            Self::Base(cut) => cut.inside(s).into_iter().all(|d| d > 9.0),
            Self::Top(cut) => cut.hides(s) > 0.0,
            Self::Legs(cut) => cut.hides(s),
            Self::Socks(cut) => s.sleeve() < 0.0 && cut.line(s) > 9.0,
        }
    }

    /// Submesh for a triangle of a panel. Arms keep clear of the trunk and
    /// of each leg separately.
    pub fn part(&self, panel: Part, level: f32, right: bool) -> Part {
        match (self, right) {
            (Self::Legs(_), false) if level < CROTCH => Part::LegLeft,
            (Self::Legs(_), true) if level < CROTCH => Part::LegRight,
            _ => panel,
        }
    }

    /// Edge from which the cloth hangs on, and how far down.
    pub fn beyond(&self) -> Option<[f32; 2]> {
        match *self {
            Self::Top(cut) => (cut.edge() < TRUNK_END).then_some([TRUNK_END, cut.edge()]),
            Self::Legs(cut) => (cut.cuff < ANKLE).then_some([ANKLE, cut.cuff]),
            Self::Base(_) | Self::Socks(_) => None,
        }
    }
}

impl Closet {
    /// Changes when a garment has to be cut again.
    pub(super) fn pattern_key(&self) -> u32 {
        [
            f32::from(self.top as u8),
            f32::from(self.bottom as u8),
            f32::from(self.shoes as u8),
            f32::from(self.socks as u8),
            self.fit,
            self.length,
            self.sleeves,
            self.ease,
            self.drop,
            f32::from(self.tucked),
            f32::from(self.wrists != [Wrist::None; 2]),
        ]
        .into_iter()
        .fold(2_166_136_261, super::fnv1a_f32)
    }
}
