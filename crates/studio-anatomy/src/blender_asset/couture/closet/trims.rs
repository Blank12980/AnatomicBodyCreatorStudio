//! Ribbing, waistbands, collars, the hood, pockets, cords and buttons.
use super::super::super::astra::Frame;
use super::super::super::BoneRole;
use super::super::sewing::{Cloth, Stitch};
use super::cut::{Cut, Ready};
use super::drape::Body;
use super::hull::Hull;
use super::measure::Spot;
use super::paint::{Hue, Patch};
use super::pattern::{mix, step, Garment, LegCut, TopCut, RIB};
use super::sewn::{Laid, Patchwork, Pin, Sewn};
use super::{Bottom, Part, Top, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// Width of the bands along the front of a cardigan.
const PLACKET: f32 = 25.0;

/// Runs to and fro, so a drawing meets itself around a limb.
fn to_and_fro(u: f32, times: f32) -> f32 {
    let x = (u * times).rem_euclid(2.0);
    if x > 1.0 {
        2.0 - x
    } else {
        x
    }
}

fn rib_uv(u: f32, v: f32, times: f32) -> Vec2 {
    Patch::Rib.uv(to_and_fro(u, times), v)
}

/// Signed place on the front or the back of the trunk.
fn flat(s: &Spot) -> Vec2 {
    Vec2::new(if s.right { -s.p.x } else { s.p.x }, s.p.y)
}

/// An open edge seen from an axis and evened out: height and distance by the
/// angle around it.
struct Ring([Vec<f32>; 2]);

impl Ring {
    const WAYS: usize = 72;

    fn new(axis: &Hull, points: impl Iterator<Item = Vec3>, rounds: usize) -> Option<Self> {
        let mut path: Vec<_> = points.map(|p| axis.polar(p)).collect();
        if path.len() < 5 {
            return None;
        }
        path.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        let pick = |a: f32, k: usize| {
            let i = path.partition_point(|p| p[0] < a);
            let n = path.len();
            let (p, q) = (path[(i + n - 1) % n], path[i % n]);
            let gap = (q[0] - p[0]).rem_euclid(TAU).max(1e-4);
            p[k] + (q[k] - p[k]) * ((a - p[0]).rem_euclid(TAU) / gap).min(1.0)
        };
        let rings = [1, 2].map(|k| (0..Self::WAYS).map(|i| pick(Self::way(i), k)).collect());
        Some(Self(rings).even(rounds))
    }

    fn way(i: usize) -> f32 {
        TAU * i as f32 / Self::WAYS as f32 - PI
    }

    fn even(self, rounds: usize) -> Self {
        Self(self.0.map(|mut r| {
            for _ in 0..rounds {
                let old = r.clone();
                for i in 0..Self::WAYS {
                    let sides = old[(i + 1) % Self::WAYS] + old[(i + Self::WAYS - 1) % Self::WAYS];
                    r[i] = 0.5 * old[i] + 0.25 * sides;
                }
            }
            r
        }))
    }

    /// Another ring made from every angle, height and radius of this one.
    fn map(&self, rounds: usize, to: impl Fn(f32, [f32; 2]) -> [f32; 2]) -> Self {
        let [heights, radii] = &self.0;
        let all = heights.iter().zip(radii).enumerate();
        let (high, wide) = all
            .map(|(i, (&h, &r))| to(Self::way(i), [h, r]).into())
            .unzip();
        Self([high, wide]).even(rounds)
    }

    /// Height and radius at an angle.
    fn at(&self, a: f32) -> [f32; 2] {
        let x = (a + PI).rem_euclid(TAU) / TAU * Self::WAYS as f32;
        let i = x as usize % Self::WAYS;
        let of = |r: &Vec<f32>| mix(r[i], r[(i + 1) % Self::WAYS], x.fract());
        [of(&self.0[0]), of(&self.0[1])]
    }
}

/// Everything on a garment whose place on the pattern never changes.
#[derive(Clone, Debug, Default)]
pub(super) struct Trimmings {
    placket: Option<Laid>,
    pocket: Option<Laid>,
    hood: Option<Laid>,
    buttons: Vec<Pin>,
    /// Points along the two cords of a hood, with their way down.
    cords: [Vec<(f32, Pin)>; 2],
}

impl Trimmings {
    pub fn new(garment: &Garment, cut: &Cut) -> Self {
        let Garment::Top(top) = garment else {
            return Self::default();
        };
        match top.kind {
            Top::Cardigan => Self {
                placket: Some(Self::placket(top, cut)),
                buttons: Self::buttons(top, cut),
                ..Self::default()
            },
            Top::Hoodie => Self {
                pocket: Self::pocket(top, cut),
                hood: Some(Self::hood(top, cut)),
                cords: [-1.0, 1.0].map(|side| Self::cord(side, cut)),
                ..Self::default()
            },
            _ => Self::default(),
        }
    }

    /// Bands along the front edges of a cardigan.
    fn placket(top: &TopCut, cut: &Cut) -> Laid {
        Patchwork {
            shape: |s: &Spot| PLACKET - top.past_opening(s),
            uv: |s: &Spot| rib_uv((1500.0 - s.p.y) / 60.0, top.past_opening(s) / PLACKET, 1.0),
            lift: |_: &Spot| [2.6, 0.0],
            edge: Some((Hue::Trim.uv(), 2.6)),
            soft: 0,
        }
        .on(cut)
    }

    fn buttons(top: &TopCut, cut: &Cut) -> Vec<Pin> {
        let places = (0..5).map(|k| {
            let level = mix(1196.0, top.edge() + 26.0, k as f32 / 4.0);
            Vec2::new(TopCut::opening(level) + 0.5 * PLACKET, level)
        });
        let pins = places.filter_map(|at| Sewn::pin(cut, at, |s| s.p.z > 0.0, flat));
        pins.collect()
    }

    /// Pocket on the front of a hoodie.
    fn pocket(top: &TopCut, cut: &Cut) -> Option<Laid> {
        let low = top.edge() + 12.0;
        let high = (low + 138.0).min(1130.0);
        if high - low <= 60.0 || top.tucked {
            return None;
        }
        let half = |level: f32| mix(116.0, 74.0, step(level, low + 34.0, high - 6.0));
        let pocket = Patchwork {
            shape: |s: &Spot| {
                let sides = 0.86 * (half(s.p.y) - s.p.x);
                let ends = (s.p.y - low).min(high - s.p.y);
                if s.p.z > 0.0 {
                    sides.min(ends)
                } else {
                    -50.0
                }
            },
            uv: |s: &Spot| Patch::Pocket.uv(s.p.x / 118.0, (high - s.p.y) / (high - low)),
            lift: |_: &Spot| [3.4, 0.0],
            edge: Some((Hue::TopDark.uv(), 3.4)),
            soft: 0,
        };
        Some(pocket.on(cut))
    }

    fn cord(side: f32, cut: &Cut) -> Vec<(f32, Pin)> {
        let points = (0..=9).filter_map(|k| {
            let t = k as f32 / 9.0;
            let x = side * (25.0 + 5.0 * t);
            let level = 1338.0 - (112.0 + 12.0 * side) * t;
            let pin = Sewn::pin(cut, Vec2::new(x, level), |s| s.p.z > 0.0, flat)?;
            Some((t, pin))
        });
        points.collect()
    }

    /// The hood lies around the neck, thickest where it falls on the back.
    fn hood(top: &TopCut, cut: &Cut) -> Laid {
        Patchwork {
            shape: |s: &Spot| (1.0 - top.on_hood(s)[0]) * 60.0,
            uv: |s: &Spot| Patch::Hood.uv(s.around() / PI, top.on_hood(s)[0]),
            lift: |s: &Spot| {
                let [q, full] = top.on_hood(s);
                // Up from the neckline, over a crest and down to the cloth.
                let rise = step(q, 0.0, 0.20);
                let fall = 1.0 - q.clamp(0.0, 1.0).powi(4);
                let lift = 1.0 + full * (rise * fall).max(0.0).sqrt();
                let crest = 0.95 * full * step(q, 0.0, 0.16) * step(q, 0.62, 0.10);
                let back = step(s.around(), 1.6, 2.6);
                let sag = 0.55 * full * step(q, 0.35, 0.92) * back;
                [lift, crest - sag]
            },
            edge: None,
            soft: 5,
        }
        .on(cut)
    }
}

/// The edge around the neck and the axis it is seen from.
pub(super) struct Neckline {
    neck: Hull,
    ring: Ring,
}

impl Body<'_> {
    /// Knitted hem around the hips. A cardigan leaves it open in the front.
    fn hem(&self, top: &TopCut, cut: &Cut, sewn: &Sewn) -> Trim {
        if !top.ribbed() || top.tucked {
            return None;
        }
        let taut = self
            .trunk
            .taut(0.5, [self.along(top.hem), self.along(1200.0)]);
        let on_edge = |s: &Spot| s.sleeve() < 0.0 && (s.p.y - top.edge()).abs() < 1.0;
        let edge = Ring::new(&taut, sewn.edge(cut, on_edge), 2)?;
        let low = self.along(top.hem);
        let extra = 6.6 + self.under(top.hem + RIB) + 1.6 * top.loose;
        let f = taut.frame;
        let gap = if top.kind == Top::Cardigan {
            (TopCut::opening(top.edge()) + 1.0) / edge.at(0.0)[1].max(60.0)
        } else {
            0.0
        };
        let open = gap > 0.0;
        let mut m = Cloth::with_edges(Hue::TopDark);
        m.shell(
            [96, 7],
            3.2,
            [open, open, false, true],
            |_, _| Hue::TopDark.uv(),
            |u, v, lift| {
                let a = gap + (TAU - 2.0 * gap) * u;
                // It takes the cloth up where that ends.
                let [from, sewn] = edge.at(a);
                let y = mix(from + 2.0, low, v);
                let round = 1.5 * (PI * v).sin();
                let (from, way) = (f.origin + f.y * y, f.radial(a));
                let snug = taut.radius(a, y);
                let r = mix(sewn - 3.6, snug + extra + round, step(v, -0.12, 0.5));
                let [r, hard] = self.over_bottom(from, way, r);
                let least = (snug.min(r - 1.0) - 4.0).max(hard);
                let wide = self.pressed([a, y], r, least);
                Stitch::new(from + way * (wide + lift), rib_uv(u, v, 8.0))
            },
        );
        Some((Part::Top, m))
    }

    /// Knitted cuff around a wrist.
    fn cuff(&self, side: usize, top: &TopCut, cut: &Cut, sewn: &Sewn) -> Trim {
        if !top.ribbed() || top.sleeve <= 0.0 {
            return None;
        }
        let (hull, [_, low]) = self.forearm(side, [top.cuff() - 0.05, top.sleeve])?;
        let on_edge = |s: &Spot| {
            let mine = s.right == (side == 1) && s.sleeve() > 0.0;
            mine && (s.arm.t - top.cuff()).abs() < 4e-3
        };
        let edge = Ring::new(&hull, sewn.edge(cut, on_edge), 2)?;
        let mut m = Cloth::with_edges(Hue::TopDark);
        m.shell(
            [44, 6],
            2.8,
            [false, false, true, true],
            |_, _| Hue::TopDark.uv(),
            |u, v, lift| {
                let a = TAU * u;
                let [from, sewn] = edge.at(a);
                let y = mix(from + 2.0, low, v);
                let snug = hull.radius(a, y) + 3.6 + 1.4 * (PI * v).sin();
                let r = mix(sewn - 3.0, snug, step(v, -0.12, 0.5)) + lift;
                let f = hull.frame;
                Stitch::new(f.origin + f.y * y + f.radial(a) * r, rib_uv(u, v, 4.0))
            },
        );
        Some(([Part::SleeveLeft, Part::SleeveRight][side], m))
    }

    /// The neck as the axis for everything around it.
    fn neck(&self) -> Option<Hull> {
        let anchor = self.model.anchor(BoneRole::Neck)?;
        let head = self.model.anchor(BoneRole::Head)?;
        let chest = self.model.anchor(BoneRole::UpperChest)?;
        let frame = Frame::new(anchor.origin, head.origin - anchor.origin, chest.z);
        let skin = self.rack.lines(self.model, |s| {
            s.p.y > 1385.0 && s.p.y < 1480.0 && s.p.x.hypot(s.p.z + 8.0) < 62.0
        });
        Some(Hull::wrap(frame, [-30.0, 70.0], 8.0, skin))
    }

    /// Band around the neckline.
    fn collar(top: &TopCut, edge: &Neckline) -> Trim {
        let (wide, thick, knitted) = match top.kind {
            Top::Tee => (13.0, 2.4, false),
            Top::Sweater => (21.0, 3.6, true),
            _ => return None,
        };
        let neck = &edge.neck;
        let f = neck.frame;
        let mut m = Cloth::with_edges(Hue::TopDark);
        // Its upper edge keeps off the neck, in an even curve.
        let near = edge.ring.map(4, |a, [h, r]| {
            let free = neck.radius(a, h + 0.72 * wide) + 8.5;
            [h, free.max(r - 0.80 * wide).min(r)]
        });
        // From below the edge of the cloth up along the neck and back inside.
        let place = |a: f32, v: f32, lift: f32| {
            let [h, r] = edge.ring.at(a);
            let top = h + 0.72 * wide;
            let snug = near.at(a)[1].min(r);
            let t = v * 1.46 - 0.46;
            let h = mix(h, top, t);
            let r = mix(r, snug, t) + 1.8 + 1.5 * (PI * v).sin();
            let r = r.max(neck.radius(a, h) + thick + 1.6);
            // The band leans with the slope it closes.
            let out = Vec2::new(0.72 * wide, r - snug + 1e-3).normalize();
            f.origin + f.y * (h + out.y * lift) + f.radial(a) * (r + out.x * lift)
        };
        m.shell(
            [72, 5],
            thick,
            [false, false, true, false],
            |_, _| Hue::TopDark.uv(),
            |u, v, lift| {
                let uv = if knitted {
                    rib_uv(u, 1.0 - v, 6.0)
                } else {
                    Hue::Trim.uv()
                };
                Stitch::new(place(TAU * u, 1.0 - v, lift), uv)
            },
        );
        Some((Part::Top, m))
    }

    /// Finds the closed edge around the neck and lays it into an even curve.
    /// The cloth next to it comes along.
    pub(super) fn even_neckline(&self, cut: &Cut, at: &mut [Vec3]) -> Option<Neckline> {
        const SOFT: f32 = 44.0;
        let ring = cut.loops().into_iter().find(|ring| {
            ring.iter().all(|&i| {
                let s = &cut.points[i as usize].spot;
                s.p.y > 1290.0 && s.p.x < 112.0
            })
        })?;
        let neck = self.neck()?;
        let points = ring.iter().map(|&i| at[i as usize]);
        let edge = Neckline {
            ring: Ring::new(&neck, points, 9)?,
            neck,
        };
        let f = edge.neck.frame;
        let mut shift = vec![Vec3::ZERO; at.len()];
        for &i in &ring {
            let p = at[i as usize];
            let [a, ..] = edge.neck.polar(p);
            let [h, r] = edge.ring.at(a);
            shift[i as usize] = f.origin + f.y * h + f.radial(a) * r - p;
        }
        let near = |(i, p): (usize, &super::cut::Point)| {
            (p.hem > 0.0 && p.hem < SOFT && p.spot.p.y > 1250.0).then_some(i)
        };
        let near: Vec<_> = cut.points.iter().enumerate().filter_map(near).collect();
        for _ in 0..7 {
            let next: Vec<_> = near
                .iter()
                .map(|&i| {
                    let links = cut.neighbours(i);
                    let sum: Vec3 = links.iter().map(|&j| shift[j as usize]).sum();
                    sum * (0.94 / links.len().max(1) as f32)
                })
                .collect();
            for (&i, s) in near.iter().zip(next) {
                shift[i] = s;
            }
        }
        for (p, s) in at.iter_mut().zip(shift) {
            *p += s;
        }
        Some(edge)
    }

    /// Pocket, hood and front edges with the buttons and cords on them.
    fn sew_on(&self, by: &Trimmings, sewn: &Sewn) -> Trim {
        let up = self.trunk.frame.y;
        let mut m = Cloth::default();
        for laid in [&by.placket, &by.pocket, &by.hood].into_iter().flatten() {
            sewn.lay_on(laid, up, &mut m);
        }
        for &pin in &by.buttons {
            button(&mut m, sewn.at_pin(pin), 7.0, 2.8);
        }
        for cord in &by.cords {
            let points = cord.iter().map(|&(t, pin)| {
                let (p, n) = sewn.at_pin(pin);
                p + n * (3.6 + 5.0 * (1.0 - t))
            });
            let path: Vec<_> = points.collect();
            let Some(&end) = path.last().filter(|_| path.len() > 4) else {
                continue;
            };
            let last = (path.len() - 1) as f32;
            m.cord(18, Vec3::X, 2.3, Hue::Trim, |t| {
                let x = (t * last).min(last - 1e-3);
                let i = x as usize;
                path[i].lerp(path[i + 1], x.fract())
            });
            let tip = Frame::new(end, end - path[path.len() - 2], Vec3::Z);
            m.bead(tip.at(0.0, 4.0, 0.0), tip.axes(3.4, 8.0, 3.4), Hue::Silver);
        }
        Some((Part::Top, m))
    }

    /// Waistband with its loops and a button.
    fn waistband(&self, legs: &LegCut) -> Trim {
        let sport = legs.kind == Bottom::Leggings;
        let high = if sport { 46.0 } else { 33.0 };
        let (top, low) = (self.along(legs.waist + 1.5), self.along(legs.waist - high));
        let hips = &self.pelvis;
        let f = hips.frame;
        // The pelvis has its own axis.
        let base = (self.trunk.frame.origin - f.origin).dot(f.y);
        let extra = if sport { 8.0 } else { 9.4 };
        let mut m = Cloth::with_edges(Hue::BottomDark);
        m.shell(
            [84, 4],
            2.4,
            [false, false, true, true],
            |_, _| Hue::BottomDark.uv(),
            |u, v, lift| {
                let a = TAU * u;
                let y = base + mix(top, low, v);
                let round = 0.8 * (PI * v).sin();
                let uv = if sport {
                    Hue::BottomDark.uv()
                } else {
                    Patch::Waist.uv(to_and_fro(u, 2.0), v)
                };
                Stitch::new(hips.at(a, y, extra + round + lift), uv)
            },
        );
        if sport {
            return Some((Part::Bottom, m));
        }
        if legs.is_long() {
            for a in [0.62, 1.75, 2.75, -0.62, -1.75, -2.75_f32] {
                let ends = hips.down(a, [base + top + 2.0, base + low - 5.0], 13.6);
                let across = f.radial(a + 0.5 * PI) * 4.4;
                let paint = |_: f32, _: f32| Hue::Bottom.uv();
                m.band(3, paint, 1.8, |t| (ends[0].lerp(ends[1], t), across));
            }
        }
        let y = base + 0.5 * (top + low);
        let front = Frame::new(hips.at(0.0, y, extra + 2.6), f.y, f.z);
        if legs.kind == Bottom::Shorts {
            for side in [-1.0_f32, 1.0] {
                m.cord(12, f.z, 2.0, Hue::Trim, |t| {
                    let x = side * (3.0 + 13.0 * t);
                    front.at(x, -6.0 - 74.0 * t, 1.0 + 5.0 * (PI * t).sin())
                });
            }
            m.bead(front.origin, front.axes(5.4, 4.2, 3.0), Hue::Trim);
        } else {
            m.bead(front.origin, front.axes(7.4, 7.4, 2.6), Hue::Gold);
        }
        Some((Part::Bottom, m))
    }

    /// The toes of a sock share one round cap.
    fn sock_toe(&self, side: usize) -> Trim {
        let foot = self.feet[side].as_ref()?;
        let f = foot.hull.frame;
        // From the ball to a little beyond the longest toe.
        let (from, end) = (foot.ball - 32.0, foot.ends[1] + 7.0);
        let mut m = Cloth::default();
        m.sheet([40, 11], |u, v| {
            // U runs against the axis, which points to the toes.
            let a = -TAU * u;
            let y = mix(from, end, (0.5 * PI * v).sin());
            let near = ((y - end) / 18.0 + 1.0).clamp(0.0, 1.0);
            let round = (1.0 - near * near).max(0.0).sqrt();
            // Toes are rounder than the lines between their joints.
            let ease = mix(2.4, 4.6, step(v, 0.1, 0.45));
            let r = (foot.hull.radius(a, y.min(end - 17.0)) + ease) * round;
            Stitch::new(f.origin + f.y * y + f.radial(a) * r, Hue::Sock.uv())
        });
        Some(([Part::SockLeft, Part::SockRight][side], m))
    }
}

fn button(m: &mut Cloth, (at, n): (Vec3, Vec3), size: f32, lift: f32) {
    let f = Frame::new(at + n * lift, Vec3::Y, n);
    m.bead(f.origin, f.axes(size, size, 2.4), Hue::Pearl);
    m.cord(16, n, 1.0, Hue::Pearl, |t| {
        let (s, c) = (TAU * t).sin_cos();
        f.at(0.78 * size * s, 0.78 * size * c, 1.7)
    });
}

/// Something sewn onto a garment and the part it belongs to.
type Trim = Option<(Part, Cloth)>;

/// The work on everything that is sewn onto a draped garment. Nothing in it
/// waits for anything else.
pub(super) fn trims<'a>(
    body: &'a Body,
    ready: &'a Ready,
    sewn: &'a Sewn,
    neck: Option<&'a Neckline>,
) -> Vec<Box<dyn FnOnce() -> Trim + Send + 'a>> {
    let cut = &ready.cut;
    match &ready.garment {
        Garment::Top(top) => vec![
            Box::new(move || Body::collar(top, neck?)),
            Box::new(move || body.hem(top, cut, sewn)),
            Box::new(move || body.cuff(0, top, cut, sewn)),
            Box::new(move || body.cuff(1, top, cut, sewn)),
            Box::new(move || body.sew_on(&ready.trimmings, sewn)),
        ],
        Garment::Legs(legs) if legs.high >= legs.waist => {
            vec![Box::new(move || body.waistband(legs))]
        }
        Garment::Socks(socks) if socks.is_seen_whole() => vec![
            Box::new(move || body.sock_toe(0)),
            Box::new(move || body.sock_toe(1)),
        ],
        Garment::Legs(_) | Garment::Socks(_) | Garment::Base(_) => Vec::new(),
    }
}
