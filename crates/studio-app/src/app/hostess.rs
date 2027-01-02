//! The living side of the menu character: she watches the cursor, answers a
//! button with a mood of its own and passes the time with small gestures.
//! Everything is a target for a spring, so any moment can be interrupted.

use studio_anatomy::{CausalDeformParams, Reach};
use studio_math::{Vec2, Vec3};
use studio_schema::{AppScreen, FacialExpressionPreset as Mood};
use studio_ui::UiAction;

/// What she can notice during one frame. Directions are degrees from her
/// head: X to her left, Y up.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Cue {
    pub viewer: Vec2,
    pub cursor: Option<Vec2>,
    pub hovered: Option<UiAction>,
    /// The cursor moved since the last frame.
    pub stirred: bool,
}

/// Things to do with the hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Rest,
    Wave,
    Think,
    Hat,
    Hips,
    Rings,
    Behind,
    Cheer,
    Invite,
}

impl Act {
    /// What she does on her own, in order.
    const PASTIME: [Self; 6] = [
        Self::Wave,
        Self::Rings,
        Self::Behind,
        Self::Hat,
        Self::Think,
        Self::Hips,
    ];
}

/// A mood and a gesture for each button of the menu and its pages.
fn answer(action: UiAction) -> (Mood, f32, Act) {
    match action {
        UiAction::Navigate(AppScreen::NewCharacter) => (Mood::Happy, 1.0, Act::Cheer),
        UiAction::Navigate(AppScreen::Workspace) => (Mood::Wink, 1.0, Act::Invite),
        UiAction::Navigate(AppScreen::Presets) => (Mood::Surprised, 0.6, Act::Think),
        UiAction::Navigate(AppScreen::Settings) => (Mood::Smirk, 1.0, Act::Hat),
        UiAction::Navigate(AppScreen::Developer) => (Mood::Angry, 1.0, Act::Hips),
        UiAction::Navigate(AppScreen::About) => (Mood::Shy, 1.0, Act::Behind),
        // The way back to the menu.
        UiAction::Navigate(_) => (Mood::Sad, 0.6, Act::Rest),
        UiAction::ApplyPreset(_)
        | UiAction::Illustrate(_)
        | UiAction::SelectGender(_)
        | UiAction::ImportModelConfig
        | UiAction::ExportModelConfig => (Mood::Happy, 0.9, Act::Rest),
        _ => (Mood::Surprised, 0.4, Act::Rest),
    }
}

const PARTS: usize = 23;

/// A stance as plain numbers, so that every one of them can have a spring.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stance {
    arms: [Reach; 2],
    curl: [f32; 2],
    /// Turn, nod and tilt of the head on top of the gaze.
    head: Vec3,
    hips: f32,
    lean: f32,
}

impl Stance {
    fn parts(&self) -> [f32; PARTS] {
        let [l, r] = self.arms.map(|a| {
            let (w, e) = (a.wrist, a.elbow);
            [w.x, w.y, w.z, e.x, e.y, e.z, a.turn_deg, a.bend_deg]
        });
        let mut all = [0.0; PARTS];
        all[..8].copy_from_slice(&l);
        all[8..16].copy_from_slice(&r);
        all[16..18].copy_from_slice(&self.curl);
        all[18..21].copy_from_slice(&self.head.to_array());
        all[21] = self.hips;
        all[22] = self.lean;
        all
    }

    fn from_parts(all: &[f32; PARTS]) -> Self {
        let arm = |v: &[f32]| Reach {
            weight: 1.0,
            wrist: Vec3::from_slice(&v[..3]),
            elbow: Vec3::from_slice(&v[3..6]),
            turn_deg: v[6],
            bend_deg: v[7],
        };
        Self {
            arms: [arm(&all[..8]), arm(&all[8..16])],
            curl: [all[16], all[17]],
            head: Vec3::from_slice(&all[18..21]),
            hips: all[21],
            lean: all[22],
        }
    }

    fn write(&self, p: &mut CausalDeformParams) {
        p.reach = self.arms;
        p.finger_curl = self.curl;
        p.hip_tilt_deg = self.hips;
        p.torso_lean_deg = self.lean;
    }
}

fn arm(wrist: [f32; 3], elbow: [f32; 3], turn_deg: f32, bend_deg: f32) -> Reach {
    Reach {
        weight: 1.0,
        wrist: wrist.into(),
        elbow: elbow.into(),
        turn_deg,
        bend_deg,
    }
}

/// The stance of a gesture after `t` seconds of it.
fn stance(act: Act, t: f32) -> Stance {
    let wave = |hz: f32| (std::f32::consts::TAU * hz * t).sin();
    // Weight on one leg, elbows soft and hands ahead of the thighs.
    let rest = Stance {
        arms: [
            arm([-0.05, -0.64, 0.42], [0.90, -0.30, -0.35], 12.0, 38.0),
            arm([-0.07, -0.66, 0.48], [0.90, -0.30, -0.35], 12.0, 38.0),
        ],
        curl: [0.42, 0.34],
        head: Vec3::new(0.0, 0.0, -2.0),
        hips: 2.6 + 0.7 * wave(0.11),
        lean: 0.6 * wave(0.07),
    };
    let [left, right] = rest.arms;
    match act {
        Act::Rest => rest,
        Act::Wave => Stance {
            arms: [
                left,
                arm(
                    [0.36 + 0.07 * wave(1.5), 0.24, 0.34],
                    [0.40, -0.90, 0.10],
                    40.0,
                    -8.0 + 14.0 * wave(1.5),
                ),
            ],
            curl: [0.42, 0.05],
            head: Vec3::new(0.0, -2.0, -6.0),
            ..rest
        },
        Act::Think => Stance {
            arms: [
                arm([-0.30, -0.44, 0.40], [0.70, -0.70, 0.0], 20.0, 10.0),
                arm(
                    [-0.13, 0.09 + 0.01 * wave(0.8), 0.44],
                    [0.20, -1.0, 0.05],
                    -20.0,
                    20.0,
                ),
            ],
            curl: [0.40, 0.55],
            head: Vec3::new(4.0, -4.0, 6.0),
            ..rest
        },
        Act::Hat => Stance {
            arms: [
                left,
                arm(
                    [0.10, 0.49 + 0.012 * wave(0.9), 0.31],
                    [0.85, -0.55, 0.0],
                    30.0,
                    12.0,
                ),
            ],
            curl: [0.42, 0.45],
            head: Vec3::new(-3.0, 5.0 + 1.5 * wave(0.9), -5.0),
            ..rest
        },
        Act::Hips => Stance {
            arms: [
                arm([0.18, -0.60, 0.12], [1.0, 0.0, -0.30], 40.0, 30.0),
                arm([0.18, -0.60, 0.12], [1.0, 0.0, -0.30], 40.0, 30.0),
            ],
            curl: [0.45; 2],
            head: Vec3::new(0.0, 1.0, 5.0),
            lean: 3.0,
            ..rest
        },
        Act::Rings => Stance {
            arms: [
                arm(
                    [-0.05, -0.10, 0.52],
                    [0.70, -0.75, 0.0],
                    40.0 + 25.0 * wave(0.35),
                    -6.0,
                ),
                right,
            ],
            curl: [0.12 + 0.10 * wave(0.7), 0.34],
            head: Vec3::new(5.0, 2.0, -6.0),
            ..rest
        },
        Act::Behind => Stance {
            arms: [
                arm([-0.12, -0.74, -0.34], [0.90, -0.20, -0.30], 30.0, 0.0),
                arm([-0.12, -0.70, -0.34], [0.90, -0.20, -0.30], 30.0, 0.0),
            ],
            curl: [0.5; 2],
            head: Vec3::new(0.0, 0.0, 7.0 * wave(0.16)),
            hips: 5.0 * wave(0.16),
            lean: 5.0,
        },
        Act::Cheer => Stance {
            arms: [
                arm(
                    [-0.02, -0.12 + 0.03 * wave(1.8), 0.42],
                    [0.70, -0.75, 0.05],
                    0.0,
                    0.0,
                ),
                arm(
                    [-0.02, -0.12 + 0.03 * wave(1.8), 0.42],
                    [0.70, -0.75, 0.05],
                    0.0,
                    0.0,
                ),
            ],
            curl: [0.95; 2],
            head: Vec3::new(0.0, -3.0, 4.0 * wave(0.9)),
            ..rest
        },
        Act::Invite => Stance {
            arms: [
                left,
                arm(
                    [0.60, -0.34, 0.48],
                    [0.10, -0.95, -0.30],
                    -90.0,
                    -12.0 + 8.0 * wave(0.5),
                ),
            ],
            curl: [0.42, 0.20 + 0.18 * wave(0.9)],
            head: Vec3::new(0.0, 0.0, 6.0),
            ..rest
        },
    }
}

/// Her face and her eyes during a gesture of her own choice.
fn pastime(act: Act) -> (Mood, f32, Option<Vec2>) {
    match act {
        Act::Think => (Mood::Surprised, 0.22, Some(Vec2::new(-14.0, 17.0))),
        Act::Rings => (Mood::Happy, 0.55, Some(Vec2::new(12.0, -20.0))),
        Act::Hat => (Mood::Smirk, 0.8, None),
        Act::Wave | Act::Hips | Act::Cheer => (Mood::Happy, 0.9, None),
        Act::Invite => (Mood::Wink, 1.0, None),
        Act::Rest | Act::Behind => CALM,
    }
}

const CALM: (Mood, f32, Option<Vec2>) = (Mood::Happy, 0.5, None);
/// Seconds without the cursor moving before she finds something to do, and
/// the same while it rests on a button.
const PATIENCE: [f32; 2] = [2.5, 7.0];
/// One pastime, and the pause after it.
const HOLD: f32 = 4.2;
const PAUSE: f32 = 1.8;

/// Critically damped step towards `goal`, exact for any frame time.
fn spring(x: &mut f32, speed: &mut f32, goal: f32, rate: f32, dt: f32) {
    let gap = *x - goal;
    let push = (*speed + rate * gap) * dt;
    let fade = (-rate * dt).exp();
    *x = goal + (gap + push) * fade;
    *speed = (*speed - rate * push) * fade;
}

#[derive(Clone, Debug)]
pub(super) struct Hostess {
    parts: [f32; PARTS],
    speed: [f32; PARTS],
    /// Share of the gaze that the head takes, and the rest for the eyes.
    head: Vec2,
    head_speed: Vec2,
    eyes: Vec2,
    mood: Mood,
    strength: f32,
    clock: f32,
    still: f32,
    act: Act,
    since: f32,
    next: usize,
}

impl Default for Hostess {
    fn default() -> Self {
        Self {
            parts: stance(Act::Rest, 0.0).parts(),
            speed: [0.0; PARTS],
            head: Vec2::ZERO,
            head_speed: Vec2::ZERO,
            eyes: Vec2::ZERO,
            mood: CALM.0,
            strength: CALM.1,
            clock: 0.0,
            still: 0.0,
            act: Act::Rest,
            since: 0.0,
            next: 0,
        }
    }
}

impl Hostess {
    /// Lives through one frame and leaves the result in the character.
    pub(super) fn step(&mut self, dt: f32, cue: &Cue, p: &mut CausalDeformParams) {
        let dt = dt.clamp(0.0, 0.1);
        self.clock += dt;
        self.still = if cue.stirred { 0.0 } else { self.still + dt };
        let asked = cue.hovered.map(answer);

        let idle = self.still - PATIENCE[usize::from(asked.is_some())];
        let busy = idle >= 0.0 && idle % (HOLD + PAUSE) < HOLD;
        let act = if busy {
            let round = (idle / (HOLD + PAUSE)) as usize;
            Act::PASTIME[(self.next + round) % Act::PASTIME.len()]
        } else if idle >= 0.0 {
            Act::Rest
        } else {
            asked.map_or(Act::Rest, |a| a.2)
        };
        if cue.stirred && Act::PASTIME.contains(&self.act) && asked.is_none_or(|a| a.2 != self.act)
        {
            // Next time she starts with something else.
            let done = Act::PASTIME.iter().position(|a| *a == self.act);
            self.next = done.map_or(0, |i| i + 1);
        }
        if act == self.act {
            self.since += dt;
        } else {
            (self.act, self.since) = (act, 0.0);
        }

        let (mood, strength, look) = match asked {
            _ if busy => pastime(act),
            Some((mood, strength, _)) => (mood, strength, None),
            None => CALM,
        };
        self.feel(mood, strength, dt);

        // Resting sway keeps its own clock, gestures start from their first beat.
        let t = if act == Act::Rest {
            self.clock
        } else {
            self.since
        };
        for ((x, v), goal) in self
            .parts
            .iter_mut()
            .zip(&mut self.speed)
            .zip(stance(act, t).parts())
        {
            spring(x, v, goal, 7.5, dt);
        }
        let now = Stance::from_parts(&self.parts);

        // Eyes jump to a new target first, the head comes after them.
        let glance = cue.viewer + self.wander();
        let look = look.or(cue.cursor).unwrap_or(glance);
        // While she answers a button her face stays open to the viewer.
        let share = if asked.is_some() && !busy {
            Vec2::new(0.34, 0.24)
        } else {
            Vec2::new(0.62, 0.55)
        };
        let part = (look * share).clamp(Vec2::new(-30.0, -17.0), Vec2::new(30.0, 17.0));
        spring(&mut self.head.x, &mut self.head_speed.x, part.x, 6.5, dt);
        spring(&mut self.head.y, &mut self.head_speed.y, part.y, 6.5, dt);
        let turned = self.head + Vec2::new(now.head.x, -now.head.y);
        let eyes = (look - turned).clamp(Vec2::new(-21.0, -13.0), Vec2::new(21.0, 13.0));
        self.eyes += (eyes - self.eyes) * (1.0 - (-dt / 0.065).exp());

        now.write(p);
        p.head_yaw_deg = turned.x;
        p.head_pitch_deg = -turned.y;
        p.head_roll_deg = now.head.z;
        (p.eye_yaw_deg, p.eye_pitch_deg) = self.eyes.into();
        p.expression_preset = self.mood;
        p.expression_intensity = self.strength;
    }

    /// One expression relaxes before the next one appears.
    fn feel(&mut self, mood: Mood, strength: f32, dt: f32) {
        if self.mood == mood {
            self.strength += (strength - self.strength) * (1.0 - (-dt / 0.11).exp());
        } else {
            self.strength -= dt / 0.12;
            if self.strength <= 0.0 {
                (self.mood, self.strength) = (mood, 0.0);
            }
        }
    }

    /// Without a cursor she looks at the viewer and sometimes past them.
    fn wander(&self) -> Vec2 {
        const GLANCES: [(f32, f32); 5] = [
            (0.0, 0.0),
            (17.0, 3.0),
            (0.0, 0.0),
            (-20.0, -4.0),
            (6.0, 9.0),
        ];
        let i = (self.clock / 2.7) as usize % GLANCES.len();
        GLANCES[i].into()
    }

    /// A still picture: the gesture at its first beat, eyes on the viewer.
    pub(super) fn portrait(act: Act, viewer: Vec2, p: &mut CausalDeformParams) {
        let (mood, strength, look) = pastime(act);
        let now = stance(act, 0.0);
        now.write(p);
        let look = look.unwrap_or(viewer);
        p.head_yaw_deg = look.x * 0.62 + now.head.x;
        p.head_pitch_deg = now.head.y - look.y * 0.55;
        p.head_roll_deg = now.head.z;
        p.eye_yaw_deg = look.x - p.head_yaw_deg;
        p.eye_pitch_deg = look.y + p.head_pitch_deg;
        (p.expression_preset, p.expression_intensity) = (mood, strength);
    }

    /// For reduced motion: no gaze and no gestures, only the mood answers.
    pub(super) fn calm(cue: &Cue, p: &mut CausalDeformParams) {
        Self::portrait(Act::Rest, cue.viewer, p);
        if let Some((mood, strength, _)) = cue.hovered.map(answer) {
            (p.expression_preset, p.expression_intensity) = (mood, strength);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const BUTTONS: [AppScreen; 6] = [
        AppScreen::NewCharacter,
        AppScreen::Workspace,
        AppScreen::Presets,
        AppScreen::Settings,
        AppScreen::Developer,
        AppScreen::About,
    ];

    fn viewer() -> Cue {
        Cue {
            viewer: Vec2::new(9.0, -4.0),
            ..Cue::default()
        }
    }

    /// Lives for some seconds and hands every frame over.
    fn live(
        her: &mut Hostess,
        p: &mut CausalDeformParams,
        cue: Cue,
        seconds: f32,
        mut frame: impl FnMut(&CausalDeformParams),
    ) {
        for _ in 0..(seconds / DT).round() as u32 {
            her.step(DT, &cue, p);
            frame(p);
        }
    }

    fn gaze(p: &CausalDeformParams) -> Vec2 {
        Vec2::new(
            p.head_yaw_deg + p.eye_yaw_deg,
            p.eye_pitch_deg - p.head_pitch_deg,
        )
    }

    #[test]
    fn eyes_lead_the_head_to_the_cursor_and_return_when_it_leaves() {
        let (mut her, mut p) = (Hostess::default(), CausalDeformParams::default());
        let mut cue = viewer();
        cue.stirred = true;
        for target in [Vec2::new(-34.0, -14.0), Vec2::new(38.0, 12.0)] {
            cue.cursor = Some(target);
            live(&mut her, &mut p, cue, 0.12, |_| {});
            let early = (p.eye_yaw_deg / target.x, p.head_yaw_deg / target.x);
            assert!(early.0 > early.1, "{early:?}");
            live(&mut her, &mut p, cue, 1.5, |_| {});
            assert!(gaze(&p).distance(target) < 1.0, "{} {target}", gaze(&p));
            assert!(p.head_yaw_deg.abs() > 15.0 && p.eye_yaw_deg.abs() <= 21.0);
        }
        cue.cursor = None;
        live(&mut her, &mut p, cue, 1.5, |_| {});
        assert!(gaze(&p).distance(cue.viewer) < 25.0);
    }

    #[test]
    fn every_button_gets_its_own_mood_without_jumping_between_faces() {
        let (mut her, mut p) = (Hostess::default(), CausalDeformParams::default());
        live(&mut her, &mut p, viewer(), 0.5, |_| {});
        let mut moods = Vec::new();
        for screen in BUTTONS {
            let mut cue = viewer();
            cue.hovered = Some(UiAction::Navigate(screen));
            cue.stirred = true;
            let mut last = (p.expression_preset, p.expression_intensity);
            live(&mut her, &mut p, cue, 1.2, |p| {
                let now = (p.expression_preset, p.expression_intensity);
                if now.0 == last.0 {
                    assert!((now.1 - last.1).abs() < 0.2);
                } else {
                    assert!(last.1 < 0.2 && now.1 < 0.2, "{last:?} {now:?}");
                }
                last = now;
            });
            assert!(p.expression_intensity > 0.5);
            moods.push(p.expression_preset);
        }
        for (i, mood) in moods.iter().enumerate() {
            assert!(!moods[..i].contains(mood) && *mood != Mood::Neutral);
        }
    }

    #[test]
    fn left_alone_she_moves_her_hands_and_stops_as_soon_as_she_is_noticed() {
        let (mut her, mut p) = (Hostess::default(), CausalDeformParams::default());
        let mut hands = Vec::new();
        let mut last: Option<[Reach; 2]> = None;
        let round = (HOLD + PAUSE) * Act::PASTIME.len() as f32;
        live(&mut her, &mut p, viewer(), PATIENCE[0] + round, |p| {
            for (i, now) in p.reach.iter().enumerate() {
                assert!(now.wrist.is_finite() && now.wrist.length() < 1.0);
                // No hand crosses more than a few centimetres in one frame.
                let step = last.map_or(0.0, |l| l[i].wrist.distance(now.wrist));
                assert!(step < 0.08, "{step}");
            }
            last = Some(p.reach);
            hands.push(p.reach);
        });
        let calm = stance(Act::Rest, 0.0).arms;
        for i in 0..2 {
            let far = |r: &[Reach; 2]| r[i].wrist.distance(calm[i].wrist);
            let widest = hands.iter().map(far).fold(0.0, f32::max);
            assert!(widest > 0.5, "hand {i} only moved {widest}");
        }

        // She waves, sees the cursor move and lowers the hand. The next
        // pause brings another gesture.
        let mut her = Hostess::default();
        live(&mut her, &mut p, viewer(), PATIENCE[0] + 1.5, |_| {});
        assert_eq!(her.act, Act::Wave);
        let mut noticed = viewer();
        noticed.stirred = true;
        noticed.cursor = Some(Vec2::new(-10.0, 0.0));
        live(&mut her, &mut p, noticed, 1.2, |_| {});
        assert_eq!(her.act, Act::Rest);
        assert!(p.reach[1].wrist.distance(calm[1].wrist) < 0.05);
        live(&mut her, &mut p, viewer(), PATIENCE[0] + 0.5, |_| {});
        assert_eq!(her.act, Act::Rings);
    }

    #[test]
    fn long_frames_and_reduced_motion_stay_calm() {
        let (mut her, mut p) = (Hostess::default(), CausalDeformParams::default());
        let mut cue = viewer();
        cue.hovered = Some(UiAction::Navigate(AppScreen::NewCharacter));
        for _ in 0..60 {
            her.step(5.0, &cue, &mut p);
            assert!(p.reach.iter().all(|r| r.wrist.length() < 1.0));
            assert!(gaze(&p).is_finite() && p.head_yaw_deg.abs() <= 38.0);
        }
        Hostess::calm(&cue, &mut p);
        let still = p.clone();
        Hostess::calm(&cue, &mut p);
        assert_eq!(p, still);
        assert_eq!(p.expression_preset, Mood::Happy);
        assert_eq!(p.expression_intensity, 1.0);
        cue.hovered = Some(UiAction::Navigate(AppScreen::About));
        Hostess::calm(&cue, &mut p);
        assert_eq!((p.expression_preset, p.reach), (Mood::Shy, still.reach));
    }
}
