//! Fingers that rest, curl or make a fist. The hinges come from the rest pose
//! of the hand, so every finger bends in its own plane towards the palm.
use super::{Quat, SculptedBone, Vec3};

/// Bends of the three joints and the way to the middle finger, degrees.
#[derive(Clone, Copy)]
struct Bend {
    joints: [f32; 3],
    gather: f32,
}

/// What a finger does in a relaxed hand and in a fist.
struct Finger {
    name: &'static str,
    calm: Bend,
    fist: Bend,
}

const fn finger(name: &'static str, calm: ([f32; 3], f32), fist: ([f32; 3], f32)) -> Finger {
    Finger {
        name,
        calm: Bend {
            joints: calm.0,
            gather: calm.1,
        },
        fist: Bend {
            joints: fist.0,
            gather: fist.1,
        },
    }
}

// Positive gathers towards the thumb.
const FINGERS: [Finger; 4] = [
    finger(
        "Index_0",
        ([12.0, 20.0, 9.0], -11.0),
        ([66.0, 80.0, 24.0], -13.0),
    ),
    finger(
        "Middle_0",
        ([18.0, 25.0, 12.0], -1.5),
        ([72.0, 86.0, 32.0], -2.0),
    ),
    finger(
        "Ring_0",
        ([22.0, 29.0, 14.0], 5.5),
        ([76.0, 88.0, 34.0], 7.0),
    ),
    finger(
        "Little_0",
        ([24.0, 31.0, 14.0], 10.0),
        ([80.0, 86.0, 34.0], 14.0),
    ),
];

/// Ways of the bones of the thumb: along the hand, to its own side and out of
/// the palm. It waits beside the closing fingers and then lies over them.
const THUMB: [[Vec3; 3]; 3] = [
    [
        Vec3::new(0.50, 0.41, 0.76),
        Vec3::new(0.41, 0.24, 0.88),
        Vec3::new(0.62, 0.42, 0.66),
    ],
    [
        Vec3::new(0.84, 0.16, 0.51),
        Vec3::new(0.76, 0.17, 0.62),
        Vec3::new(0.67, -0.24, 0.65),
    ],
    [
        Vec3::new(0.84, -0.29, 0.45),
        Vec3::new(0.86, -0.35, 0.38),
        Vec3::new(0.25, -0.95, 0.10),
    ],
];
/// Share of the way to the fist at which the thumb is beside the fingers.
const BESIDE: f32 = 0.6;

/// Grip of a hand that hangs relaxed.
pub(super) const CALM: f32 = 0.4;

/// Directions of a hand in the bind pose.
#[derive(Clone, Copy, Debug)]
struct Palm {
    /// From the wrist to the middle knuckle.
    along: Vec3,
    /// To the side of the thumb.
    aside: Vec3,
    /// Out of the palm.
    inside: Vec3,
}

impl Palm {
    fn of(bones: &[SculptedBone], side: f32) -> Option<Self> {
        let end = if side < 0.0 { ".R" } else { ".L" };
        let joint = |name: &str| {
            let mut all = bones.iter();
            let bone = all.find(|b| b.name.strip_suffix(end) == Some(name));
            bone.map(|b| b.head_rest)
        };
        let wrist = joint("Hand")?;
        let [first, middle, last] = [joint("Index_01")?, joint("Middle_01")?, joint("Little_01")?];
        let along = (middle - wrist).try_normalize()?;
        let back = (first - wrist).cross(last - wrist) * side;
        let inside = -back.reject_from_normalized(along).try_normalize()?;
        Some(Self {
            along,
            aside: inside.cross(along) * side,
            inside,
        })
    }
}

/// Live rotations of all fingers for the grip of both hands, 0 open and 1 a
/// fist. Bones that are no fingers stay as they are.
pub(super) fn curl(bones: &[SculptedBone], grip: [f32; 2]) -> Vec<(usize, Quat)> {
    let mut out = Vec::new();
    for (grip, side) in grip.into_iter().zip([1.0, -1.0]) {
        let grip = grip.clamp(0.0, 1.0);
        let Some(palm) = Palm::of(bones, side).filter(|_| grip > 0.0) else {
            continue;
        };
        let rest = (grip / CALM).min(1.0);
        let fist = ((grip - CALM) / (1.0 - CALM)).max(0.0);
        let mix = |calm: f32, closed: f32| (calm * rest + (closed - calm) * fist).to_radians();
        // Towards the thumb around the way out of the palm.
        let gather = |angle: f32| Quat::from_axis_angle(palm.inside, side * angle);
        let hands = |b: &SculptedBone| b.head_rest.x * side > 0.0;
        // Turn of the last bone of the thumb.
        let mut folded = Quat::IDENTITY;
        for (i, bone) in bones.iter().enumerate().filter(|(_, b)| hands(b)) {
            let joint = |name: &str| {
                let rest = bone.name.strip_prefix(name)?;
                Some(usize::from(rest.as_bytes().first()? - b'1').min(2))
            };
            if let Some(k) = joint("Thumb_0") {
                let rest_way = (bone.tail_rest - bone.head_rest).normalize_or(palm.along);
                let [calm, beside, over] = THUMB[k]
                    .map(|v| (palm.along * v.x + palm.aside * v.y + palm.inside * v.z).normalize());
                let way = rest_way
                    .lerp(calm, rest)
                    .lerp(beside, (fist / BESIDE).min(1.0))
                    .lerp(over, ((fist - BESIDE) / (1.0 - BESIDE)).max(0.0));
                let turn = Quat::from_rotation_arc(rest_way, way.normalize_or(rest_way));
                let turn = std::mem::replace(&mut folded, turn).inverse() * turn;
                out.push((i, turn));
                continue;
            }
            let Some((finger, k)) = FINGERS.iter().find_map(|f| joint(f.name).map(|k| (f, k)))
            else {
                continue;
            };
            let way = (bone.tail_rest - bone.head_rest).normalize_or(palm.along);
            let Some(hinge) = way.cross(palm.inside).try_normalize() else {
                continue;
            };
            let bend = mix(finger.calm.joints[k], finger.fist.joints[k]);
            let mut turn = Quat::from_axis_angle(hinge, bend);
            if k == 0 {
                turn = gather(mix(finger.calm.gather, finger.fist.gather)) * turn;
            }
            out.push((i, turn));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;
    use super::super::{deform_sculpted_character, CausalDeformParams, MeshDetailLevel, Vec3};

    /// The bones in the palm used to keep their size while the fingers grew.
    #[test]
    fn a_hand_grows_as_a_whole() {
        for sex in ["female", "male"] {
            let asset = asset(sex);
            let bone = |name: &str| asset.bones.iter().position(|b| b.name == name).unwrap();
            let measure = |size: f32| -> Vec<f32> {
                let p = CausalDeformParams {
                    hand_size: size,
                    ..Default::default()
                };
                let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
                let at = |name: &str, tail: bool| {
                    let i = bone(name);
                    let b = &asset.bones[i];
                    let end = if tail { b.tail_rest } else { b.head_rest };
                    ch.pose.mats[i].transform_point3(end)
                };
                let wrist = at("Hand.L", false);
                let digits = ["Thumb", "Index", "Middle", "Ring", "Little"];
                let tips = digits.map(|d| at(&format!("{d}_03.L"), true).distance(wrist));
                let palm = at("Index_01.L", false).distance(at("Little_01.L", false));
                tips.into_iter().chain([palm]).collect()
            };
            let (small, large) = (measure(-0.5), measure(0.5));
            for (k, (a, b)) in small.iter().zip(&large).enumerate() {
                let growth = b / a;
                assert!((growth - 1.18 / 0.82).abs() < 0.01, "{sex} {k}: {growth}");
            }
            assert!(small[2] > 0.1 && Vec3::splat(small[5]).is_finite());
        }
    }
}
