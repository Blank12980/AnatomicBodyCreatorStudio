//! Arm poses given by the place of the wrist. A gesture says where the hand
//! should be, and the shoulder and elbow follow for any arm length.
use super::{Quat, Vec3};
use studio_math::Mat3;

/// One arm. Directions belong to the chest: X points away from the body on
/// either side, Y up and Z forward.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    /// Share of this pose. Zero leaves the arm to the sliders and the motion.
    pub weight: f32,
    /// Wrist relative to the shoulder, in arm lengths.
    pub wrist: Vec3,
    /// Where the elbow points.
    pub elbow: Vec3,
    /// Turn of the forearm that brings the palm to the back, degrees.
    pub turn_deg: f32,
    /// Bend of the wrist towards the palm, degrees.
    pub bend_deg: f32,
}

/// Bones of one arm in the bind pose, after the length sliders.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArmBones {
    /// Shoulder to elbow and elbow to wrist.
    pub upper: Vec3,
    pub lower: Vec3,
}

/// Rotations from the bind pose, in character axes.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArmTurns {
    pub upper: Quat,
    pub lower: Quat,
    pub twist: Quat,
    pub hand: Quat,
}

fn basis(along: Vec3, hinge: Vec3) -> Mat3 {
    Mat3::from_cols(along, hinge, along.cross(hinge))
}

impl Reach {
    /// Bends the arm so that the wrist arrives, or comes as near as it can.
    pub(super) fn solve(&self, bones: ArmBones, chest: Quat) -> ArmTurns {
        let side = bones.upper.x.signum();
        let out = |v: Vec3| chest * Vec3::new(v.x * side, v.y, v.z);
        let (a, b) = (bones.upper.length(), bones.lower.length());
        let (d1, d2) = (bones.upper / a, bones.lower / b);

        let goal = out(self.wrist) * (a + b);
        // A straight elbow locks, and a wrist cannot enter its own shoulder.
        let reach = goal
            .length()
            .clamp((a - b).abs() + 0.25 * a, 0.995 * (a + b));
        let to = goal.normalize_or(chest * Vec3::NEG_Y);
        let pole = out(self.elbow);
        let bulge = pole.reject_from_normalized(to);
        let bulge = bulge.normalize_or(to.any_orthonormal_vector());
        let cos = ((a * a + reach * reach - b * b) / (2.0 * a * reach)).clamp(-1.0, 1.0);
        let upper = to * cos + bulge * (1.0 - cos * cos).sqrt();
        let lower = ((to * reach - upper * a) / b).normalize_or(to);
        let hinge = bulge.cross(to);

        // At rest the elbow opens to the front.
        let rest = d1.cross(Vec3::Z).normalize_or(Vec3::NEG_X * side);
        let fold = rest.reject_from_normalized(d2).normalize_or(rest);
        let turn = |along: Vec3, d: Vec3, hinge: Vec3, rest: Vec3| {
            Quat::from_mat3(&(basis(along, hinge) * basis(d, rest).transpose())).normalize()
        };
        let forearm = turn(lower, d2, hinge, fold);
        let roll =
            |share: f32| Quat::from_axis_angle(d2, side * share * self.turn_deg.to_radians());
        ArmTurns {
            upper: turn(upper, d1, hinge, rest),
            lower: forearm,
            twist: forearm * roll(0.5),
            hand: forearm * roll(1.0) * Quat::from_rotation_z(-side * self.bend_deg.to_radians()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm(side: f32) -> ArmBones {
        ArmBones {
            upper: Vec3::new(side * 0.135, -0.244, -0.014),
            lower: Vec3::new(side * 0.114, -0.206, 0.061),
        }
    }

    fn wrist(turns: &ArmTurns, bones: ArmBones) -> Vec3 {
        turns.upper * bones.upper + turns.lower * bones.lower
    }

    #[test]
    fn the_wrist_arrives_and_the_elbow_points_where_it_was_told() {
        let chest = Quat::from_rotation_y(0.3) * Quat::from_rotation_x(-0.1);
        for side in [1.0, -1.0] {
            let bones = arm(side);
            let length = bones.upper.length() + bones.lower.length();
            for (x, y, z) in [(0.1, -0.9, 0.2), (-0.3, -0.2, 0.6), (0.4, 0.5, 0.3)] {
                let pose = Reach {
                    weight: 1.0,
                    wrist: Vec3::new(x, y, z),
                    elbow: Vec3::new(0.8, -0.6, -0.2),
                    ..Reach::default()
                };
                let turns = pose.solve(bones, chest);
                let want = chest * Vec3::new(side * x, y, z) * length;
                assert!(wrist(&turns, bones).distance(want) < 1e-4);
                let elbow = turns.upper * bones.upper;
                let bulge = elbow.reject_from(want);
                let pole = chest * Vec3::new(side * 0.8, -0.6, -0.2);
                assert!(bulge.dot(pole) > 0.0);
            }
        }
    }

    #[test]
    fn impossible_targets_stay_finite_and_within_the_arm() {
        let bones = arm(1.0);
        let length = bones.upper.length() + bones.lower.length();
        for wrist_at in [Vec3::ZERO, Vec3::X * 9.0, Vec3::new(0.0, -1.0, 0.0)] {
            let pose = Reach {
                weight: 1.0,
                wrist: wrist_at,
                elbow: wrist_at,
                turn_deg: 80.0,
                bend_deg: -40.0,
            };
            let turns = pose.solve(bones, Quat::IDENTITY);
            for q in [turns.upper, turns.lower, turns.twist, turns.hand] {
                assert!(q.is_finite() && q.is_normalized());
            }
            assert!(wrist(&turns, bones).length() < length);
        }
    }

    #[test]
    fn both_arms_mirror_each_other_and_the_palm_turns_back() {
        let pose = Reach {
            weight: 1.0,
            wrist: Vec3::new(0.1, -0.6, 0.5),
            elbow: Vec3::new(0.5, -0.5, -0.7),
            turn_deg: 0.0,
            bend_deg: 20.0,
        };
        let [l, r] = [1.0, -1.0].map(|s| pose.solve(arm(s), Quat::IDENTITY));
        let flip = Vec3::new(-1.0, 1.0, 1.0);
        for v in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!((l.hand * v * flip).distance(r.hand * (v * flip)) < 1e-4);
            assert!((l.upper * v * flip).distance(r.upper * (v * flip)) < 1e-4);
        }
        // Hanging straight down, the palm looks at the thigh. Turned, it
        // looks behind the body.
        let palm = |turn_deg: f32| {
            let hang = Reach {
                wrist: Vec3::NEG_Y,
                elbow: Vec3::NEG_Z,
                turn_deg,
                bend_deg: 0.0,
                ..pose
            };
            hang.solve(arm(1.0), Quat::IDENTITY).hand * Vec3::new(-0.88, -0.47, 0.0)
        };
        assert!(palm(0.0).x < -0.8, "{}", palm(0.0));
        assert!(palm(90.0).z < -0.8, "{}", palm(90.0));
    }
}
