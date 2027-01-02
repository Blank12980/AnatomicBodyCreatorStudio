//! Walking and turning in real steps. A foot that carries weight stays where
//! it stands on the floor, the pelvis travels over it, and the knees follow.
use std::f32::consts::{PI, TAU};

use studio_anatomy::{blender_asset::Footing, ActionPose};
use studio_math::{Quat, Vec3};
use studio_schema::CharacterGender;

use super::locomotion::{hermite, smooth, Leg};
use super::{wrapped, MotionSample, HZ};

/// A closed curve through keys (share of the cycle, value). It is monotone
/// between two keys, so a foot never dips under the floor on its way.
struct Cycle(&'static [(f32, f32)]);

impl Cycle {
    fn at(&self, phase: f32) -> f32 {
        let keys = self.0;
        let n = keys.len();
        let next = keys.iter().position(|k| k.0 > phase).unwrap_or(0);
        let key = |i: usize| keys[(next + n - 2 + i) % n];
        // Distance to the following key and the slope on the way there.
        let span = |i: usize| (key(i + 1).0 - key(i).0).rem_euclid(1.0);
        let rate = |i: usize| (key(i + 1).1 - key(i).1) / span(i);
        let slope = |i: usize| {
            let (a, b) = (rate(i - 1), rate(i));
            if a * b <= 0.0 {
                return 0.0;
            }
            let (ha, hb) = (span(i - 1), span(i));
            let (wa, wb) = (2.0 * hb + ha, hb + 2.0 * ha);
            (wa + wb) / (wa / a + wb / b)
        };
        let long = span(1);
        let t = (phase - key(1).0).rem_euclid(1.0) / long;
        hermite(key(1).1, key(2).1, slope(1) * long, slope(2) * long, t)
    }
}

/// Swings once in a cycle, highest at `peak`.
fn wave(phase: f32, peak: f32) -> f32 {
    (TAU * (phase - peak)).cos()
}

/// Ticks of a whole stride, two steps.
pub(super) const STRIDE: u64 = 256;
/// Share of the stride a foot stands on the floor.
const STANCE: f32 = 0.61;

// From the heel over the whole sole to the ball: normal gait by phase.
const PITCH: Cycle = Cycle(&[
    (0.0, -17.0),
    (0.10, 0.0),
    (0.35, 0.0),
    (0.44, 3.5),
    (0.50, 10.5),
    (0.56, 25.0),
    (0.61, 44.0),
    (0.67, 58.0),
    (0.76, 37.0),
    (0.86, 0.0),
    (0.95, -16.0),
]);
const TOES: Cycle = Cycle(&[
    (0.0, 0.0),
    (0.35, 0.0),
    (0.44, 3.5),
    (0.50, 10.5),
    (0.56, 25.0),
    (0.61, 40.0),
    (0.70, 30.0),
    (0.82, 0.0),
]);

/// What makes the walk of one figure. Lengths in metres for a leg of 0.85 m.
struct Gait {
    step: f32,
    /// Where the heel comes down, ahead of the hips.
    ahead: f32,
    /// Distance of the ankles from the middle line.
    track: f32,
    /// Mean height of the pelvis and how far it rises and falls.
    rise: [f32; 2],
    sway: f32,
    roll: [f32; 2],
    /// Turn of the pelvis with the leg in front, of the chest against it.
    yaw: [f32; 2],
    lean: f32,
    arms: [f32; 2],
    elbows: [f32; 2],
    toe_out: f32,
}

const WOMAN: Gait = Gait {
    step: 0.56,
    ahead: 0.266,
    track: 0.048,
    rise: [-0.0245, 0.0112],
    sway: 0.021,
    roll: [3.9, -1.9],
    yaw: [6.0, 4.4],
    lean: 1.2,
    arms: [-4.0, 18.0],
    elbows: [19.0, 9.0],
    toe_out: -3.0,
};
const MAN: Gait = Gait {
    step: 0.60,
    ahead: 0.284,
    track: 0.072,
    rise: [-0.0275, 0.0125],
    sway: 0.017,
    roll: [2.6, -1.2],
    yaw: [4.5, 4.0],
    lean: 2.2,
    arms: [-4.0, 20.0],
    elbows: [22.0, 10.0],
    toe_out: 1.5,
};

impl Gait {
    fn of(leg: &Leg) -> &'static Self {
        match leg.gender {
            CharacterGender::Female => &WOMAN,
            CharacterGender::Male => &MAN,
        }
    }

    /// The left foot at a share of the stride since its heel came down.
    fn foot(&self, leg: &Leg, phase: f32) -> (Vec3, f32) {
        let travel = 2.0 * self.step * leg.scale;
        let ahead = self.ahead * leg.scale;
        // On the floor the foot moves with the ground, only its heel and
        // then its toes roll.
        let stands = |phase: f32| {
            let pitch = PITCH.at(phase);
            leg.roll(pitch) + Vec3::Z * (ahead - travel * phase)
        };
        let pitch = PITCH.at(phase);
        if phase < STANCE {
            return (stands(phase), pitch);
        }
        let free = 1.0 - STANCE;
        let u = (phase - STANCE) / free;
        let step = 0.001;
        let (from, to) = (stands(STANCE), stands(0.0));
        let leave = (from - stands(STANCE - step)) / step * free;
        let arrive = (stands(step) - to) / step * free;
        let mut at = hermite(from, to, leave, arrive, u);
        // The knee lifts the foot over the floor soon after the toes let go.
        at.y += 0.042 * leg.foot_scale * u * u * (1.0 - u).powi(5) / 0.01517;
        (at, pitch)
    }
}

impl MotionSample {
    /// Way over the ground in metres per second.
    pub(super) fn walking_speed(leg: &Leg) -> f32 {
        2.0 * Gait::of(leg).step * leg.scale * (HZ as f32 / STRIDE as f32)
    }

    pub(super) fn walk(time: f32, leg: &Leg) -> Self {
        let gait = Gait::of(leg);
        let phase = (time * HZ as f32 / STRIDE as f32).fract();
        let track = leg.track(gait.track);
        let feet = std::array::from_fn(|i| {
            let side = 1.0 - 2.0 * i as f32;
            let phase = (phase + 0.5 * i as f32).fract();
            let (mut at, pitch) = gait.foot(leg, phase);
            // The free foot passes the other one in a small arc.
            let pass = ((phase - STANCE) / (1.0 - STANCE)).max(0.0);
            at.x = side * (track + 0.017 * (PI * pass).sin().powi(2));
            Footing {
                weight: 1.0,
                at,
                yaw_deg: side * gait.toe_out,
                pitch_deg: pitch,
                toes_deg: TOES.at(phase),
            }
        });
        // The chest and the arms swing against the pelvis and the legs.
        let pelvis = -gait.yaw[0] * wave(phase, 0.98);
        let chest = gait.yaw[1] * wave(phase, 0.01);
        let ribs = gait.roll[1] * wave(phase, 0.22);
        let [middle, swing] = gait.arms;
        let swing = swing * wave(phase, 0.02);
        let [bend, fold] = gait.elbows;
        let fold = fold * wave(phase, 0.07);
        let bob = (2.0 * TAU * (phase - 0.31)).cos();
        Self {
            pose: ActionPose {
                root_y: (gait.rise[0] + gait.rise[1] * bob) * leg.scale,
                root_z: 0.006 * (2.0 * TAU * (phase - 0.12)).cos(),
                lean: gait.lean - 0.5 * bob,
                counter_yaw: 0.55 * chest - pelvis,
                roll: [gait.roll[0] * wave(phase, 0.20), ribs],
                // The eyes stay on the way ahead.
                head: [-0.9 * chest, 0.6 * bob, -0.85 * ribs],
                arm_in: 20.5,
                grip: 0.42,
                shoulder: [middle - swing, middle + swing],
                elbow: [bend - fold, bend + fold],
                feet,
                ..Default::default()
            },
            sway: gait.sway * leg.scale * wave(phase, 0.29),
            twist_deg: chest,
            ..Default::default()
        }
    }
}

/// One step of a turn: which foot, from when to when, and the share of the
/// whole angle it stands at afterwards.
struct Step {
    inner: bool,
    from: f32,
    to: f32,
    share: f32,
}

const fn step(inner: bool, from: f32, to: f32, share: f32) -> Step {
    Step {
        inner,
        from,
        to,
        share,
    }
}

// The foot on the inside opens, the other one steps around it. The toes never
// point at each other by more than a hip can turn.
const SHORT: [Step; 2] = [step(true, 0.22, 0.58, 1.0), step(false, 0.56, 0.94, 1.0)];
const LONG: [Step; 4] = [
    step(true, 0.24, 0.62, 0.43),
    step(false, 0.60, 1.01, 0.58),
    step(true, 0.99, 1.39, 1.0),
    step(false, 1.37, 1.75, 1.0),
];

/// A turn on the spot, positive to the left. It begins and ends standing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turn {
    pub from: f32,
    pub angle: f32,
}

impl Turn {
    fn steps(&self) -> &'static [Step] {
        if self.angle.abs() > 75.0 {
            &LONG
        } else {
            &SHORT
        }
    }

    /// Seconds until the figure stands again.
    pub fn seconds(&self) -> f32 {
        self.steps().last().map_or(0.0, |s| s.to) + 0.25
    }

    /// Angle of the body after `t` seconds, with even speed in between.
    fn course(&self, t: f32) -> f32 {
        let (start, ease) = (0.10, 0.30);
        let t = (t - start).max(0.0);
        let end = self.seconds() - 0.17 - start;
        let speed = 1.0 / (end - ease);
        let rise = |t: f32| {
            // Integral of a smooth start.
            let u = (t / ease).min(1.0);
            ease * (u * u * u - 0.5 * u.powi(4)) + (t - ease).max(0.0)
        };
        let way = if t < 0.5 * end {
            speed * rise(t)
        } else {
            1.0 - speed * rise((end - t).max(0.0))
        };
        self.angle * way
    }

    pub fn at(&self, t: f32, leg: &Leg) -> MotionSample {
        let left = self.angle >= 0.0;
        let body = self.course(t);
        let mut feet = [Footing::default(); 2];
        // Share of the weight on the left foot, away from an even stand.
        let mut load = 0.0;
        for (i, foot) in feet.iter_mut().enumerate() {
            let side = 1.0 - 2.0 * i as f32;
            let mut angle = 0.0;
            for s in self
                .steps()
                .iter()
                .filter(|s| s.inner == (left == (i == 0)))
            {
                let u = ((t - s.from) / (s.to - s.from)).clamp(0.0, 1.0);
                angle += (self.angle * s.share - angle) * smooth((u - 0.05) / 0.90);
                foot.at.y += 0.040 * leg.foot_scale * (PI * u).sin().powi(2);
                // The heel leaves first, the ball of the foot arrives first.
                foot.pitch_deg += 26.0 * u * u * (1.0 - u).powi(3) / 0.03456;
                foot.toes_deg += 16.0 * u * u * (1.0 - u).powi(4) / 0.02195;
                let lean = (t - 0.5 * (s.from + s.to)) / 0.33;
                load -= side * (0.5 * PI * lean.clamp(-1.0, 1.0)).cos().powi(2);
            }
            // The foot stays where it is while the body turns above it.
            let yaw = Quat::from_rotation_y((angle - body).to_radians());
            let rest = leg.legs[i].ankle() * Vec3::new(1.0, 0.0, 1.0);
            foot.weight = 1.0;
            foot.yaw_deg = angle - body;
            foot.at += yaw * (rest + leg.roll(foot.pitch_deg)) - rest;
        }
        let places = [0, 1].map(|i| {
            let rest = leg.legs[i].ankle();
            Vec3::new(rest.x + feet[i].at.x, 0.0, rest.z + feet[i].at.z)
        });
        let shift = (places[0] - places[1]) * (0.12 * load);
        let busy = smooth(t / 0.3) * smooth((self.seconds() - t) / 0.3);
        // The eyes turn first, then the chest, and the arms come last.
        let chest = self.course(t + 0.05) - body;
        let gaze = (self.course(t + 0.22) - body).clamp(-38.0, 38.0);
        let trail = 0.6 * (body - self.course(t - 0.12));
        MotionSample {
            pose: ActionPose {
                heading: wrapped(self.from + body),
                root_y: -0.015 * leg.scale * busy,
                root_z: shift.z,
                lean: 1.0,
                counter_yaw: 0.55 * chest,
                roll: [2.4 * load, -1.2 * load],
                head: [gaze - chest, 2.0 * busy, 0.8 * load],
                arm_in: 20.0 - 2.5 * busy,
                grip: 0.35,
                shoulder: [1.0 + trail, 1.0 - trail],
                elbow: [14.0 + 5.0 * busy; 2],
                feet,
                ..Default::default()
            },
            sway: shift.x,
            twist_deg: chest,
            ..Default::default()
        }
    }
}

/// Seconds the figure shows its back and its front between two turns.
const PAUSE: f32 = 1.25;
const HALF: Turn = Turn {
    from: 0.0,
    angle: 180.0,
};

/// Ticks until the figure has turned around completely.
pub(super) fn around() -> u64 {
    (2.0 * f64::from(HALF.seconds() + PAUSE) * HZ).round() as u64
}

impl MotionSample {
    pub(super) fn around(time: f32, leg: &Leg) -> Self {
        let half = HALF.seconds() + PAUSE;
        let from = if time < half { 0.0 } else { 180.0 };
        Turn { from, ..HALF }.at(time % half, leg)
    }
}
