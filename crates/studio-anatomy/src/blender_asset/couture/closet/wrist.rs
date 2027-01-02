//! Jewellery for the wrists. Every piece lies around the measured forearm and
//! hangs a little towards the ground.
use super::super::super::astra::Frame;
use super::super::super::{BoneRole, CausalDeformParams, LimbState};
use super::super::sewing::{Cloth, Stitch};
use super::drape::Body;
use super::hull::Hull;
use super::paint::{Hue, Patch};
use super::pattern::mix;
use super::sewn::Parts;
use super::{Part, Vec2, Vec3, Wrist};
use std::f32::consts::{PI, TAU};

/// Place of the jewellery along the arm, two is the wrist joint. Long sleeves
/// end above it.
const FROM: f32 = 1.84;
const TO: f32 = 1.97;

/// The forearm above the hand, with its Y axis towards the elbow.
struct Band {
    hull: Hull,
    /// Heights of the ends.
    high: f32,
    low: f32,
    /// Angle of the back of the hand.
    back: f32,
    down: Vec3,
}

impl Band {
    /// A point over the skin. Loose rings sink on one side.
    fn at(&self, a: f32, y: f32, extra: f32, loose: f32) -> Vec3 {
        self.hull.at(a, y, extra) + self.down * loose
    }

    fn middle(&self) -> f32 {
        0.5 * (self.high + self.low)
    }

    /// Radius of a ring of the same length.
    fn girth(&self, y: f32, extra: f32) -> f32 {
        let ring = (0..24).map(|k| self.hull.radius(TAU * k as f32 / 24.0, y) + extra);
        ring.sum::<f32>() / 24.0
    }
}

fn beads(m: &mut Cloth, band: &Band) {
    const COUNT: usize = 20;
    let y = band.middle();
    let size = PI * band.girth(y, 4.4) / COUNT as f32 * 0.99;
    for k in 0..COUNT {
        let a = band.back + TAU * k as f32 / COUNT as f32;
        let (size, hue) = match k {
            0 => (size * 1.24, Hue::Gold),
            1 | 19 => (size * 0.92, Hue::Pearl),
            k if k % 5 == 0 => (size, Hue::Pearl),
            _ => (size, Hue::Trim),
        };
        let at = band.at(a, y, 0.4 + size, 1.2);
        let f = Frame::new(at, band.hull.frame.y, band.hull.frame.radial(a));
        m.bead(at, f.axes(size, size, size), hue);
    }
}

fn bangles(m: &mut Cloth, band: &Band) {
    let rings = [
        (0.14, 1.9, 0.0, Hue::Gold),
        (0.46, 1.5, 2.2, Hue::Silver),
        (0.80, 1.9, 4.0, Hue::Gold),
    ];
    for (share, thick, turn, hue) in rings {
        let y = mix(band.low, band.high, share);
        let r = band.girth(y, 4.8);
        m.cord(40, band.hull.frame.y, thick, hue, |t| {
            let a = TAU * t;
            // A stiff ring is round, whatever the wrist is.
            let round = 0.55 * (r - band.hull.radius(a, y) - 4.8);
            band.at(a, y + 1.6 * (a + turn).cos(), 4.8 + round.max(-2.0), 2.4)
        });
    }
}

fn watch(m: &mut Cloth, band: &Band) {
    let y = band.middle();
    m.turned = Some(Hue::Leather.uv());
    m.shell(
        [44, 2],
        1.8,
        [false, false, true, true],
        |_, _| Hue::Leather.uv(),
        |u, v, lift| {
            let a = TAU * u;
            // Wider next to the case.
            let near = (a - band.back).cos().max(0.0).powi(6);
            let half = 6.2 + 2.0 * near;
            let at = band.at(a, y + half * (1.0 - 2.0 * v), 2.4 + lift, 0.0);
            Stitch::new(at, Hue::Leather.uv())
        },
    );
    let out = band.hull.frame.radial(band.back);
    let f = Frame::new(band.at(band.back, y, 3.4, 0.0), band.hull.frame.y, out);
    let ring = |r: f32, z: f32, a: f32| f.at(r * a.cos(), r * a.sin(), z);
    // The case, its rim and the dial with two hands.
    m.sheet([28, 3], |u, v| {
        let [r, z] =
            [[11.6, 5.0], [12.8, 3.8], [12.8, 0.6], [11.0, -1.0]][(v * 3.0).round() as usize];
        Stitch::new(ring(r, z, TAU * u), Hue::Gold.uv())
    });
    m.cord(28, f.z, 1.0, Hue::Gold, |t| ring(11.4, 5.2, TAU * t));
    m.sheet([28, 2], |u, v| {
        Stitch::new(ring(11.4 * v, 4.9, TAU * u), Hue::Glass.uv())
    });
    for (reach, a) in [(6.0, 2.5), (8.6, 0.9)] {
        m.cord(3, f.z, 0.55, Hue::Pearl, |t| ring(reach * t, 5.4, a));
    }
    m.bead(ring(13.8, 2.4, 0.0), f.axes(1.8, 1.5, 1.5), Hue::Gold);
}

fn terry(m: &mut Cloth, band: &Band) {
    m.turned = Some(Hue::Trim.uv());
    let long = band.high - band.low + 16.0;
    m.shell(
        [40, 8],
        2.6,
        [false, false, true, true],
        |_, _| Hue::Trim.uv(),
        |u, v, lift| {
            let round = 3.4 * (PI * v).sin().max(0.0).sqrt();
            let y = band.high + 14.0 - long * v;
            let fold = if v < 0.5 { 2.0 * v } else { 2.0 - 2.0 * v };
            let uv: Vec2 = Patch::Rib.uv(fold, 0.5);
            Stitch::new(band.at(TAU * u, y, 2.8 + round + lift, 0.0), uv)
        },
    );
}

impl Body<'_> {
    /// Skin of a forearm around its axis, and the heights of two places on it.
    pub(super) fn forearm(&self, side: usize, [from, to]: [f32; 2]) -> Option<(Hull, [f32; 2])> {
        let limb = self.arms[side]?;
        let (origin, along) = limb.axis(0.5 * (from + to));
        let hand = self
            .model
            .anchor([BoneRole::HandL, BoneRole::HandR][side])?;
        let frame = Frame::new(origin, -along, hand.z);
        let height = |t: f32| (limb.axis(t).0 - origin).dot(-along);
        let ends = [height(to) - 24.0, height(from) + 24.0];
        let skin = self.rack.lines(self.model, move |s| {
            let mine = s.right == (side == 1) && s.sleeve() > 0.0;
            mine && s.arm.t > from - 0.2 && s.arm.t < to + 0.2
        });
        let hull = Hull::wrap(frame, ends, 8.0, skin);
        Some((hull, [from, to].map(height)))
    }

    pub(super) fn wrist(&self, side: usize, p: &CausalDeformParams) -> Parts {
        let kind = self.closet.wrists[side];
        if kind == Wrist::None || p.limb_presence[side] != LimbState::Full {
            return Parts::new();
        }
        let Some((hull, [high, low])) = self.forearm(side, [FROM, TO]) else {
            return Parts::new();
        };
        // The outer side of the bind pose carries the back of the hand.
        let outer = self.rack.sheet.iter().zip(self.model.posed);
        let outer = outer.filter(|(s, _)| {
            let near = (FROM..2.0).contains(&s.arm.t) && s.arm.a.abs() < 0.7;
            near && s.right == (side == 1) && s.sleeve() > 0.0
        });
        let sum: Vec3 = outer
            .map(|(_, v)| hull.frame.local(v.pos / self.model.scale))
            .sum();
        let axis = hull.frame.y;
        let down = Vec3::NEG_Y - axis * Vec3::NEG_Y.dot(axis);
        let band = Band {
            high,
            low,
            back: sum.x.atan2(sum.z),
            down,
            hull,
        };
        let mut m = Cloth::default();
        match kind {
            Wrist::None => {}
            Wrist::Beads => beads(&mut m, &band),
            Wrist::Bangles => bangles(&mut m, &band),
            Wrist::Watch => watch(&mut m, &band),
            Wrist::Band => terry(&mut m, &band),
        }
        Parts::from([([Part::WristLeft, Part::WristRight][side], m)])
    }
}
