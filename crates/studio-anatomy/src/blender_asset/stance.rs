//! Shape the limbs in rest space. Stance belongs to the skeleton, so it
//! precedes skinning, muscle offsets and the construction of fitted garments.
//! Here also is the way from a foot on the floor back to the hip.
use super::{
    ActionPose, BoneRole, CausalDeformParams, Quat, SculptedBone, SculptedCharacterAsset, Vec2,
    Vec3,
};
use studio_math::Mat3;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Stance {
    pub thigh: Quat,
    pub shin: Quat,
}

impl Stance {
    pub fn solve(
        bones: &[SculptedBone],
        amount: f32,
        pelvis: f32,
        thigh: f32,
        shin: f32,
        foot: f32,
    ) -> [Self; 2] {
        use BoneRole::*;
        if amount == 0. {
            return [Self::default(); 2];
        }
        let joint = |role| bones.iter().find(|b| b.role == role).map(|b| b.head_rest);
        [(UpperLegL, LowerLegL, FootL), (UpperLegR, LowerLegR, FootR)].map(|(a, b, c)| {
            let (Some(hip), Some(knee), Some(ankle)) = (joint(a), joint(b), joint(c)) else {
                return Self::default();
            };
            let upper = (knee - hip) * thigh;
            let lower = (ankle - knee) * shin;
            let x = hip.x * pelvis + upper.x + lower.x;
            // Reserve the inner half-width of the shoe and a minimum calf clearance.
            let clearance = (0.060 * foot + 0.004).max(0.053);
            let shift = -x.signum() * (x.abs() - clearance).max(0.) * amount;
            let bend = |v: Vec3, dx: f32| {
                // Solve the frontal projection without stretching either bone.
                let r = v.x.hypot(v.y);
                if r < 0.001 || v.y >= 0. || dx == 0. {
                    return Quat::IDENTITY;
                }
                let target = ((v.x + dx) / r).clamp(-1., 1.).asin();
                Quat::from_rotation_z((target - v.x.atan2(-v.y)).clamp(-0.105, 0.105))
            };
            Self {
                thigh: bend(upper, shift * 0.57),
                shin: bend(lower, shift * 0.43),
            }
        })
    }
}

pub(super) struct LegShape {
    pub pelv_scale: f32,
    pub thigh_s: f32,
    pub shin_s: f32,
    pub foot_s: f32,
    pub stance_in: f32,
    pub stance: [Stance; 2],
}

impl SculptedCharacterAsset {
    pub(super) fn leg_shape(&self, params: &CausalDeformParams) -> LegShape {
        let pelv_scale = (1.0 + params.pelvis_width * 0.35).clamp(0.68, 1.45);
        // The legs carry the height that the shorter neck gave up.
        let leg_base = (1.014 + params.leg_length * 0.28).clamp(0.74, 1.34);
        let thigh_s = (leg_base * (1.0 + params.thigh_shin_ratio * 0.20)).clamp(0.70, 1.40);
        let shin_s = (leg_base * (1.0 - params.thigh_shin_ratio * 0.20)).clamp(0.70, 1.40);
        let foot_s = (1.0 + params.foot_size * 0.38).clamp(0.70, 1.48);
        let stance_in = params.stance_in.clamp(0., 1.);
        let stance = Stance::solve(&self.bones, stance_in, pelv_scale, thigh_s, shin_s, foot_s);

        LegShape {
            pelv_scale,
            thigh_s,
            shin_s,
            foot_s,
            stance_in,
            stance,
        }
    }

    /// Both legs as they stand on the floor under a level pelvis.
    #[must_use]
    pub fn standing_legs(&self, params: &CausalDeformParams) -> [StandingLeg; 2] {
        use BoneRole::*;
        let shape = self.leg_shape(params);
        let scale = (1. + params.height_delta).clamp(0.75, 1.35);
        let bone = |role| self.bones.iter().find(|b| b.role == role);
        let head = |role| bone(role).map_or(Vec3::ZERO, |b| b.head_rest);
        let root = head(Hips);
        let lift = shape.thigh_s * 0.52 + shape.shin_s * 0.48;
        let sides = [
            (UpperLegL, LowerLegL, FootL, ToesL, "Heel.L"),
            (UpperLegR, LowerLegR, FootR, ToesR, "Heel.R"),
        ];
        std::array::from_fn(|i| {
            let (hip, knee, foot, toes, heel) = sides[i];
            let [hip, knee, ankle, ball] = [hip, knee, foot, toes].map(head);
            let heel = self.bones.iter().find(|b| b.name == heel);
            let heel = heel.map_or(ankle, |b| b.tail_rest);
            let stance = shape.stance[i];
            let side = (hip - root) * Vec3::new(shape.pelv_scale, 1., 1.);
            StandingLeg {
                hip: (Vec3::new(root.x, root.y * lift, root.z) + side) * scale,
                thigh: stance.thigh * (knee - hip) * (scale * shape.thigh_s),
                shin: stance.shin * (ankle - knee) * (scale * shape.shin_s),
                heel: (heel - ankle) * (scale * shape.foot_s),
                ball: (ball - ankle) * (scale * shape.foot_s),
                stance,
            }
        })
    }
}

/// One leg of the standing figure after all sliders, metres.
#[derive(Clone, Copy, Debug, Default)]
pub struct StandingLeg {
    pub hip: Vec3,
    /// From the hip to the knee and from there to the ankle.
    pub thigh: Vec3,
    pub shin: Vec3,
    /// From the ankle to the points a foot rolls over: the end of the heel
    /// and the root of the toes.
    pub heel: Vec3,
    pub ball: Vec3,
    stance: Stance,
}

/// A foot that is led to a place, the knee follows. Directions belong to the
/// figure, with Z ahead of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    /// Share of this pose. Zero leaves the leg to its angles.
    pub weight: f32,
    /// Way of the ankle from its place at rest, metres.
    pub at: Vec3,
    /// Turn of the foot around the vertical, degrees.
    pub yaw_deg: f32,
    /// Positive lifts the heel, negative the toes, degrees.
    pub pitch_deg: f32,
    /// Bend of the toes towards the shin, degrees.
    pub toes_deg: f32,
}

/// Rotations of one leg from the bind pose.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LegTurns {
    pub hip: Quat,
    /// Lower half of the thigh. It takes the rest of the turn of the knee.
    pub thigh: Quat,
    pub shin: Quat,
    pub foot: Quat,
}

fn basis(along: Vec3, hinge: Vec3) -> Mat3 {
    Mat3::from_cols(along, hinge, along.cross(hinge))
}

impl StandingLeg {
    #[must_use]
    pub fn ankle(&self) -> Vec3 {
        self.hip + self.thigh + self.shin
    }

    #[must_use]
    pub fn length(&self) -> f32 {
        self.thigh.length() + self.shin.length()
    }

    /// Way from the hip to the ankle that keeps the knee from locking. A leg
    /// that stands straighter than that by itself may do so.
    fn reach(&self) -> f32 {
        (self.length() * 0.9995).max((self.thigh + self.shin).length())
    }

    /// Way of the knee at rest from the line between hip and ankle.
    fn bulge(&self) -> Vec3 {
        let line = (self.thigh + self.shin).normalize_or(Vec3::NEG_Y);
        let bulge = self.thigh.reject_from_normalized(line);
        if bulge.length() > 0.004 * self.length() && bulge.z > 0. {
            bulge
        } else {
            Vec3::Z.reject_from_normalized(line) * 0.001
        }
    }

    /// The foot of a pose, whether it is led or carried by the angles of the
    /// leg. These belong to a level pelvis too: when it tilts or turns, the
    /// feet stay on their way and the knees give in.
    pub(super) fn step(&self, pose: &ActionPose, i: usize) -> Footing {
        let led = &pose.feet[i];
        let share = led.weight.clamp(0., 1.);
        let swing = |v: Vec3, degrees: f32| Quat::from_rotation_x(degrees.to_radians()) * v - v;
        let shin = pose.knee[i] - pose.thigh[i];
        let free = swing(self.thigh, -pose.thigh[i]) + swing(self.shin, shin);
        let free = free + Vec3::Y * pose.root_y;
        let pitch = shin + pose.ankle[i];
        Footing {
            weight: 1.,
            at: free.lerp(led.at, share),
            yaw_deg: led.yaw_deg * share,
            pitch_deg: pitch + (led.pitch_deg - pitch) * share,
            toes_deg: led.toes_deg * share,
        }
    }

    /// How far a hip has to sink for the foot to arrive.
    pub(super) fn shortage(&self, foot: &Footing, hip: Vec3) -> f32 {
        let ankle = self.ankle() + foot.at;
        let reach = self.reach();
        let aside = Vec2::new(ankle.x - hip.x, ankle.z - hip.z).length();
        let high = (reach * reach - aside * aside).max(0.).sqrt();
        (hip.y - ankle.y - high).max(0.)
    }

    /// Bends the leg between a hip and the foot. `sunk` is the way the pelvis
    /// has gone down although its joint has not moved yet.
    pub(super) fn solve(&self, foot: &Footing, hip: Vec3, pelvis: Quat, sunk: f32) -> LegTurns {
        let (a, b) = (self.thigh.length(), self.shin.length());
        let yaw = Quat::from_rotation_y(foot.yaw_deg.to_radians());
        let goal = self.ankle() + foot.at + Vec3::Y * sunk - hip;
        let reach = goal.length().clamp((a - b).abs() + 0.2 * a, self.reach());
        let to = goal.normalize_or(Vec3::NEG_Y);

        let cos = ((a * a + reach * reach - b * b) / (2. * a * reach)).clamp(-1., 1.);
        let sin = (1. - cos * cos).sqrt();
        // The knee moves straight ahead when it bends. It looks over the foot,
        // the pelvis only holds it back a little.
        let rest = self.bulge();
        let aside = rest.x.clamp(-0.9 * a * sin, 0.9 * a * sin);
        let pole = Vec3::new(aside, 0., (a * a * sin * sin - aside * aside).sqrt());
        let ahead = pelvis * Vec3::Z;
        let front = Quat::from_rotation_y(ahead.x.atan2(ahead.z));
        let aim = |q: Quat| {
            let v = (q * pole).reject_from_normalized(to);
            v.normalize_or(to.any_orthonormal_vector())
        };
        let bulge = aim(front.slerp(yaw, 0.75));
        let upper = to * cos + bulge * sin;
        let lower = ((to * reach - upper * a) / b).normalize_or(to);
        let hinge = bulge.cross(to);

        let line = (self.thigh + self.shin).normalize_or(Vec3::NEG_Y);
        let fold = rest.normalize_or(Vec3::Z).cross(line);
        let turn = |along: Vec3, bone: Vec3| {
            let bone = bone.normalize_or(line);
            Quat::from_mat3(&(basis(along, hinge) * basis(bone, fold).transpose())).normalize()
        };
        let thigh = turn(upper, self.thigh) * self.stance.thigh;
        // Skin around the hip follows only half of the turn of the knee.
        let still = aim(front).cross(to).reject_from_normalized(upper);
        let twist = still.normalize_or(hinge).cross(hinge).dot(upper);
        let twist = twist.clamp(-1., 1.).asin();
        LegTurns {
            hip: Quat::from_axis_angle(upper, -0.5 * twist) * thigh,
            thigh,
            shin: turn(lower, self.shin) * self.stance.shin,
            foot: yaw * Quat::from_rotation_x(foot.pitch_deg.to_radians()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;
    use super::super::{resolve_expression, skeleton::Skeleton};
    use super::*;

    fn solve(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> Skeleton {
        Skeleton::solve(asset, p, &resolve_expression(p), None)
    }

    fn bone(asset: &SculptedCharacterAsset, role: BoneRole) -> usize {
        asset.bones.iter().position(|b| b.role == role).unwrap()
    }

    /// Short, long and crooked legs.
    fn figures() -> Vec<CausalDeformParams> {
        let legs = [
            (0.0, 0.0, 0.0, 0.0),
            (0.8, 0.6, 1.0, -0.6),
            (-0.7, -0.8, 0.4, 0.9),
        ];
        let figure = |(length, ratio, close, foot)| CausalDeformParams {
            leg_length: length,
            thigh_shin_ratio: ratio,
            stance_in: close,
            foot_size: foot,
            height_delta: 0.3 * length,
            pelvis_width: -0.5 * ratio,
            ..Default::default()
        };
        let mut all: Vec<_> = legs.map(figure).into();
        all.push(CausalDeformParams::mira());
        all
    }

    #[test]
    fn a_standing_figure_keeps_its_legs_and_both_soles_on_the_floor() {
        for name in ["female", "male"] {
            let asset = asset(name);
            for mut p in figures() {
                (p.spine_arch_deg, p.hip_tilt_deg) = (0.0, 0.0);
                let level = solve(asset, &p);
                for (i, b) in asset.bones.iter().enumerate() {
                    let way = level.joints[i].distance(level.still[i]);
                    assert!(way < 0.0005, "{name} {}: {way}", b.name);
                }
                // A tilted pelvis bends one knee instead of lifting a foot.
                for (tilt, arch) in [(20.0, 0.0), (-12.0, 28.0), (0.0, -18.0)] {
                    (p.spine_arch_deg, p.hip_tilt_deg) = (arch, tilt);
                    let s = solve(asset, &p);
                    let [l, r] = [BoneRole::FootL, BoneRole::FootR].map(|r| bone(asset, r));
                    assert!(
                        (s.joints[l].y - s.joints[r].y).abs() < 0.0002,
                        "{name} {tilt}"
                    );
                    for foot in [l, r] {
                        assert!(s.turns[foot].angle_between(Quat::IDENTITY) < 0.002);
                        let slip = (s.joints[foot] - level.joints[foot]).with_y(0.0).length();
                        assert!(slip < 0.0005, "{name} {tilt}: {slip}");
                    }
                }
            }
        }
    }

    #[test]
    fn angles_of_a_leg_swing_it_straight_ahead() {
        let asset = asset("female");
        for mut p in figures() {
            (p.hip_tilt_deg, p.spine_arch_deg) = (0.0, 0.0);
            p.action.thigh = [62.0, -14.0];
            p.action.knee = [94.0, 21.0];
            p.action.ankle = [-9.0, 17.0];
            let legs = asset.standing_legs(&p);
            let s = solve(asset, &p);
            let swing = |degrees: f32| Quat::from_rotation_x(degrees.to_radians());
            let left = [
                (
                    BoneRole::LowerLegL,
                    legs[0].hip + swing(-62.0) * legs[0].thigh,
                ),
                (
                    BoneRole::LowerLegR,
                    legs[1].hip + swing(14.0) * legs[1].thigh,
                ),
            ];
            for (role, knee) in left {
                let far = s.joints[bone(asset, role)].distance(knee);
                assert!(far < 0.008, "{role:?}: {far}");
            }
            for (role, turn) in [(BoneRole::FootL, 23.0), (BoneRole::FootR, 52.0)] {
                let far = s.turns[bone(asset, role)].angle_between(swing(turn));
                assert!(far < 0.002, "{role:?}: {far}");
            }
        }
    }

    #[test]
    fn feet_arrive_wherever_the_pelvis_goes() {
        use BoneRole::*;
        let sides = [(UpperLegL, LowerLegL, FootL), (UpperLegR, LowerLegR, FootR)];
        for name in ["female", "male"] {
            let asset = asset(name);
            for mut p in figures() {
                let legs = asset.standing_legs(&p);
                for k in 0..24 {
                    let t = k as f32 * 0.71;
                    let wave = |f: f32| (f * t).sin();
                    p.motion_sway_x = 0.05 * wave(1.0);
                    p.motion_twist_deg = 14.0 * wave(1.7);
                    (p.hip_tilt_deg, p.spine_arch_deg) = (9.0 * wave(0.9), 12.0 * wave(0.6));
                    p.action.root_y = -0.05 + 0.05 * wave(1.3);
                    p.action.roll = [6.0 * wave(0.8), -3.0 * wave(0.8)];
                    for (i, foot) in p.action.feet.iter_mut().enumerate() {
                        let way = 1.0 - 2.0 * i as f32;
                        *foot = Footing {
                            weight: 1.0,
                            at: Vec3::new(0.0, 0.06 + 0.06 * wave(2.1), way * 0.24 * wave(1.1)),
                            yaw_deg: way * 24.0 * wave(1.9),
                            pitch_deg: 30.0 * wave(1.5),
                            toes_deg: 0.0,
                        };
                    }
                    let s = solve(asset, &p);
                    let at = |role| s.joints[bone(asset, role)];
                    // The pelvis may sink, so only the way between both feet
                    // is told.
                    let told = (legs[0].ankle() + p.action.feet[0].at)
                        - (legs[1].ankle() + p.action.feet[1].at);
                    let far = (at(FootL) - at(FootR)).distance(told);
                    assert!(far < 0.0008, "{name} {k}: {far}");
                    for (i, (hip, knee, foot)) in sides.into_iter().enumerate() {
                        let [hip, knee, ankle] = [hip, knee, foot].map(at);
                        let (a, b) = (knee - hip, ankle - knee);
                        let long = (a.length() - legs[i].thigh.length()).abs()
                            + (b.length() - legs[i].shin.length()).abs();
                        assert!(long < 0.0004, "{name} {k}: bones stretched by {long}");
                        let bend = a.angle_between(b).to_degrees();
                        assert!((1.0..125.0).contains(&bend), "{name} {k}: {bend}");
                        // Knees bend to the front and never to the back.
                        let line = (ankle - hip).normalize();
                        assert!(a.reject_from_normalized(line).z > 0.0, "{name} {k}");
                        let step = p.action.feet[i];
                        let sole = Quat::from_rotation_y(step.yaw_deg.to_radians())
                            * Quat::from_rotation_x(step.pitch_deg.to_radians());
                        let turn = s.turns[bone(asset, foot)].angle_between(sole);
                        assert!(turn < 0.002, "{name} {k}: {turn}");
                    }
                }
            }
        }
    }
}
