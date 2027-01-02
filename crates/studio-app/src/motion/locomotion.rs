use std::f32::consts::{PI, TAU};
use std::ops::{Add, Mul, Sub};

use studio_anatomy::blender_asset::{Footing, StandingLeg};
use studio_anatomy::{ActionPose, CausalDeformParams, SculptedCharacterAsset};
use studio_math::{Quat, Vec3};
use studio_schema::CharacterGender;

use super::{wrapped, MotionSample};

pub(super) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// From `a` to `b` with the given slopes at both ends.
pub(super) fn hermite<V>(a: V, b: V, da: V, db: V, t: f32) -> V
where
    V: Copy + Add<Output = V> + Sub<Output = V> + Mul<f32, Output = V>,
{
    a + (b - a) * smooth(t) + (da * (1.0 - t) - db * t) * (t * (1.0 - t))
}

/// Legs of the figure as they are. Stretching a segment changes the bend of
/// the knee, not the place of the foot.
pub(super) struct Leg {
    pub legs: [StandingLeg; 2],
    pub gender: CharacterGender,
    /// Room the thighs need beyond that of the canon, 0 to 1.
    stout: f32,
    upper: f32,
    lower: f32,
    rest_upper: f32,
    rest_lower: f32,
    pub scale: f32,
    pub foot_scale: f32,
}

impl Leg {
    pub(super) fn new(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> Self {
        let legs = asset.standing_legs(p);
        let (a, b) = (legs[0].thigh, legs[0].shin);
        let height = (1.0 + p.height_delta).clamp(0.75, 1.35);
        let upper = a.y.hypot(a.z);
        let lower = b.y.hypot(b.z);
        let rest_upper = a.z.atan2(-a.y);
        let rest_lower = b.z.atan2(-b.y);
        Self {
            legs,
            gender: asset.gender,
            stout: (p.thigh_fat * 0.7 + p.body_fat * 0.5).clamp(0.0, 1.0),
            upper,
            lower,
            rest_upper,
            rest_lower,
            scale: (upper + lower) / 0.848,
            foot_scale: height * (1.0 + p.foot_size * 0.38).clamp(0.70, 1.48),
        }
    }

    /// Way of the ankle when the standing foot rolls over its heel or its
    /// ball by some degrees.
    pub(super) fn roll(&self, pitch_deg: f32) -> Vec3 {
        let leg = &self.legs[0];
        let arm = if pitch_deg < 0.0 { leg.heel } else { leg.ball };
        let arm = arm * Vec3::new(0.0, 1.0, 1.0);
        arm - Quat::from_rotation_x(pitch_deg.to_radians()) * arm
    }

    /// Way of the left ankle from its place at rest to a line beside the
    /// middle, as far as the thighs allow.
    pub(super) fn track(&self, line: f32) -> f32 {
        let rest = self.legs[0].ankle().x;
        let line = line * self.scale;
        (line + (rest - line).max(0.0) * self.stout).min(rest) - rest
    }

    fn place(&self, pose: &mut ActionPose, i: usize, forward: f32, clearance: f32, pitch: f32) {
        let (a, b) = (self.upper, self.lower);
        let angle = pitch.to_radians();
        // Roll around the forefoot on toe-off.
        let rise = (0.158 * angle.sin() + 0.067 * (angle.cos() - 1.0)) * self.foot_scale;
        let down =
            a * self.rest_upper.cos() + b * self.rest_lower.cos() + pose.root_y - clearance - rise;
        let z = a * self.rest_upper.sin() + b * self.rest_lower.sin() + forward * self.scale;
        let bend = ((down * down + z * z - a * a - b * b) / (2.0 * a * b))
            .clamp(-1.0, 1.0)
            .acos();
        let thigh = z.atan2(down) + (b * bend.sin()).atan2(a + b * bend.cos());
        pose.thigh[i] = (thigh - self.rest_upper).to_degrees();
        pose.knee[i] = (bend - self.rest_upper + self.rest_lower).to_degrees();
        pose.ankle[i] = pitch + pose.thigh[i] - pose.knee[i];
    }
}

impl MotionSample {
    pub(super) fn jump(time: f32, leg: &Leg) -> Self {
        // 360 ticks. Match vertical position and velocity at both ends of flight.
        let t = time % 1.5;
        let flight = (t - 0.54).clamp(0.0, 0.4);
        let airborne = (PI * flight / 0.4).sin().max(0.0).powi(2);
        let ascent = 4.905 * flight * (0.4 - flight);
        let dip = t.min(1.48 - t);
        let crouch = smooth(dip / 0.36);
        let push = ((dip - 0.36) / 0.18).clamp(0.0, 1.0);
        let toe = smooth((push - 0.55) / 0.45);
        let extension = hermite(
            -0.138 * leg.scale,
            0.030 * leg.foot_scale,
            0.0,
            1.962 * 0.18,
            push,
        );
        let compression = crouch * (1.0 - smooth(push));
        let lift = ascent + 0.040 * airborne * leg.scale;
        let mut pose = ActionPose {
            root_y: extension * crouch + ascent,
            lean: 23.0 * compression + 3.0 * airborne,
            arm_in: 20.0,
            grip: 0.6,
            shoulder: [if t < 0.74 {
                -20.0 * compression + 43.0 * smooth(push)
            } else {
                43.0 * smooth(push) + 25.0 * compression
            }; 2],
            elbow: [12.0 + 12.0 * crouch; 2],
            ..Default::default()
        };
        for i in 0..2 {
            leg.place(
                &mut pose,
                i,
                -0.065 * airborne,
                lift,
                15.0 * toe + 10.0 * airborne,
            );
        }
        Self {
            pose,
            lift,
            ..Default::default()
        }
    }

    pub(super) fn run(time: f32, leg: &Leg) -> Self {
        // 180 steps/min on a treadmill. Constant belt velocity in stance;
        // match it at both endpoints of the recovery spline.
        let stride = (time * 1.5).fract();
        let phase = TAU * stride;
        let step = (2.0 * stride).fract();
        let stance = 0.66;
        let air_t = ((step - stance) / 3.0).max(0.0);
        let air_duration = (1.0 - stance) / 3.0;
        let lift = 4.905 * air_t * (air_duration - air_t);
        let swing = (phase + 0.60).cos();
        // v_contact = g * air_duration / 2. A parabolic stance with
        // derivative 4 * compression / stance_duration must meet that speed.
        let compression = 0.125 * 9.81 * air_duration * (stance / 3.0);
        let root = -0.064 * leg.scale
            + if step < stance {
                compression * (2.0 * step / stance - 1.0).powi(2)
            } else {
                compression + lift
            };
        let mut pose = ActionPose {
            root_y: root,
            lean: 10.0 + 1.5 * (phase * 2.0 - 1.0).cos(),
            counter_yaw: 8.0 * swing,
            arm_in: 21.0,
            grip: 0.75,
            shoulder: [-12.0 - 36.0 * swing, -12.0 + 36.0 * swing],
            elbow: [72.0 - 12.0 * swing, 72.0 + 12.0 * swing],
            ..Default::default()
        };
        let mut sole = f32::MAX;
        for i in 0..2 {
            let f = (stride + i as f32 * 0.5).fract();
            let support = stance * 0.5;
            let (z, height, pitch) = if f < support {
                (
                    0.16 - 0.45 * f / support,
                    0.0,
                    26.0 * smooth((f / support - 0.5) * 2.0),
                )
            } else {
                let u = (f - support) / (1.0 - support);
                let speed = -0.45 * (1.0 - support) / support;
                let z = hermite(-0.29, 0.16, speed, speed, u);
                let pitch = 26.0 * (1.0 - smooth(u)) + 18.0 * (PI * u).sin().powi(2);
                let height = 0.27 * (PI * u).sin().powi(2) * (1.45 - u) * leg.scale;
                (z, height, pitch)
            };
            sole = sole.min(height);
            leg.place(&mut pose, i, z, height, pitch);
            if f >= support {
                // The toes hang behind. An ankle hardly bends towards the
                // shin, whatever the shin does.
                const CLOSED: f32 = -16.0;
                const SOFT: f32 = 5.0;
                let u = (f - support) / (1.0 - support);
                let bent = pose.ankle[i];
                let free = CLOSED + SOFT * ((bent - CLOSED) / SOFT).exp().ln_1p();
                pose.ankle[i] += (free - bent) * smooth((0.5 - (u - 0.5).abs()) / 0.14);
            }
        }
        Self {
            pose,
            lift: sole,
            sway: 0.017 * (phase - 1.0).cos(),
            twist_deg: 6.5 * swing,
        }
    }
}

pub(super) fn interpolate(a: ActionPose, b: ActionPose, t: f32) -> ActionPose {
    fn mix<V>(a: V, b: V, t: f32) -> V
    where
        V: Copy + Add<Output = V> + Sub<Output = V> + Mul<f32, Output = V>,
    {
        a + (b - a) * t
    }
    fn each<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
        std::array::from_fn(|i| mix(a[i], b[i], t))
    }
    ActionPose {
        // The shorter way around.
        heading: wrapped(a.heading + wrapped(b.heading - a.heading) * t),
        root_y: mix(a.root_y, b.root_y, t),
        root_z: mix(a.root_z, b.root_z, t),
        lean: mix(a.lean, b.lean, t),
        counter_yaw: mix(a.counter_yaw, b.counter_yaw, t),
        roll: each(a.roll, b.roll, t),
        head: each(a.head, b.head, t),
        arm_in: mix(a.arm_in, b.arm_in, t),
        grip: mix(a.grip, b.grip, t),
        shoulder: each(a.shoulder, b.shoulder, t),
        elbow: each(a.elbow, b.elbow, t),
        thigh: each(a.thigh, b.thigh, t),
        knee: each(a.knee, b.knee, t),
        ankle: each(a.ankle, b.ankle, t),
        feet: std::array::from_fn(|i| {
            let (a, b) = (a.feet[i], b.feet[i]);
            Footing {
                weight: mix(a.weight, b.weight, t),
                at: mix(a.at, b.at, t),
                yaw_deg: mix(a.yaw_deg, b.yaw_deg, t),
                pitch_deg: mix(a.pitch_deg, b.pitch_deg, t),
                toes_deg: mix(a.toes_deg, b.toes_deg, t),
            }
        }),
    }
}
