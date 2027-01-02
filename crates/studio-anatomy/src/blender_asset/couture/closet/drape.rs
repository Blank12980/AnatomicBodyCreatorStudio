//! Draping. In every frame each point of the cloth finds its place around the
//! posed body: close to the skin on the shoulders, straight down from the
//! chest, around the middle of an arm or a leg. The cloth is then smoothed
//! like a real one, and nothing of it may sink into the skin.
use super::super::super::astra::{Fitting, Frame};
use super::super::super::{BoneRole, EvaluatedVertex};
use super::cut::{Cut, Point, Rack, Ready};
use super::dents::{Dents, Rest};
use super::hull::Hull;
use super::measure::{Measure, Spot, NAPE};
use super::paint::Hue;
use super::pattern::{mix, step, Garment, LegCut, SockCut, TopCut};
use super::sewn::{Finish, Parts, Sewn};
use super::skirt::Bell;
use super::trims::{self, Neckline};
use super::{joined, Bottom, Closet, Part, Shoes, Socks, Top, Vec3};
use std::sync::OnceLock;

/// The two bones of an arm or a leg in a pose, rounded at the middle joint.
#[derive(Clone, Copy)]
pub(super) struct Limb([Vec3; 3]);

impl Limb {
    const ROUND: f32 = 0.18;

    /// Point of the axis and the way down the limb. Beyond the ends it goes
    /// straight on.
    pub fn axis(&self, t: f32) -> (Vec3, Vec3) {
        let [a, b, c] = self.0;
        let k = Self::ROUND;
        if t <= 1.0 - k {
            (a + (b - a) * t, (b - a).normalize_or(Vec3::NEG_Y))
        } else if t >= 1.0 + k {
            (b + (c - b) * (t - 1.0), (c - b).normalize_or(Vec3::NEG_Y))
        } else {
            let u = (t - 1.0 + k) / (2.0 * k);
            let (from, to) = (b + (a - b) * k, b + (c - b) * k);
            let (p, q) = (from.lerp(b, u), b.lerp(to, u));
            (p.lerp(q, u), (q - p).normalize_or(Vec3::NEG_Y))
        }
    }

    /// How much the cloth has to give way along itself: only around a joint
    /// that is bent a lot.
    fn slip(&self, t: f32) -> f32 {
        let [a, b, c] = self.0;
        let bend = 1.0 - (b - a).normalize_or_zero().dot((c - b).normalize_or_zero());
        STILL + 0.4 * step(bend, 0.4, 1.2) * bump((t - 0.6) / 0.8)
    }

    /// How far a wide sleeve can stand off the axis at `c`. Inside a bent
    /// joint both halves of the limb share the room between them.
    fn room(&self, t: f32, c: Vec3, way: Vec3) -> f32 {
        let [a, b, end] = self.0;
        let half = (a - b).normalize_or_zero() - (end - b).normalize_or_zero();
        let side = half.normalize_or_zero() * if t < 1.0 { 1.0 } else { -1.0 };
        let closing = -way.dot(side);
        if closing < 0.05 {
            f32::INFINITY
        } else {
            ((c - b).dot(side) - 1.0).max(0.0) / closing
        }
    }
}

/// A bare foot around the way from its heel to its toes.
#[derive(Clone)]
pub(super) struct BareFoot {
    pub hull: Hull,
    /// Way along the axis to the middle of the ball.
    pub ball: f32,
    /// The same to the back of the heel and to the end of the longest toe.
    pub ends: [f32; 2],
    /// The leg above the ankle, around the way to the knee.
    pub shin: Hull,
}

/// The posed body as the clothes need it, in posed millimetres.
pub(super) struct Body<'a> {
    pub model: &'a Fitting<'a>,
    pub closet: &'a Closet,
    pub rack: &'a Rack,
    /// Trunk and thighs around the line from the hips to the neck.
    pub trunk: Hull,
    /// Hips and thighs in the frame of the pelvis.
    pub hips: Hull,
    /// The same without the thighs, which carry no waistband when they rise.
    pub pelvis: Hull,
    /// The skirt or the trousers, when they are worn.
    pub bell: Option<Bell>,
    pub trousers: Option<LegCut>,
    pub arms: [Option<Limb>; 2],
    pub legs: [Option<Limb>; 2],
    pub feet: [Option<BareFoot>; 2],
    /// Posed length of the trunk against the bind pose.
    stretch: f32,
    /// Girth of the limbs against the pattern sheet.
    girth: [f32; 2],
    /// Where the arms press into the cloth on the trunk.
    pub dents: Option<Dents>,
    /// Where long trousers rest on the feet, once the shoes are ready.
    rests: OnceLock<[Option<Rest>; 2]>,
    /// The finished trousers around the axis of the pelvis, and the height at
    /// which they end.
    cover: OnceLock<(Hull, f32)>,
}

impl Rack {
    /// Edges of the posed skin between places that are kept.
    pub fn lines<'a>(
        &'a self,
        model: &'a Fitting,
        keep: impl Fn(&Spot) -> bool + 'a,
    ) -> impl Iterator<Item = [Vec3; 2]> + 'a {
        let kept = move |e: &&[u32; 2]| e.iter().all(|&i| keep(&self.sheet[i as usize]));
        let place = |&i: &u32| model.posed[i as usize].pos / model.scale;
        let edges = self.edges.iter().filter(kept);
        edges.map(move |[a, b]| [place(a), place(b)])
    }
}

impl<'a> Body<'a> {
    pub fn new(model: &'a Fitting<'a>, closet: &'a Closet, rack: &'a Rack) -> Option<Self> {
        use BoneRole::*;
        let anchor = |role| model.anchor(role);
        let (hip, neck) = (anchor(Hips)?, anchor(Neck)?);
        let line = neck.origin - hip.origin;
        let frame = Frame::new(hip.origin, line, hip.z + neck.z);
        let sheet = &rack.sheet;
        let mm = |v: &EvaluatedVertex| v.pos / model.scale;
        let trunk = || {
            let skin = |s: &Spot| s.p.y > 560.0 && s.p.y < 1430.0 && s.sleeve() < 2.0;
            let ends = [-330.0, line.length() + 20.0];
            Hull::wrap(frame, ends, 10.0, rack.lines(model, skin))
        };
        let hips = |low: f32| {
            let skin = move |s: &Spot| s.p.y > low && s.p.y < 1100.0 && s.sleeve() < 0.0;
            Hull::wrap(hip, [-190.0, 170.0], 10.0, rack.lines(model, skin))
        };
        let limb = |roles: [BoneRole; 3]| {
            let [a, b, c] = roles.map(anchor);
            Some(Limb([a?.origin, b?.origin, c?.origin]))
        };
        let rest = rack.measure.height(NAPE) - rack.measure.height(906.8);
        let stretch = line.length() / rest;
        // Legs hang at their own length, the trunk above them stretches.
        let along = |level: f32| {
            let y = rack.measure.height(level) - rack.measure.height(906.8);
            y * if level > 906.8 { stretch } else { 1.0 }
        };
        // A step lifts the shoes into a long skirt.
        let sole = if closet.shoes == Shoes::None {
            0.0
        } else {
            14.0
        };
        let leg = |s: &Spot| s.p.y < 1090.0 && s.sleeve() < 0.0;
        let bell = || {
            let below = rack.edges.iter().filter_map(|e| {
                let ends = e.map(|i| (&sheet[i as usize], &model.posed[i as usize]));
                let worn = ends.iter().all(|(s, _)| leg(s));
                worn.then(|| {
                    ends.map(|(s, v)| mm(v) + v.normal * (sole * step(s.p.y, 124.0, 96.0)))
                })
            });
            Bell::fit(closet, hip, along, below)
        };
        let arms = [
            limb([UpperArmL, LowerArmL, HandL]),
            limb([UpperArmR, LowerArmR, HandR]),
        ];
        let size = rack.measure.foot.size;
        let foot = |right: bool, roles: [BoneRole; 3]| {
            let [foot, toes, knee] = roles.map(anchor);
            let (foot, toes, knee) = (foot?, toes?, knee?);
            let ahead = Frame::new(foot.origin, foot.y, toes.origin - foot.origin);
            let mine = || {
                let all = sheet.iter().zip(model.posed);
                all.filter(|(s, _)| s.right == right && s.p.y < 114.0)
                    .map(|(s, v)| (s, mm(v)))
            };
            // Middle of the toes between two ways ahead on the sheet.
            let middle = |from: f32, to: f32| {
                let toes = mine().filter(|(s, _)| s.p.z > from && s.p.z < to);
                let ends = toes.fold((Vec3::MAX, Vec3::MIN), |(a, b), (_, p)| {
                    let q = ahead.local(p);
                    (a.min(q), b.max(q))
                });
                (ends.0.x < ends.1.x).then(|| 0.5 * (ends.0 + ends.1))
            };
            let ball = middle(118.0, 142.0)?;
            let heel = ahead.at(0.0, -34.0 * size.y, 0.0);
            let ball = ahead.at(ball.x, ball.y, ball.z);
            let frame = Frame::new(heel, ball - heel, ahead.y);
            let ways = mine().map(|(_, p)| frame.local(p).y);
            let ends = ways.fold([0.0_f32; 2], |[a, b], y| [a.min(y), b.max(y)]);
            Some(BareFoot {
                hull: Hull::wrap(
                    frame,
                    [ends[0] - 12.0, ends[1] + 12.0],
                    8.0,
                    rack.lines(model, |s| s.right == right && s.p.y < 114.0),
                ),
                ball: frame.local(ball).y,
                ends,
                shin: Hull::wrap(
                    Frame::new(foot.origin, knee.origin - foot.origin, knee.z),
                    [12.0, 330.0],
                    12.0,
                    rack.lines(model, |s| {
                        let leg = s.right == right && s.sleeve() < 0.0;
                        leg && s.p.y > 80.0 && s.p.y < 430.0
                    }),
                ),
            })
        };
        let trousers = LegCut::new(closet);
        let long = trousers.is_some_and(|legs| legs.is_long());
        let shod = closet.shoes != Shoes::None || closet.socks != Socks::None || long;
        let foot = |right: bool| {
            let roles = if right {
                [FootR, ToesR, LowerLegR]
            } else {
                [FootL, ToesL, LowerLegL]
            };
            let seen = shod && rack.limbs.has_foot(right);
            seen.then(|| foot(right, roles)).flatten()
        };
        let dents =
            || TopCut::new(closet).map(|_| Dents::new(frame, rack, model, Self::sleeved(closet)));
        // Each part of the body is measured on its own.
        let (trunk, [hips, pelvis], bell, feet, dents) = std::thread::scope(|s| {
            let hips = [680.0, 850.0].map(|low| s.spawn(move || hips(low)));
            let (bell, dents) = (s.spawn(bell), s.spawn(dents));
            let feet = [false, true].map(|right| {
                let foot = &foot;
                s.spawn(move || foot(right))
            });
            let trunk = trunk();
            let feet = feet.map(joined);
            (trunk, hips.map(joined), joined(bell), feet, joined(dents))
        });
        Some(Self {
            model,
            closet,
            rack,
            trunk,
            hips,
            pelvis,
            bell,
            trousers,
            arms,
            legs: [
                limb([UpperLegL, LowerLegL, FootL]),
                limb([UpperLegR, LowerLegR, FootR]),
            ],
            feet,
            stretch,
            girth: rack.measure.girth(),
            dents,
            rests: OnceLock::new(),
            cover: OnceLock::new(),
        })
    }

    /// Long trousers fall over the shoes, which are ready before them.
    pub fn rest_on(&self, shoes: &Parts) {
        self.rests.get_or_init(|| {
            std::array::from_fn(|side| {
                let foot = self.feet[side].as_ref()?;
                let frame = foot.hull.frame;
                let shoe = shoes.get(&[Part::ShoeLeft, Part::ShoeRight][side]);
                let Some(shoe) = shoe else {
                    return Some(Rest {
                        hull: foot.hull.clone(),
                        ends: foot.ends,
                        off: 5.0,
                    });
                };
                let heights = shoe.vertices.iter().map(|v| frame.local(v.pos).y);
                let ends = heights.fold([f32::MAX, f32::MIN], |[a, b], y| [a.min(y), b.max(y)]);
                let points = shoe.vertices.iter().map(|v| v.pos);
                Some(Rest {
                    hull: Hull::around(frame, ends, 8.0, points),
                    ends,
                    off: 3.0,
                })
            })
        });
    }

    /// A top hangs over the finished trousers with all their folds.
    pub fn cover(&self, trousers: &Parts) {
        let f = self.hips.frame;
        let parts = [Part::Bottom, Part::LegLeft, Part::LegRight];
        let cloth = parts.iter().filter_map(|part| trousers.get(part));
        let outer = cloth
            .flat_map(|m| &m.vertices)
            .filter(|v| v.color[3] > 0.85);
        let points: Vec<_> = outer
            .map(|v| v.pos)
            .filter(|p| (-190.0..170.0).contains(&f.local(*p).y))
            .collect();
        if points.is_empty() {
            return;
        }
        let end = points
            .iter()
            .map(|p| f.local(*p).y)
            .fold(f32::MIN, f32::max);
        let points = points.into_iter();
        self.cover
            .get_or_init(|| (Hull::around(f, [-190.0, end], 10.0, points), end));
    }

    /// How far the shaft of a shoe stands off the shin.
    fn shaft(&self) -> f32 {
        match self.closet.shoes {
            Shoes::HighTops => 19.0,
            Shoes::Boots => 18.0,
            Shoes::None | Shoes::Sneakers | Shoes::Loafers => 0.0,
        }
    }

    /// What a sleeve adds to the arm. The shoulder is none of its parts.
    fn sleeved(closet: &Closet) -> impl Fn(&Spot) -> Option<f32> {
        let top = TopCut::new(closet);
        move |s| {
            let free = s.sleeve() > 0.0 && s.arm.t > 0.42;
            let cloth = top.filter(|top| s.arm.t < top.sleeve);
            free.then(|| cloth.map_or(2.0, |top| 6.0 + 15.0 * top.loose))
        }
    }

    /// Dents of the arms in cloth around another axis.
    pub fn dents(&self, frame: Frame) -> Dents {
        Dents::new(frame, self.rack, self.model, Self::sleeved(self.closet))
    }

    pub fn measure(&self) -> &Measure {
        &self.rack.measure
    }

    /// Height on the axis of the trunk for a height on the pattern sheet.
    pub fn along(&self, level: f32) -> f32 {
        let m = self.measure();
        (m.height(level) - m.height(906.8)) * self.stretch
    }

    /// Thickness of what lies under a top at a height.
    pub fn under(&self, level: f32) -> f32 {
        let waist = Garment::waist(self.closet);
        let below = waist.map_or(0.0, |y| step(level, y + 14.0, y + 2.0));
        // An open cardigan has something on below it.
        let base = if self.closet.top == Top::Cardigan {
            2.4
        } else {
            0.0
        };
        if self.closet.tucked {
            base
        } else {
            base.max(5.5 * below)
        }
    }

    /// A tucked top keeps inside the waistband.
    fn in_waistband(&self, level: f32, from: Vec3, way: Vec3, wide: f32) -> f32 {
        let Some(waist) = Garment::waist(self.closet) else {
            return wide;
        };
        let share = step(level, waist + 32.0, waist + 13.0);
        if share <= 0.0 {
            return wide;
        }
        let place = from + way * wide;
        let hull = self.bell.as_ref().map_or(&self.pelvis, |bell| &bell.hull);
        let [a, y, r] = hull.polar(place);
        wide + (hull.radius(a, y) + 4.6 - r).min(0.0) * share
    }
}

/// The weave stays where it lies, or drawings on it would warp.
const STILL: f32 = 0.05;

/// Place of a point before the cloth settles.
struct Hung {
    at: Vec3,
    /// Skin below it with the way out, and the least distance to keep.
    skin: Vec3,
    out: Vec3,
    least: f32,
    /// Share of the smoothing along the cloth.
    slip: f32,
}

impl Hung {
    /// The point itself, or the nearest one that is clear of the skin.
    fn clear(&self, p: Vec3) -> Vec3 {
        let gap = (p - self.skin).dot(self.out);
        p + self.out * (self.least - gap).max(0.0)
    }
}

/// Direction across the axis of a limb and the distance from it.
fn across(p: Vec3, c: Vec3, along: Vec3) -> (Vec3, f32) {
    let v = p - c;
    let v = v - along * v.dot(along);
    let r = v.length();
    (v / r.max(1e-3), r)
}

fn bump(x: f32) -> f32 {
    if (0.0..1.0).contains(&x) {
        (std::f32::consts::PI * x).sin().powi(2)
    } else {
        0.0
    }
}

impl Body<'_> {
    /// Around an arm or a leg: at least `r` from the skin, hanging down a
    /// little where there is room for it.
    fn sleeve(&self, limb: &Limb, t: f32, p: Vec3, radius: impl Fn(f32) -> f32) -> Vec3 {
        let (c, along) = limb.axis(t);
        let (way, r) = across(p, c, along);
        let wide = radius(r);
        let wide = wide.min(limb.room(t, c, way).max(r + 3.4));
        let down = Vec3::NEG_Y - along * Vec3::NEG_Y.dot(along);
        c + way * wide + down * (0.34 * (wide - r - 7.0).max(0.0))
    }

    /// An untucked top lies over the trousers or the skirt below it. The
    /// second distance is where a hand that presses it meets the trousers.
    pub(super) fn over_bottom(&self, from: Vec3, way: Vec3, wide: f32) -> [f32; 2] {
        let place = from + way * wide;
        if let Some(bell) = &self.bell {
            let [a, y, r] = bell.hull.polar(place);
            let share = step(y, bell.top + 24.0, bell.top + 4.0);
            let need = (bell.radius(a, y) + 15.0 - r) * share;
            [wide + need.max(0.0), 0.0]
        } else if let Some(legs) = &self.trousers {
            let [a, y, r] = self.hips.polar(place);
            let m = self.measure();
            let level = m.level(m.height(906.8) + y);
            let share = step(level, legs.waist + 26.0, legs.waist + 6.0);
            let skin = self.hips.eased(a, y, legs.off_thigh(level) + 2.6);
            let cloth = self.cover.get().map_or(0.0, |(hull, end)| {
                (hull.radius(a, y) + 3.6) * step(y, end + 26.0, end + 6.0)
            });
            let need = (skin.max(cloth) - r) * share;
            [
                wide + need.max(0.0),
                (wide + cloth - 1.6 - r) * step(share, 0.5, 1.0),
            ]
        } else {
            [wide, 0.0]
        }
    }

    fn hang_top(&self, cut: &TopCut, taut: &Hull, point: &Point, [p, n]: [Vec3; 2]) -> Hung {
        let s = &point.spot;
        let loose = cut.loose;
        let level = s.p.y;
        let under = self.under(level);
        let close = p + n * (5.4 + 4.6 * loose);
        if s.sleeve() > 0.0 {
            let mut out = Hung {
                at: close,
                skin: p,
                out: n,
                least: 4.2,
                slip: STILL,
            };
            let Some(limb) = &self.arms[usize::from(s.right)] else {
                return out;
            };
            let t = s.arm.t;
            out.slip = limb.slip(t);
            let mm = if t < 1.0 {
                279.0 * t
            } else {
                279.0 + 244.0 * (t - 1.0)
            };
            let end = cut.cuff();
            let girth = self.girth[0];
            let ease = 5.6 + 7.0 * loose;
            let wide = self.sleeve(limb, t, p, |r| {
                if cut.sleeve < 1.0 {
                    // A short sleeve opens towards its hem.
                    let open = (2.0 + 15.0 * loose) * step(t, 0.05, end);
                    return (r + ease + open).max(girth * (45.0 + 14.0 * loose));
                }
                let even = girth * mix(47.0 + 19.0 * loose, 39.0 + 25.0 * loose, step(t, 0.2, 1.4));
                let full = (r + ease).max(even);
                if !cut.ribbed() {
                    return full.min(r + ease + 24.0);
                }
                // Gathered over the cuff.
                let left = (end - t) * 244.0;
                let gather = full + (4.0 + 7.0 * loose) * bump(left / 92.0);
                mix(r + 6.0, gather, step(left, -4.0, 26.0).sqrt())
            });
            out.at = close.lerp(wide, step(mm, 26.0, 96.0));
            return out;
        }
        let [a, y, r] = taut.polar(p);
        // Hips and thighs move below the cloth, its hem stays even.
        let own = self.along(level);
        let y = y - self.along(level + point.below) + own;
        let y = mix(y, own, step(level, 1090.0, 930.0));
        let hem = level - cut.edge();
        let straight = step(level, 1350.0, 1110.0);
        let mut ease = 6.2 + 4.0 * loose + straight * (1.0 + 19.0 * loose) + under;
        let mut sag = 0.0;
        if cut.ribbed() && !cut.tucked {
            let rib = 8.0 + under;
            ease = mix(rib, ease + 7.0 + 7.0 * loose, step(hem, -6.0, 30.0).sqrt());
            sag = (7.0 + 10.0 * loose) * bump((hem + 8.0) / 64.0);
        } else if cut.tucked {
            let waist = Garment::waist(self.closet).unwrap_or(1010.0);
            // One row of the cloth goes straight down behind the waistband.
            // The fold above it rests on the edge and does not hang over it.
            let over = level - waist;
            ease = mix(5.4, ease, step(over, 8.0, 50.0).sqrt());
            let full = (5.0 + 9.0 * loose) * bump((over - 4.0) / 58.0);
            sag = full.min((over - 4.0).max(0.0));
        } else {
            ease += 5.0 * loose * step(hem, 160.0, 0.0);
        }
        let least = 5.2 + under;
        let hold = if point.below > 0.0 { 0.0 } else { r + least };
        let y = y - sag;
        let f = taut.frame;
        let (from, way) = (f.origin + f.y * y, f.radial(a));
        let wide = (taut.radius(a, y) + ease).max(hold);
        let [wide, hard] = if cut.tucked {
            [self.in_waistband(level, from, way, wide), 0.0]
        } else if level < 1110.0 {
            self.over_bottom(from, way, wide)
        } else {
            [wide, 0.0]
        };
        let hung = from + way * self.pressed([a, y], wide, hold.max(hard));
        let share = step(level, 1372.0, 1236.0) * step(-s.sleeve(), 2.0, 34.0 + 44.0 * loose);
        // Around the hips the hull alone holds the cloth, thighs move below.
        let free = if cut.tucked {
            0.0
        } else {
            step(level, 980.0, 930.0)
        };
        Hung {
            at: close.lerp(hung, share),
            skin: p,
            out: n.lerp(way, free).normalize_or(way),
            least: if point.below > 0.0 || free >= 1.0 {
                f32::NEG_INFINITY
            } else if cut.tucked {
                mix(2.6, least, step(level - cut.hem, 14.0, 40.0))
            } else {
                least
            },
            slip: STILL,
        }
    }

    fn hang_leg(&self, cut: &LegCut, point: &Point, [p, n]: [Vec3; 2]) -> Hung {
        let s = &point.spot;
        let level = s.p.y;
        let loose = cut.loose;
        let suit = step(level, 850.0, 890.0);
        if cut.kind == Bottom::Leggings {
            // The rib of a sock ends below it.
            let least = 2.4 + 3.2 * suit + 1.8 * step(level, 165.0, 146.0);
            let [a, y, _] = self.pelvis.polar(p);
            let flat = self.pelvis.at(a, y, least + 0.6);
            let close = p + n * (least + 0.5);
            let share = 0.45 * step(level, 850.0, 910.0);
            return Hung {
                at: close.lerp(flat, share),
                skin: p,
                out: n,
                least,
                slip: STILL,
            };
        }
        // The skin folds where the legs meet and needs more room.
        let fork = bump((level - 770.0) / 150.0) * step(s.p.x, 62.0, 30.0);
        let least = 3.4 + 2.4 * suit + 4.0 * fork;
        let close = p + n * (least + 2.0 + 4.0 * loose);
        let mut at = close;
        let [a, y, _] = self.pelvis.polar(p);
        let hung = self.pelvis.at(a, y, cut.hip_ease(level));
        let share = match cut.kind {
            Bottom::Jeans => 0.72,
            _ => 0.9,
        };
        at = at.lerp(hung, share * step(level, 836.0, 900.0));
        let mut slip = STILL;
        if let Some(limb) = &self.legs[usize::from(s.right)] {
            let t = s.leg.t;
            slip = limb.slip(t);
            let girth = self.girth[1];
            let end = cut.cuff;
            let wide = self.sleeve(limb, t, p, |r| {
                let r = if point.below > 0.0 { 40.0 } else { r };
                let ease = least + 2.4 + 5.0 * loose;
                if cut.kind == Bottom::Shorts {
                    let open = (3.0 + 30.0 * loose) * step(level, 842.0, end);
                    return r + ease + open;
                }
                let knee = girth * (56.0 + 40.0 * loose);
                let hem = girth * cut.hem_width();
                let even = mix(knee, hem, step(t, 0.95, 1.9));
                (r + ease).max(even * step(t, 0.10, 0.80))
            });
            at = at.lerp(wide, step(level, 838.0, 770.0));
            if let Some(other) = &self.legs[usize::from(!s.right)] {
                // Wide legs share the room between them.
                let (own, _) = limb.axis(t);
                let way = own - other.axis(t).0;
                let far = way.length();
                let near = (at - own).dot(way / far.max(1.0)) + 0.5 * far - 1.5;
                let share = step(level, 810.0, 740.0) * step(far, 40.0, 90.0);
                at -= way / far.max(1.0) * (near.min(0.0) * share);
            }
        }
        Hung {
            at,
            skin: p,
            out: n,
            least: if point.below > 0.0 {
                f32::NEG_INFINITY
            } else {
                least
            },
            slip,
        }
    }

    /// Trouser legs fall over the shoes instead of through them.
    fn over_shoes(&self, legs: &LegCut, cut: &Cut, hung: &mut [Hung]) {
        let Some(rests) = self.rests.get() else {
            return;
        };
        let off = self.shaft();
        for (side, (foot, rest)) in self.feet.iter().zip(rests).enumerate() {
            let (Some(foot), Some(rest)) = (foot, rest) else {
                continue;
            };
            let low = |s: &Spot| s.right == (side == 1) && s.p.y < 340.0;
            let points = cut.points.iter().enumerate();
            let ids: Vec<_> = points
                .filter(|(_, q)| low(&q.spot))
                .map(|(i, _)| i)
                .collect();
            let shin = &foot.shin;
            let mut cloth: Vec<_> = ids
                .iter()
                .map(|&i| {
                    let p = hung[i].at;
                    let [a, y, r] = shin.polar(p);
                    let deep = if off > 0.0 && y < off * 11.5 {
                        (shin.radius(a, y) + off - r).max(0.0)
                    } else {
                        0.0
                    };
                    let above = cut.points[i].spot.p.y - legs.cuff;
                    (above, p + shin.frame.radial(a) * deep)
                })
                .collect();
            let ways = rest.carry(shin, &mut cloth);
            for ((&i, (_, mut at)), mut way) in ids.iter().zip(cloth).zip(ways) {
                // A wide leg brushes against the other shoe on its way.
                if let Some(out) = rests[1 - side].as_ref().and_then(|r| r.around(&mut at)) {
                    way = out;
                }
                let h = &mut hung[i];
                if at != h.at {
                    // The leather holds it from now on, not the skin below.
                    (h.skin, h.out, h.least) = (at, way, 0.0);
                    h.at = at;
                }
            }
        }
    }

    /// Cloth on the trunk gives way to an arm that rests against it. `wide`
    /// is its distance from the axis, `least` keeps it off the skin.
    pub(super) fn pressed(&self, [a, y]: [f32; 2], wide: f32, least: f32) -> f32 {
        let dent = self.dents.as_ref().map_or(wide, |dents| dents.at(a, y));
        dent.max(least).min(wide)
    }

    /// Smooths the cloth. It slides out of the skin along the way out.
    fn settle(cut: &Cut, hung: &[Hung], rounds: usize) -> Vec<Vec3> {
        let mut at: Vec<_> = hung.iter().map(|h| h.at).collect();
        let mut next = at.clone();
        for round in 0..=rounds {
            for (i, point) in cut.points.iter().enumerate() {
                let mut p = at[i];
                let h = &hung[i];
                if round < rounds {
                    p += match point.rim {
                        Some([a, b]) => ((at[a as usize] + at[b as usize]) * 0.5 - p) * 0.5,
                        None => {
                            let near = cut.neighbours(i);
                            let sum = near.iter().map(|&j| at[j as usize]).sum::<Vec3>();
                            let way = sum / near.len().max(1) as f32 - p;
                            h.out * ((0.6 - h.slip) * way.dot(h.out)) + way * h.slip
                        }
                    };
                }
                next[i] = h.clear(p);
            }
            std::mem::swap(&mut at, &mut next);
        }
        at
    }

    /// Takes the small steps out of the open edges. A sewn edge is stiffer
    /// than the skin below it is even.
    fn even_rims(cut: &Cut, hung: &[Hung], at: &mut [Vec3]) {
        let rim = |(i, p): (usize, &Point)| p.rim.map(|[a, b]| (i, a as usize, b as usize));
        let rims: Vec<_> = cut.points.iter().enumerate().filter_map(rim).collect();
        for _ in 0..6 {
            let next: Vec<_> = rims
                .iter()
                .map(|&(i, a, b)| {
                    let p = at[i].lerp((at[a] + at[b]) * 0.5, 0.6);
                    let h = &hung[i];
                    let gap = (p - h.skin).dot(h.out);
                    p + h.out * (0.45 * h.least - gap).max(0.0)
                })
                .collect();
            for (&(i, ..), p) in rims.iter().zip(next) {
                at[i] = p;
            }
        }
    }

    /// The draped cloth, and the neckline of a top.
    fn drape(&self, garment: &Garment, cut: &Cut) -> (Sewn, Option<Neckline>) {
        let scale = self.model.scale;
        let skin = |q: &Point| {
            let (p, n) = q.on.on(self.model.posed);
            [p / scale, n]
        };
        let hung = match garment {
            Garment::Top(top) => {
                let share = mix(0.25, 1.0, step(top.loose, 0.0, 0.8));
                let taut = self
                    .trunk
                    .taut(share, [self.along(top.edge()), self.along(1390.0)]);
                hang(cut, |q| self.hang_top(top, &taut, q, skin(q)))
            }
            Garment::Base(_) => hang(cut, |q| Self::hang_base(skin(q))),
            Garment::Legs(legs) => {
                let mut hung = hang(cut, |q| self.hang_leg(legs, q, skin(q)));
                if legs.is_long() {
                    self.over_shoes(legs, cut, &mut hung);
                }
                hung
            }
            Garment::Socks(socks) => hang(cut, |q| Self::hang_sock(socks, &q.spot, skin(q))),
        };
        let rounds = match garment {
            Garment::Top(top) => 5 + (7.0 * top.loose) as usize,
            Garment::Legs(legs) if legs.kind == Bottom::Leggings => 4,
            Garment::Legs(_) => 8,
            Garment::Base(_) | Garment::Socks(_) => 3,
        };
        let mut at = Self::settle(cut, &hung, rounds);
        let neck = match garment {
            Garment::Top(_) => self.even_neckline(cut, &mut at),
            _ => None,
        };
        if neck.is_some() {
            for (p, h) in at.iter_mut().zip(&hung) {
                *p = h.clear(*p);
            }
            Self::even_rims(cut, &hung, &mut at);
        }
        (Sewn::new(cut, at), neck)
    }

    fn hang_base([p, n]: [Vec3; 2]) -> Hung {
        Hung {
            at: p + n * 3.4,
            skin: p,
            out: n,
            least: 2.8,
            slip: STILL,
        }
    }

    fn hang_sock(cut: &SockCut, s: &Spot, [p, n]: [Vec3; 2]) -> Hung {
        let rib = 0.9 * step(cut.top - s.p.y, 24.0, 18.0);
        Hung {
            at: p + n * (1.9 + rib),
            skin: p,
            out: n,
            least: 1.5 + rib,
            slip: STILL,
        }
    }
}

/// First places of all points of a garment, worked out side by side.
fn hang(cut: &Cut, place: impl Fn(&Point) -> Hung + Sync) -> Vec<Hung> {
    const SHARE: usize = 2500;
    let place = &place;
    std::thread::scope(|s| {
        let mut shares = cut.points.chunks(SHARE);
        let own = shares.next().unwrap_or_default();
        let work: Vec<_> = shares
            .map(|share| s.spawn(move || share.iter().map(place).collect::<Vec<_>>()))
            .collect();
        let mut all: Vec<_> = own.iter().map(place).collect();
        all.extend(work.into_iter().flat_map(joined));
        all
    })
}

impl Body<'_> {
    /// A garment cut from the skin, by the parts it belongs to.
    pub(super) fn sew(&self, ready: &Ready) -> Parts {
        let Ready { garment, cut, .. } = ready;
        let (sewn, neck) = self.drape(garment, cut);
        let sewn = &sewn;
        std::thread::scope(|s| {
            let trims = trims::trims(self, ready, sewn, neck.as_ref());
            let work: Vec<_> = trims.into_iter().map(|trim| s.spawn(trim)).collect();
            let mut parts = sewn.finish(cut, &garment.finish());
            for (part, cloth) in work.into_iter().filter_map(joined) {
                parts.entry(part).or_default().add(cloth);
            }
            parts
        })
    }
}

impl Garment {
    fn finish(&self) -> Finish {
        let (thick, cloth, lining) = match self {
            Self::Base(_) => (1.0, Hue::Base, Hue::Base),
            Self::Top(top) => match top.kind {
                Top::Sweater | Top::Cardigan => (3.4, Hue::Top, Hue::TopDark),
                Top::Hoodie => (3.0, Hue::Top, Hue::TopDark),
                _ => (1.8, Hue::Top, Hue::Top),
            },
            Self::Legs(legs) if legs.kind == Bottom::Leggings => {
                (1.0, Hue::Bottom, Hue::BottomDark)
            }
            Self::Legs(_) => (2.2, Hue::Bottom, Hue::BottomDark),
            Self::Socks(_) => (1.0, Hue::Sock, Hue::Sock),
        };
        Finish {
            thick,
            rim: cloth.uv(),
            lining: lining.uv(),
        }
    }
}
