//! Shoes, built around a last that follows the foot. The front bends with the
//! toes, and a high shaft stays on the shin.
use super::super::super::astra::Frame;
use super::super::super::{BoneRole, LimbState};
use super::super::sewing::{Cloth, Stitch};
use super::super::{CausalDeformParams, Vec2};
use super::drape::{BareFoot, Body};
use super::hull::Hull;
use super::measure::{table, Foot, Spot};
use super::paint::{Hue, Patch};
use super::pattern::{mix, step};
use super::sewn::Parts;
use super::{Part, Shoes, Vec3};
use std::f32::consts::{PI, TAU};

/// Height of the ground below the ankle in the bind pose.
const GROUND: f32 = -71.0;

/// Middle line of a left foot beside the way to its toes, by the way ahead.
const MIDDLE: [(f32, [f32; 1]); 6] = [
    (-50.0, [12.0]),
    (0.0, [11.0]),
    (45.0, [7.0]),
    (95.0, [-1.0]),
    (150.0, [-7.0]),
    (195.0, [-13.0]),
];

/// Half width, half length, height and middle of a ring around the foot.
type Ring = [f32; 4];

/// Way ahead of the ankle on the sheet from which every shoe is closed.
pub(super) const AHEAD: f32 = 92.0;

/// Height on the sheet below which a shoe is closed all around.
pub(super) fn shut(shoes: Shoes) -> Option<f32> {
    match shoes {
        Shoes::None => None,
        Shoes::Sneakers | Shoes::Loafers => Some(34.0),
        Shoes::HighTops => Some(120.0),
        Shoes::Boots => Some(236.0),
    }
}

/// A place of the foot that nobody sees in a shoe.
pub(super) fn hides(shoes: Shoes, s: &Spot) -> bool {
    let closed = |low| s.p.y < low || (s.p.z > AHEAD && s.p.y < 110.0);
    s.sleeve() < 0.0 && shut(shoes).is_some_and(closed)
}

struct Last {
    foot: Frame,
    toes: Frame,
    /// Along the foot instead of straight ahead.
    along: Frame,
    skin: BareFoot,
    /// The same leg from below the ankle on, for a high shaft.
    leg: Hull,
    /// Size of the foot against the sheet: across, up and along.
    size: Vec3,
    /// Middle of the foot ahead of the ankle.
    middle: f32,
    bend: f32,
    inward: f32,
}

impl Last {
    fn fit(body: &Body, side: usize, p: &CausalDeformParams) -> Option<Self> {
        use BoneRole::*;
        let roles = [[FootL, ToesL], [FootR, ToesR]][side];
        let [foot, toes] = roles.map(|r| body.model.anchor(r));
        let (foot, toes) = (foot?, toes?);
        let skin = body.feet[side].clone()?;
        let own = |s: &Spot| s.right == (side == 1) && s.sleeve() < 0.0;
        let leg = Hull::wrap(
            skin.shin.frame,
            [-34.0, 330.0],
            10.0,
            body.rack
                .lines(body.model, |s| own(s) && s.p.y > 30.0 && s.p.y < 430.0),
        );
        let slider = (1.0 + p.foot_size * 0.38).clamp(0.70, 1.48);
        Some(Self {
            foot,
            toes,
            along: Frame::new(foot.origin, foot.y, toes.origin - foot.origin),
            skin,
            leg,
            size: body.measure().foot.size * slider,
            middle: body.measure().foot.middle * slider,
            bend: slider,
            inward: if side == 1 { -1.0 } else { 1.0 },
        })
    }

    /// A point of a ring. Zero looks ahead, a quarter turn to the left.
    fn ring(&self, a: f32, [w, l, y, z]: Ring) -> Vec3 {
        let (s, c) = a.sin_cos();
        let oval = |v: f32| v.signum() * v.abs().powf(0.76);
        // Broad at the ball, slim under the arch and at the heel.
        let waist = 1.0 - 0.12 * (-((c + 0.18) / 0.40).powi(2)).exp() - 0.15 * step(-c, 0.1, 1.0);
        let ahead = z + l * oval(c);
        // Its middle runs from the heel, which stands outwards, to the big toe.
        let [middle] = table(ahead, &MIDDLE);
        // The toe of a sole rises a little from the ground.
        let spring = 4.0 * step(ahead, 116.0, 206.0) * step(y, -30.0, GROUND);
        self.along.at(
            self.size.x * (w * waist * oval(s) + self.inward * middle),
            self.size.y * (y + spring),
            self.ahead(ahead),
        )
    }

    /// Way ahead of the ankle for one on the sheet.
    fn ahead(&self, z: f32) -> f32 {
        self.middle + self.size.z * (z - Foot::MIDDLE)
    }

    /// Keeps the leather off the bare foot and off the shin.
    fn outside(&self, p: Vec3) -> Vec3 {
        let BareFoot {
            hull,
            shin,
            ball,
            ends: [heel, _],
        } = &self.skin;
        let [a, y, r] = shin.polar(p);
        let least = (shin.radius(a, y) + 3.6) * step(y, 8.0, 22.0);
        let p = p + shin.frame.radial(a) * (least - r).max(0.0);
        let [a, y, r] = hull.polar(p);
        // The back of the shoe closes behind the heel. There is no way out to
        // the sides of it.
        let inside = step(y, *heel, heel + 12.0) * step(y, ball + 30.0, ball + 8.0);
        let least = (hull.radius(a, y) + 4.4) * inside;
        p + hull.frame.radial(a) * (least - r).max(0.0)
    }

    fn flex(&self, p: Vec3) -> Vec3 {
        self.foot.flex(self.toes, self.bend, p)
    }

    /// A ring around the shin at a height above the ankle.
    fn shaft(&self, a: f32, y: f32, extra: f32) -> Vec3 {
        let y = y * self.size.y;
        self.skin.shin.at(a, y, extra)
    }

    /// The wall of a high shaft at the share `v` of the way between two
    /// heights. It starts at the edge of the upper, leans to the leg up to the
    /// share `onto` and runs `off` away from it. One measure of foot and leg
    /// keeps it free of bumps and its lining inside.
    fn wall(
        &self,
        edge: Vec3,
        [a, v]: [f32; 2],
        onto: f32,
        [low, high]: [f32; 2],
        [off, lift]: [f32; 2],
    ) -> Vec3 {
        let [from, start, wide] = self.leg.polar(edge);
        let onto = step(v, 0.0, onto);
        let a = from + ((a - from + PI).rem_euclid(TAU) - PI) * onto;
        let y = mix(start, mix(low, high, v) * self.size.y, onto);
        let out = mix(wide - self.leg.radius(a, y), off, onto).max(mix(4.4, 6.0, onto));
        self.leg.at(a, y, out + lift)
    }
}

/// Which parts of the upper are drawn where, see the painter.
fn upper_uv(a: f32, v: f32) -> Vec2 {
    Patch::Shoe.uv(a.abs() / PI, v)
}

fn sole(m: &mut Cloth, last: &Last, [w, l, z]: [f32; 3], high: f32, heel: f32, hue: Hue) {
    let bend = |s: Stitch| Stitch {
        pos: last.flex(s.pos),
        ..s
    };
    // The side of the sole, with a soft lower edge.
    m.sheet([64, 4], |u, v| {
        let a = TAU * (u - 0.5);
        let grow = 3.2 * (PI * (0.15 + 0.75 * v)).sin();
        let y = mix(GROUND + high, GROUND, v);
        let pos = last.ring(a, [w + grow, l + grow, y, z]);
        let uv = if hue == Hue::Rubber {
            Patch::Sole.uv(a.abs() / PI, v)
        } else {
            hue.uv()
        };
        bend(Stitch::new(pos, uv))
    });
    m.sheet([64, 1], |u, v| {
        let a = TAU * (u - 0.5);
        let y = GROUND + high;
        bend(Stitch::new(
            last.ring(a, [w - 5.0 * (1.0 - v), l - 5.0 * (1.0 - v), y, z]),
            hue.uv(),
        ))
    });
    // The underside in bands, so that it bends with the toes. A heel leaves
    // an arch free.
    m.sheet([64, 10], |u, v| {
        let a = TAU * (u - 0.5);
        let k = 1.0 - v;
        let ahead = z + l * k * a.cos();
        let arch = heel * step(ahead, 4.0, 22.0) * step(ahead, 96.0, 52.0);
        let at = last.ring(a, [(w + 1.4) * k, (l + 1.4) * k, GROUND + arch, z]);
        bend(Stitch {
            pos: at,
            uv: Hue::Dark.uv(),
            open: 0.7,
        })
    });
}

/// A line around the foot that is asked for again and again.
struct Loop([Vec3; Self::WAYS]);

impl Loop {
    const WAYS: usize = 128;

    fn new(at: impl Fn(f32) -> Vec3) -> Self {
        Self(std::array::from_fn(|i| {
            at(TAU * i as f32 / Self::WAYS as f32)
        }))
    }

    fn at(&self, a: f32) -> Vec3 {
        let x = a.rem_euclid(TAU) / TAU * Self::WAYS as f32;
        let i = x as usize % Self::WAYS;
        self.0[i].lerp(self.0[(i + 1) % Self::WAYS], x.fract())
    }
}

/// The design of an upper.
struct Upper {
    /// Its rings at the welt and at the opening.
    welt: Ring,
    top: Ring,
    /// Rise of the opening over the instep and at the heel.
    front: f32,
    back: f32,
    /// How round the toe box is.
    round: [f32; 2],
}

/// An upper on its last, from the welt to the opening.
struct Vamp {
    low: Loop,
    top: Loop,
    round: [f32; 2],
}

impl Upper {
    fn on(&self, last: &Last) -> Vamp {
        let [w, l, y, z] = self.top;
        let rise = |c: f32| self.front * step(c, -0.05, 1.0) + self.back * step(-c, 0.05, 1.0);
        Vamp {
            low: Loop::new(|a| last.ring(a, self.welt)),
            top: Loop::new(|a| last.ring(a, [w, l, y + rise(a.cos()), z])),
            round: self.round,
        }
    }
}

impl Vamp {
    fn at(&self, last: &Last, a: f32, s: f32) -> Vec3 {
        let (low, top) = (self.low.at(a), self.top.at(a));
        let flat = low.lerp(top, s.powf(self.round[0]));
        let up = last.along.y;
        let rise = up.dot(top - low) * (s.powf(self.round[1]) - s.powf(self.round[0]));
        last.outside(last.flex(flat + up * rise))
    }

    /// The same point raised from the leather.
    fn over(&self, last: &Last, a: f32, s: f32, lift: f32) -> Vec3 {
        const D: f32 = 0.02;
        let (low, high) = ((s - D).max(0.0), (s + D).min(1.0));
        let up = self.at(last, a, high) - self.at(last, a, low);
        let around = self.at(last, a + D, s) - self.at(last, a - D, s);
        self.at(last, a, s) + around.cross(up).normalize_or(last.along.y) * lift
    }
}

/// The opening: a soft roll and the shade inside.
fn mouth(m: &mut Cloth, last: &Last, edge: impl Fn(f32) -> Vec3, roll: f32, hue: Hue) {
    let up = last.along.y;
    if roll > 0.0 {
        m.cord(56, up, roll, hue, |t| edge(TAU * (t - 0.5)));
    }
    let inside = last.along.at(0.0, -26.0, 4.0);
    m.sheet([56, 3], |u, v| {
        let top = edge(TAU * (0.5 - u));
        Stitch {
            pos: top.lerp(inside, 0.42 * v) - up * (9.0 * v),
            uv: Hue::Dark.uv(),
            open: 0.8 - 0.35 * v,
        }
    });
}

/// Crossed laces over the instep with a bow at the top.
fn laces(m: &mut Cloth, last: &Last, over: impl Fn(f32, f32) -> Vec3, bars: usize) {
    let up = last.along.y;
    for k in 0..bars {
        let s = mix(0.60, 0.95, k as f32 / (bars - 1) as f32);
        for cross in [-1.0_f32, 1.0] {
            let next = (s + 0.075).min(0.99);
            m.cord(10, last.along.z, 2.1, Hue::Pearl, |t| {
                let side = cross * (0.34 - 0.68 * t);
                let lift = 2.4 + 2.2 * (PI * t).sin();
                over(side, mix(s, next, t)) + (up + last.along.z * 0.6) * lift
            });
        }
        for side in [-0.36_f32, 0.36] {
            let at = over(side, s) + up * 1.2;
            m.bead(at, last.along.axes(2.6, 2.0, 2.6), Hue::Silver);
        }
    }
    let knot = over(0.0, 0.97) + up * 6.0 + last.along.z * 4.0;
    let f = last.along;
    for side in [-1.0_f32, 1.0] {
        for (reach, fall, thick) in [(27.0, 13.0, 1.7), (17.0, 24.0, 1.6)] {
            let looped = reach > 20.0;
            m.cord(16, f.z, thick, Hue::Pearl, |t| {
                let out = if looped { (PI * t).sin() } else { t };
                let down = if looped { t * t } else { t.powf(1.4) };
                knot + f.x * (side * reach * out)
                    - f.y * (fall * down * if looped { 0.7 } else { 1.0 })
                    + f.z * (5.0 * (PI * t).sin())
            });
        }
    }
    m.bead(knot, f.axes(4.0, 3.2, 3.4), Hue::Pearl);
}

fn sneaker(m: &mut Cloth, last: &Last, high_top: bool) {
    let (w, l, z) = (53.0, 127.0, 70.0);
    sole(m, last, [w, l, z], 29.0, 0.0, Hue::Rubber);
    let upper = Upper {
        welt: [w - 3.0, l - 3.0, GROUND + 28.0, z],
        top: [38.0, 50.0, -12.0, 4.0],
        front: 32.0,
        back: 12.0,
        round: [1.75, 0.62],
    }
    .on(last);
    let opening = Loop::new(|a| upper.at(last, a, 1.0));
    let edge = |a: f32| opening.at(a);
    m.turned = Some(Hue::Trim.uv());
    m.sheet([64, 18], |u, v| {
        let a = TAU * (u - 0.5);
        let s = 1.0 - v;
        Stitch::new(
            upper.at(last, a, s),
            upper_uv(a, if high_top { 0.42 + 0.58 * v } else { v }),
        )
    });
    // Toe cap of rubber.
    m.sheet([26, 5], |u, v| {
        let a = 1.9 * (u - 0.5);
        let s = 0.32 * (1.0 - v) * (1.0 - 0.55 * (a / 0.95).powi(2));
        // Its lower edge ends in the sole.
        let sunk = last.along.y * (4.0 * step(v, 0.7, 1.0));
        Stitch::new(upper.over(last, a, s, 1.8) - sunk, Hue::Rubber.uv())
    });
    let up = last.along.y;
    if high_top {
        // The shaft goes over from the foot to the shin.
        let top = 74.0;
        let wall = |a: f32, v: f32, lift: f32| {
            let high = top + 6.0 * a.cos().max(0.0);
            last.wall(edge(a), [a, v], 0.34, [20.0, high], [9.0, lift])
        };
        m.shell(
            [56, 9],
            3.0,
            [false, false, true, false],
            |_, _| Hue::Dark.uv(),
            |u, v, lift| {
                let a = TAU * (u - 0.5);
                Stitch::new(wall(a, 1.0 - v, lift), upper_uv(a, 0.42 * v))
            },
        );
        m.cord(56, last.skin.shin.frame.y, 4.6, Hue::Trim, |t| {
            wall(TAU * (t - 0.5), 0.97, 0.4)
        });
        laces(
            m,
            last,
            |a, s| {
                if s < 0.78 {
                    upper.at(last, a, mix(0.66, 1.0, (s - 0.60) / 0.18))
                } else {
                    wall(a * 1.5, (s - 0.78) / 0.24, 1.0)
                }
            },
            5,
        );
    } else {
        mouth(m, last, edge, 4.6, Hue::Trim);
        // The tongue stands above the opening.
        m.shell(
            [16, 7],
            4.0,
            [true, true, false, true],
            |_, _| Hue::Trim.uv(),
            |u, v, lift| {
                let x = 2.0 * u - 1.0;
                // It comes out of the opening, leans against the shin and
                // ends in an arch.
                let low = upper.at(last, 0.50 * x, 0.97) - (up * 2.0 + last.along.z) * 2.0;
                let top = last.shaft(0.40 * x, 51.0 - 19.0 * x.abs().powf(2.6), 7.0);
                let t = 1.0 - v;
                let bend = (last.along.z * 0.5 + up) * (4.0 * (PI * t).sin());
                Stitch::new(
                    low.lerp(top, t) + bend + last.along.z * lift,
                    Hue::Trim.uv(),
                )
            },
        );
        laces(m, last, |a, s| upper.at(last, a, s), 4);
    }
    // Tab at the heel.
    let heel = |t: f32| upper.at(last, PI, mix(0.55, 1.0, t)) - last.along.z * 1.5;
    m.band(
        5,
        |_, _| Hue::Trim.uv(),
        2.0,
        |t| (heel(1.0 - t), last.along.x * -9.0),
    );
}

fn loafer(m: &mut Cloth, last: &Last) {
    let (w, l, z) = (55.0, 129.0, 70.0);
    sole(m, last, [w, l, z], 13.0, 8.0, Hue::Dark);
    let upper = Upper {
        welt: [w - 2.0, l - 2.0, GROUND + 13.0, z],
        top: [38.0, 58.0, -16.0, 10.0],
        front: 24.0,
        back: 13.0,
        round: [1.70, 0.70],
    }
    .on(last);
    m.sheet([64, 18], |u, v| {
        let a = TAU * (u - 0.5);
        Stitch::new(upper.at(last, a, 1.0 - v), upper_uv(a, v))
    });
    mouth(m, last, |a| upper.at(last, a, 1.0), 2.2, Hue::Leather);
    // The apron seam, and the strap across it with its slot.
    m.cord(30, last.along.y, 1.7, Hue::Leather, |t| {
        let a = 1.9 * (t - 0.5);
        let s = 0.50 + 0.36 * (a / 0.95).powi(2);
        upper.over(last, a, s, 0.9)
    });
    m.turned = Some(Hue::Leather.uv());
    let strap = |u: f32, v: f32, lift: f32| {
        let a = 1.9 * (u - 0.5);
        // Wider where it is sewn to the sides.
        let half = 0.055 + 0.035 * (a / 0.95).powi(2);
        upper.over(last, a, 0.75 + half * (1.0 - 2.0 * v), 3.0 + lift)
    };
    m.shell(
        [22, 3],
        2.4,
        [true; 4],
        |_, _| Hue::Leather.uv(),
        |u, v, lift| Stitch::new(strap(u, v, lift), Hue::Leather.uv()),
    );
    let slot = strap(0.5, 0.5, 0.6);
    let up = strap(0.5, 0.2, 0.0) - strap(0.5, 0.8, 0.0);
    let f = Frame::new(slot, up, last.along.x.cross(up));
    m.bead(slot, f.axes(8.0, 2.4, 1.6), Hue::Gold);
}

fn boot(m: &mut Cloth, last: &Last) {
    let (w, l, z) = (52.0, 127.0, 70.0);
    sole(m, last, [w, l, z], 20.0, 13.0, Hue::Dark);
    let upper = Upper {
        welt: [w - 3.0, l - 3.0, GROUND + 20.0, z],
        top: [41.0, 52.0, -2.0, 2.0],
        front: 20.0,
        back: 4.0,
        round: [1.80, 0.60],
    }
    .on(last);
    m.sheet([64, 16], |u, v| {
        let a = TAU * (u - 0.5);
        Stitch::new(upper.at(last, a, 1.0 - v), upper_uv(a, 0.62 + 0.38 * v))
    });
    let top = 196.0;
    let opening = Loop::new(|a| upper.at(last, a, 1.0));
    let wall = |a: f32, v: f32, lift: f32| {
        // Leather gathers a little above the ankle.
        let fold = 2.4 * (19.0 * v + 0.8 * a.cos()).sin() * step(v, 0.62, 0.05);
        let high = top + 8.0 * a.cos();
        last.wall(
            opening.at(a),
            [a, v],
            0.20,
            [16.0, high],
            [9.0 + fold, lift],
        )
    };
    m.shell(
        [60, 20],
        3.0,
        [false, false, true, false],
        |_, _| Hue::Dark.uv(),
        |u, v, lift| {
            let a = TAU * (u - 0.5);
            Stitch::new(wall(a, 1.0 - v, lift), upper_uv(a, 0.62 * v))
        },
    );
    m.cord(60, last.skin.shin.frame.y, 2.6, Hue::Leather, |t| {
        wall(TAU * t, 0.995, 0.0)
    });
    m.turned = Some(Hue::Leather.uv());
    for v in [0.90, 0.15] {
        let half = 5.4;
        let ring = |a: f32| wall(a, v, 2.6);
        m.shell(
            [48, 2],
            2.4,
            [false, false, true, true],
            |_, _| Hue::Leather.uv(),
            |u, t, lift| {
                let v = v + 0.024 * (1.0 - 2.0 * t);
                Stitch::new(wall(TAU * u, v, 2.8 + lift), Hue::Leather.uv())
            },
        );
        let a = 1.35 * last.inward;
        let at = ring(a) + last.skin.shin.frame.radial(a) * 1.6;
        let f = Frame::new(at, last.skin.shin.frame.y, last.skin.shin.frame.radial(a));
        m.cord(20, f.z, 1.5, Hue::Gold, |t| {
            let (s, c) = (TAU * t).sin_cos();
            let square = |v: f32| v.signum() * v.abs().powf(0.45);
            f.at(8.0 * square(s), (half + 1.6) * square(c), 1.0)
        });
    }
}

impl Body<'_> {
    pub(super) fn shoe(&self, side: usize, p: &CausalDeformParams) -> Parts {
        if self.closet.shoes == Shoes::None || p.limb_presence[side + 2] != LimbState::Full {
            return Parts::new();
        }
        let Some(last) = Last::fit(self, side, p) else {
            return Parts::new();
        };
        let mut m = Cloth::default();
        match self.closet.shoes {
            Shoes::None => {}
            Shoes::Sneakers => sneaker(&mut m, &last, false),
            Shoes::HighTops => sneaker(&mut m, &last, true),
            Shoes::Loafers => loafer(&mut m, &last),
            Shoes::Boots => boot(&mut m, &last),
        }
        Parts::from([([Part::ShoeLeft, Part::ShoeRight][side], m)])
    }
}
