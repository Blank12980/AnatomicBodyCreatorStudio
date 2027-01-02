//! Adult heads as one solid. Skull and jaw are a stack of sections that lie
//! level at the eyes and tilt towards the chin, the way the lower edge of a
//! jaw runs. The neck is a second stack, joined with a soft fold. Millimetres
//! of the head, the eye line is zero.
use super::super::CharacterGender;
use super::visage::{curve, ramp};
use super::Vec3;

type Curve = &'static [(f32, f32)];

/// One head. Every curve runs from the crown down.
struct Build {
    /// Centre line of the face without the nose.
    front: Curve,
    /// Half width at the axis.
    side: Curve,
    back: Curve,
    axis: Curve,
    /// Roundness in front of the axis and behind it: 2 is an ellipse,
    /// lower values come to a point.
    bow: Curve,
    nape: Curve,
    /// Rise of a section per millimetre towards the back.
    tilt: Curve,
    neck_side: Curve,
    neck_front: Curve,
    neck_back: Curve,
}

const WOMAN: Build = Build {
    front: &[
        (126.0, -8.0),
        (124.0, 12.0),
        (120.0, 27.0),
        (113.0, 43.0),
        (103.0, 58.0),
        (91.0, 69.5),
        (77.0, 79.8),
        (62.0, 87.4),
        (47.0, 91.8),
        (33.0, 93.6),
        (20.0, 93.0),
        (8.0, 90.4),
        (-4.0, 87.8),
        (-15.0, 87.0),
        (-28.0, 87.6),
        (-40.0, 88.6),
        (-50.0, 89.4),
        (-58.0, 89.0),
        (-66.0, 87.0),
        (-73.0, 86.4),
        (-80.0, 86.8),
        (-86.0, 85.0),
        (-91.0, 79.4),
        (-95.0, 69.0),
        (-98.0, 52.0),
        (-100.0, 8.0),
    ],
    side: &[
        (126.0, 0.0),
        (124.0, 18.0),
        (120.0, 31.0),
        (113.0, 44.0),
        (103.0, 56.0),
        (91.0, 65.0),
        (77.0, 71.4),
        (62.0, 75.4),
        (47.0, 77.0),
        (33.0, 76.6),
        (18.0, 74.4),
        (4.0, 71.2),
        (-8.0, 69.0),
        (-20.0, 67.0),
        (-32.0, 64.8),
        (-44.0, 62.0),
        (-56.0, 58.8),
        (-68.0, 55.4),
        (-78.0, 52.0),
        (-86.0, 47.6),
        (-92.0, 40.0),
        (-96.0, 30.0),
        (-99.0, 12.0),
        (-100.0, 0.0),
    ],
    back: &[
        (126.0, -8.0),
        (124.0, -29.0),
        (120.0, -44.0),
        (113.0, -59.0),
        (103.0, -73.0),
        (91.0, -84.0),
        (77.0, -92.5),
        (62.0, -98.0),
        (47.0, -101.0),
        (34.0, -101.5),
        (20.0, -100.0),
        (4.0, -97.0),
        (-10.0, -93.5),
        (-24.0, -89.0),
        (-38.0, -84.0),
        (-52.0, -77.0),
        (-66.0, -66.0),
        (-80.0, -50.0),
        (-92.0, -26.0),
        (-100.0, 8.0),
    ],
    axis: &[
        (133.0, -8.0),
        (100.0, -6.0),
        (60.0, 0.0),
        (24.0, 6.0),
        (0.0, 8.0),
        (-100.0, 8.0),
    ],
    bow: &[
        (133.0, 2.0),
        (60.0, 2.2),
        (20.0, 2.3),
        (0.0, 2.25),
        (-20.0, 2.12),
        (-44.0, 1.92),
        (-68.0, 1.72),
        (-90.0, 1.60),
        (-100.0, 1.60),
    ],
    nape: &[
        (133.0, 2.0),
        (40.0, 2.1),
        (0.0, 2.0),
        (-24.0, 1.8),
        (-50.0, 1.45),
        (-80.0, 1.15),
        (-100.0, 1.1),
    ],
    tilt: &[
        (133.0, 0.0),
        (6.0, 0.0),
        (-10.0, 0.02),
        (-28.0, 0.09),
        (-46.0, 0.20),
        (-66.0, 0.33),
        (-84.0, 0.43),
        (-100.0, 0.48),
    ],
    neck_side: &[
        (-20.0, 42.0),
        (-40.0, 40.5),
        (-60.0, 38.6),
        (-80.0, 37.2),
        (-100.0, 36.4),
        (-114.0, 36.6),
        (-126.0, 38.6),
        (-136.0, 42.5),
        (-146.0, 50.0),
        (-156.0, 62.0),
    ],
    neck_front: &[
        (-20.0, 20.0),
        (-60.0, 29.0),
        (-80.0, 34.0),
        (-94.0, 36.4),
        (-104.0, 36.6),
        (-114.0, 34.8),
        (-126.0, 33.4),
        (-140.0, 33.4),
        (-152.0, 35.2),
        (-164.0, 38.0),
    ],
    neck_back: &[
        (-20.0, -76.0),
        (-40.0, -66.0),
        (-56.0, -58.5),
        (-72.0, -53.6),
        (-90.0, -51.0),
        (-110.0, -50.6),
        (-126.0, -52.4),
        (-140.0, -56.0),
        (-155.0, -61.5),
        (-168.0, -66.0),
    ],
};

const MAN: Build = Build {
    front: &[
        (139.0, -8.0),
        (137.0, 14.0),
        (133.0, 30.0),
        (126.0, 47.0),
        (116.0, 63.0),
        (104.0, 76.0),
        (90.0, 86.5),
        (74.0, 94.0),
        (56.0, 98.4),
        (38.0, 100.4),
        (24.0, 100.6),
        (12.0, 97.6),
        (0.0, 93.0),
        (-14.0, 91.6),
        (-28.0, 92.4),
        (-42.0, 94.4),
        (-52.0, 96.0),
        (-60.0, 96.0),
        (-69.0, 93.4),
        (-77.0, 93.2),
        (-86.0, 95.2),
        (-93.0, 94.4),
        (-98.0, 90.0),
        (-102.0, 79.0),
        (-105.0, 60.0),
        (-107.0, 8.0),
    ],
    side: &[
        (139.0, 0.0),
        (137.0, 19.0),
        (133.0, 33.0),
        (126.0, 47.0),
        (116.0, 60.0),
        (104.0, 70.0),
        (90.0, 77.0),
        (74.0, 81.0),
        (56.0, 82.4),
        (38.0, 81.4),
        (20.0, 79.0),
        (4.0, 76.6),
        (-10.0, 75.0),
        (-24.0, 73.0),
        (-38.0, 71.2),
        (-52.0, 69.0),
        (-66.0, 66.4),
        (-78.0, 63.2),
        (-88.0, 58.6),
        (-96.0, 50.0),
        (-102.0, 36.0),
        (-106.0, 14.0),
        (-107.0, 0.0),
    ],
    back: &[
        (139.0, -8.0),
        (137.0, -30.0),
        (133.0, -46.0),
        (126.0, -62.0),
        (116.0, -77.0),
        (104.0, -89.0),
        (90.0, -98.0),
        (74.0, -104.0),
        (56.0, -107.5),
        (38.0, -108.5),
        (20.0, -107.0),
        (4.0, -104.0),
        (-10.0, -101.0),
        (-24.0, -97.0),
        (-40.0, -91.0),
        (-56.0, -83.0),
        (-70.0, -72.0),
        (-86.0, -54.0),
        (-98.0, -28.0),
        (-107.0, 8.0),
    ],
    axis: WOMAN.axis,
    bow: &[
        (139.0, 2.0),
        (60.0, 2.3),
        (20.0, 2.45),
        (0.0, 2.4),
        (-20.0, 2.3),
        (-44.0, 2.15),
        (-68.0, 2.0),
        (-90.0, 1.88),
        (-107.0, 1.85),
    ],
    nape: WOMAN.nape,
    tilt: &[
        (139.0, 0.0),
        (4.0, 0.0),
        (-14.0, 0.02),
        (-32.0, 0.07),
        (-50.0, 0.15),
        (-72.0, 0.26),
        (-90.0, 0.35),
        (-107.0, 0.40),
    ],
    neck_side: &[
        (-20.0, 56.0),
        (-40.0, 55.0),
        (-60.0, 54.0),
        (-80.0, 53.4),
        (-100.0, 54.0),
        (-114.0, 56.0),
        (-126.0, 60.0),
        (-136.0, 66.0),
        (-146.0, 76.0),
        (-156.0, 90.0),
    ],
    neck_front: &[
        (-20.0, 24.0),
        (-60.0, 36.0),
        (-80.0, 42.0),
        (-96.0, 45.6),
        (-108.0, 48.6),
        (-118.0, 49.0),
        (-130.0, 46.4),
        (-144.0, 47.0),
        (-158.0, 50.0),
        (-170.0, 53.0),
    ],
    neck_back: &[
        (-20.0, -90.0),
        (-40.0, -82.0),
        (-60.0, -74.0),
        (-80.0, -69.0),
        (-100.0, -66.0),
        (-116.0, -65.0),
        (-130.0, -65.6),
        (-145.0, -67.0),
        (-160.0, -68.0),
        (-172.0, -68.0),
    ],
};

/// Radius of the fold where the jaw meets the throat.
const FOLD: f32 = 13.0;

#[derive(Clone, Copy)]
pub(in crate::blender_asset) struct Solid(&'static Build);

impl Solid {
    pub(in crate::blender_asset) fn new(gender: CharacterGender) -> Self {
        Self(match gender {
            CharacterGender::Female => &WOMAN,
            CharacterGender::Male => &MAN,
        })
    }

    /// The section that passes through a point, named by its height in front.
    fn level(self, y: f32, z: f32) -> f32 {
        // Behind the axis the sections run level again.
        let reach = if z > 12.0 {
            90.0 - z
        } else {
            78.0 + 8.0 * (1.0 - ((z - 12.0) / 8.0).exp())
        };
        let mut h = y;
        for _ in 0..14 {
            let next = y - curve(self.0.tilt, h) * reach;
            let done = (next - h).abs() < 1e-3;
            h = next;
            if done {
                break;
            }
        }
        h
    }

    /// Radial distance to a section with half axes of its own at each end.
    fn ring(x: f32, z: f32, half: f32, front: f32, back: f32, power: [f32; 2]) -> f32 {
        let (depth, power) = if z >= 0.0 {
            (front, power[0])
        } else {
            (back, power[1])
        };
        let ray = x.hypot(z);
        if half <= 0.5 || depth <= 0.5 {
            return ray;
        }
        let (u, v) = (x.abs() / ray.max(1e-4), z.abs() / ray.max(1e-4));
        let reach = ((u / half).powf(power) + (v / depth).powf(power)).powf(-1.0 / power);
        ray - reach
    }

    fn head(self, p: Vec3) -> f32 {
        let b = self.0;
        let h = self.level(p.y, p.z);
        let axis = curve(b.axis, h);
        let ring = Self::ring(
            p.x,
            p.z - axis,
            curve(b.side, h),
            curve(b.front, h) - axis,
            axis - curve(b.back, h),
            [curve(b.bow, h), curve(b.nape, h)],
        );
        // Past either end the solid is closed.
        let (top, floor) = (b.side[0].0, b.side[b.side.len() - 1].0);
        ring + 4.0 * ((h - top).max(0.0) + (floor - h).max(0.0))
    }

    fn neck(self, p: Vec3) -> f32 {
        let b = self.0;
        let (front, back) = (curve(b.neck_front, p.y), curve(b.neck_back, p.y));
        let axis = 0.5 * (front + back);
        let half = 0.5 * (front - back);
        // The neck starts inside the skull.
        let over = 3.0 * (p.y + 30.0).max(0.0);
        Self::ring(
            p.x,
            p.z - axis,
            curve(b.neck_side, p.y),
            half,
            half,
            [2.1, 2.3],
        ) + over
    }

    /// Along the slope a level set shrinks to a true distance.
    fn normal(self, p: Vec3, f: impl Fn(Self, Vec3) -> f32) -> (f32, Vec3) {
        const E: f32 = 0.4;
        let d = |a: Vec3| (f(self, p + a * E) - f(self, p - a * E)) / (2.0 * E);
        let slope = Vec3::new(d(Vec3::X), d(Vec3::Y), d(Vec3::Z));
        let steep = slope.length().max(0.35);
        (f(self, p) / steep, slope / steep)
    }

    /// Distance to the skin without nose, sockets and lips, and its slope.
    /// Both shrink in the fold, where jaw and neck face each other.
    pub(in crate::blender_asset) fn distance(self, p: Vec3) -> (f32, Vec3) {
        let (head, a) = self.normal(p, Self::head);
        let (neck, b) = self.normal(p, Self::neck);
        let t = (0.5 + 0.5 * (neck - head) / FOLD).clamp(0.0, 1.0);
        let d = neck + (head - neck) * t - FOLD * t * (1.0 - t);
        (d, b.lerp(a, t))
    }

    /// The same without the neck, which the skull inside does not follow.
    pub(in crate::blender_asset) fn skull(self, p: Vec3) -> f32 {
        self.normal(p, Self::head).0
    }

    /// The nearest place on the skin.
    pub(in crate::blender_asset) fn project(self, mut p: Vec3) -> Vec3 {
        for _ in 0..40 {
            let (d, slope) = self.distance(p);
            if d.abs() < 0.01 {
                break;
            }
            // Steps shorten where the slope does, so no point leaps the fold.
            p -= slope * d.clamp(-8.0, 8.0);
        }
        p
    }

    /// The nearest place on the neck alone.
    pub(in crate::blender_asset) fn column(self, mut p: Vec3) -> Vec3 {
        for _ in 0..16 {
            let (d, slope) = self.normal(p, Self::neck);
            if d.abs() < 0.01 {
                break;
            }
            p -= slope * d.clamp(-10.0, 10.0);
        }
        p
    }

    /// Depth of the face over a point of the frontal plane.
    pub(super) fn depth(self, x: f32, y: f32) -> f32 {
        let b = self.0;
        let mut z = 80.0;
        for _ in 0..10 {
            let h = self.level(y, z);
            let axis = curve(b.axis, h);
            let bow = curve(b.bow, h);
            let t = (x.abs() / curve(b.side, h).max(1.0)).min(0.999).powf(bow);
            let next = axis + (curve(b.front, h) - axis) * (1.0 - t).powf(1.0 / bow);
            let done = (next - z).abs() < 1e-3;
            z = next;
            if done {
                break;
            }
        }
        z
    }

    /// How far the neck reaches down before the shoulders take over.
    pub(in crate::blender_asset) fn share(p: Vec3) -> f32 {
        ramp(-162.0, -128.0, p.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [CharacterGender; 2] = [CharacterGender::Female, CharacterGender::Male];

    /// Half width of the solid at a height, seen from the front.
    fn width(solid: Solid, y: f32) -> f32 {
        (0..90)
            .map(|x| x as f32)
            .filter(|&x| (-80..100).any(|z| solid.distance(Vec3::new(x, y, z as f32)).0 < 0.0))
            .fold(0.0, f32::max)
    }

    #[test]
    fn points_land_on_the_skin_from_both_sides() {
        for gender in BOTH {
            let solid = Solid::new(gender);
            for p in [
                Vec3::new(20.0, 40.0, 110.0),
                Vec3::new(60.0, -30.0, 40.0),
                Vec3::new(8.0, -60.0, 70.0),
                Vec3::new(14.0, -112.0, 60.0),
                Vec3::new(-50.0, -110.0, 0.0),
                Vec3::new(3.0, 10.0, -120.0),
            ] {
                let q = solid.project(p);
                assert!(solid.distance(q).0.abs() < 0.05, "{p} {q}");
                let twin = solid.project(p * Vec3::new(-1.0, 1.0, 1.0));
                assert!((twin * Vec3::new(-1.0, 1.0, 1.0) - q).length() < 0.02);
            }
        }
    }

    #[test]
    fn the_jaw_stands_clear_of_the_neck() {
        for gender in BOTH {
            let solid = Solid::new(gender);
            let throat = solid.project(Vec3::new(0.0, -114.0, 60.0));
            let chin = solid.project(Vec3::new(0.0, -84.0, 110.0));
            assert!(chin.z - throat.z > 40.0, "{chin} {throat}");
            // The jaw hides the neck in front, down to the mouth at least.
            assert!(width(solid, -56.0) > width(solid, -108.0) + 8.0);
            // From the ear to the chin the lower edge only descends.
            let edge = |z: f32| {
                let floor = |y: i32| solid.normal(Vec3::new(0.0, y as f32, z), Solid::head).0;
                (-110..0).find(|&y| floor(y) < 0.0).unwrap()
            };
            assert!(edge(20.0) > edge(45.0) && edge(45.0) > edge(70.0));
        }
    }

    #[test]
    fn the_front_curves_away_towards_the_ears() {
        for gender in BOTH {
            let solid = Solid::new(gender);
            // The modelled face used to lose only 10 mm on the way to the
            // cheek bones, which read as a flat plate in every view.
            for y in [30.0, 0.0, -30.0] {
                let at = |x| solid.depth(x, y);
                let fall = [36.0, 56.0].map(|x| at(0.0) - at(x));
                assert!(fall[0] > 5.0 && fall[1] > 18.0, "{y}: {fall:?}");
            }
        }
    }
}
