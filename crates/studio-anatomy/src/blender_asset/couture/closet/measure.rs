//! Patterns are drawn once, in millimetres on the female mannequin. Every
//! point of either body in its bind pose finds its place on that sheet, with
//! its way along the arm or the leg it belongs to.
use super::super::super::{BoneRole, SculptedCharacterAsset, SculptedSubmesh, Vec3};
use std::f32::consts::PI;

/// Heights that carry a name on the pattern sheet.
pub(super) const CROTCH: f32 = 835.0;
pub(super) const NAPE: f32 = 1401.0;

/// Joints that fix the height of the sheet, and their height on it.
const LEVELS: [(BoneRole, f32); 9] = [
    (BoneRole::FootL, 69.7),
    (BoneRole::LowerLegL, 505.6),
    (BoneRole::UpperLegL, 916.5),
    (BoneRole::Spine, 1037.1),
    (BoneRole::UpperSpine, 1117.3),
    (BoneRole::Chest, 1177.5),
    (BoneRole::UpperChest, 1320.8),
    (BoneRole::Neck, NAPE),
    (BoneRole::Head, 1483.3),
];

/// Width and depth of the broader male trunk against the sheet.
const MALE: [(f32, [f32; 2]); 9] = [
    (0.0, [1.10, 1.06]),
    (505.0, [1.09, 1.06]),
    (835.0, [1.04, 1.04]),
    (1000.0, [1.12, 1.12]),
    (1110.0, [1.21, 1.30]),
    (1200.0, [1.28, 1.25]),
    (1325.0, [1.30, 1.22]),
    (1400.0, [1.26, 1.18]),
    (1483.0, [1.18, 1.16]),
];

/// Place along and around a limb.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Polar {
    /// Zero at the root, one at the middle joint, two at the end.
    pub t: f32,
    /// Zero outside, a quarter turn to the front, half a turn inside.
    pub a: f32,
}

/// A point of the skin on the pattern sheet. Left and right share one half.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spot {
    pub p: Vec3,
    pub right: bool,
    /// Height at which a collar crosses the spine.
    pub nape: f32,
    pub arm: Polar,
    pub leg: Polar,
}

impl Spot {
    /// Distance beyond the armhole: positive on the arm, negative on the
    /// trunk. Below the armpit the line runs between the arm and the hip.
    pub fn sleeve(&self) -> f32 {
        self.p.x - 150.0 - 0.2 * (1245.0 - self.p.y).max(0.0)
    }

    pub fn lerp(&self, to: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let limb = |a: &Polar, b: &Polar| Polar {
            t: mix(a.t, b.t),
            // The shorter way round.
            a: a.a + ((b.a - a.a + PI).rem_euclid(2.0 * PI) - PI) * t,
        };
        Self {
            p: self.p.lerp(to.p, t),
            right: if t < 0.5 { self.right } else { to.right },
            nape: self.nape,
            arm: limb(&self.arm, &to.arm),
            leg: limb(&self.leg, &to.leg),
        }
    }

    /// Angle around the trunk, from the front to the back.
    pub fn around(&self) -> f32 {
        self.p.x.atan2(self.p.z + 8.0).abs()
    }
}

/// A bare foot against the one of the sheet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Foot {
    /// Ratio of the widths, heights of the ankle and lengths.
    pub size: Vec3,
    /// Middle of the foot ahead of the ankle.
    pub middle: f32,
}

impl Foot {
    /// The middle on the sheet.
    pub const MIDDLE: f32 = 68.4;

    fn take(body: &SculptedSubmesh, ankle: Vec3) -> Self {
        let points = body.vertices.iter().map(|v| v.pos * 1000.0);
        let sole = points.filter(|p| p.x > 0.0 && p.y < 30.0);
        let (low, high) = sole.fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
        Self {
            size: Vec3::new(
                (high.x - low.x) / 84.6,
                ankle.y / 69.7,
                (high.z - low.z) / 222.3,
            ),
            middle: 0.5 * (low.z + high.z) - ankle.z,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Measure {
    pub foot: Foot,
    levels: Vec<[f32; 2]>,
    male: bool,
    arm: [Vec3; 3],
    leg: [Vec3; 3],
}

pub(super) fn table<const N: usize>(x: f32, points: &[(f32, [f32; N])]) -> [f32; N] {
    let last = points.len() - 2;
    let i = (0..last).find(|&i| x <= points[i + 1].0).unwrap_or(last);
    let ((a, lo), (b, hi)) = (points[i], points[i + 1]);
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    std::array::from_fn(|k| lo[k] + (hi[k] - lo[k]) * t)
}

fn polar(q: Vec3, [root, middle, end]: [Vec3; 3]) -> Polar {
    let (upper, lower) = (middle - root, end - middle);
    let below = (q - middle).dot(upper.normalize() + lower.normalize()) > 0.0;
    let (from, bone, base) = if below {
        (middle, lower, 1.0)
    } else {
        (root, upper, 0.0)
    };
    let along = (q - from).dot(bone) / bone.length_squared();
    let axis = bone.normalize();
    let out = (Vec3::X - axis * axis.x).normalize();
    let front = (Vec3::Z - axis * axis.z).normalize();
    let v = q - from - bone * along;
    Polar {
        t: base + along,
        a: v.dot(front).atan2(v.dot(out)),
    }
}

impl Measure {
    pub fn take(asset: &SculptedCharacterAsset, body: &SculptedSubmesh) -> Option<Self> {
        let joint = |role| {
            let bone = asset.bones.iter().find(|b| b.role == role)?;
            Some(bone.head_rest * 1000.0)
        };
        let mut levels = vec![[0.0, 0.0]];
        for (role, level) in LEVELS {
            levels.push([joint(role)?.y, level]);
        }
        use BoneRole::*;
        Some(Self {
            foot: Foot::take(body, joint(FootL)?),
            levels,
            male: asset.gender == studio_schema::CharacterGender::Male,
            arm: [joint(UpperArmL)?, joint(LowerArmL)?, joint(HandL)?],
            leg: [joint(UpperLegL)?, joint(LowerLegL)?, joint(FootL)?],
        })
    }

    /// Height on the sheet for a height on this body, and back again with the
    /// two columns swapped.
    fn shift(&self, y: f32, from: usize) -> f32 {
        let to = 1 - from;
        let last = self.levels.len() - 2;
        let i = (0..last)
            .find(|&i| y <= self.levels[i + 1][from])
            .unwrap_or(last);
        let (a, b) = (self.levels[i], self.levels[i + 1]);
        a[to] + (y - a[from]) * (b[to] - a[to]) / (b[from] - a[from])
    }

    pub fn level(&self, y: f32) -> f32 {
        self.shift(y, 0)
    }

    pub fn height(&self, level: f32) -> f32 {
        self.shift(level, 1)
    }

    /// Girth of the arms and of the legs against the sheet.
    pub fn girth(&self) -> [f32; 2] {
        if self.male {
            [1.27, 1.08]
        } else {
            [1.0; 2]
        }
    }

    pub fn spot(&self, p: Vec3) -> Spot {
        let q = Vec3::new(p.x.abs(), p.y, p.z);
        let level = self.level(p.y);
        let [wide, deep] = if self.male {
            table(level, &MALE)
        } else {
            [1.0; 2]
        };
        Spot {
            p: Vec3::new(q.x / wide, level, p.z / deep),
            right: p.x < 0.0,
            nape: if self.male { 1418.0 } else { 1401.0 },
            arm: polar(q, self.arm),
            leg: polar(q, self.leg),
        }
    }

    pub fn sheet(&self, body: &SculptedSubmesh) -> Vec<Spot> {
        let spot = |v: &super::super::super::SculptedVertex| self.spot(v.pos * 1000.0);
        body.vertices.iter().map(spot).collect()
    }
}

/// Share of the way around a limb, from the outer seam to the inner one.
pub(super) fn half_turn(a: f32) -> f32 {
    (a.abs() / PI).clamp(0.0, 1.0)
}
