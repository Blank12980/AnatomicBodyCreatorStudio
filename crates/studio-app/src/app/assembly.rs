//! Builds a moving character beside the picture. Skinning, sewing and hair
//! take longer than drawing, so a few threads work on the next poses while
//! the picture goes on with the last finished one.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use studio_anatomy::blender_asset::deform_sculpted_character;
use studio_anatomy::{CausalDeformParams, EvaluatedSculptedCharacter, SculptedCharacterAsset};
use studio_render::{build_sculpted_stage_mesh, StudioSceneMesh};
use studio_schema::{MeshDetailLevel, ViewStageMode};

/// Poses in progress at once.
const DEPTH: u64 = 3;
/// A faster change of poses does not look smoother.
const FASTEST: Duration = Duration::from_micros(16_600);

pub(super) struct Order {
    pub asset: Arc<SculptedCharacterAsset>,
    pub params: CausalDeformParams,
    pub detail: MeshDetailLevel,
    pub view: ViewStageMode,
    /// The figure itself has changed, not only its pose.
    pub edited: bool,
}

pub(super) struct Built {
    pub hero: EvaluatedSculptedCharacter,
    pub mesh: StudioSceneMesh,
    pub edited: bool,
    took: Duration,
}

struct Worker {
    orders: Sender<Order>,
    done: Receiver<Built>,
}

impl Worker {
    fn spawn(index: u64) -> std::io::Result<Self> {
        let (orders, inbox) = mpsc::channel::<Order>();
        let (outbox, done) = mpsc::channel();
        thread::Builder::new()
            .name(format!("studio-assembly-{index}"))
            .spawn(move || {
                for order in inbox {
                    let start = Instant::now();
                    let hero = deform_sculpted_character(&order.asset, &order.params, order.detail);
                    let mesh = build_sculpted_stage_mesh(order.view, false, &hero, None);
                    let built = Built {
                        hero,
                        mesh,
                        edited: order.edited,
                        took: start.elapsed(),
                    };
                    if outbox.send(built).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { orders, done })
    }
}

/// Workers take turns, so poses come back in the order they were sent.
#[derive(Default)]
pub(super) struct Assembly {
    workers: Vec<Worker>,
    sent: u64,
    taken: u64,
    /// Orders before this one show a pose that no longer matters.
    fresh: u64,
    /// Orders up to the last one with an edit.
    edits: u64,
    /// Average time of one pose.
    effort: Duration,
    due: Option<Instant>,
}

impl Assembly {
    /// Forgets what is in progress, for a figure that is built at once.
    /// Returns whether an edit was among it.
    pub(super) fn reset(&mut self) -> bool {
        self.fresh = self.sent;
        self.due = None;
        std::mem::take(&mut self.edits) > self.taken
    }

    /// Returns the next pose when it is ready and its time has come. Even
    /// steps matter more than speed: poses that start together also finish
    /// together and would flash by in a bunch. An error means that the
    /// threads are gone.
    pub(super) fn collect(&mut self, now: Instant) -> Result<Option<Built>, String> {
        while self.taken < self.sent {
            let stale = self.taken < self.fresh;
            if !stale && self.due.is_some_and(|due| now < due) {
                break;
            }
            let built = match self.workers[(self.taken % DEPTH) as usize].done.try_recv() {
                Ok(built) => built,
                Err(TryRecvError::Empty) => break,
                Err(e) => return Err(format!("assembly thread: {e}")),
            };
            self.taken += 1;
            self.effort = if self.effort.is_zero() {
                built.took
            } else {
                (self.effort * 7 + built.took) / 8
            };
            if stale {
                continue;
            }
            let step = FASTEST.max(self.effort / DEPTH as u32);
            // Short delays are caught up, long ones are not.
            let planned = self.due.filter(|&due| now < due + step).unwrap_or(now);
            self.due = Some(planned + step);
            return Ok(Some(built));
        }
        Ok(None)
    }

    /// Sends the figure of this moment if a thread is free, and tells whether
    /// it did.
    pub(super) fn offer(&mut self, order: impl FnOnce() -> Order) -> Result<bool, String> {
        if self.sent - self.taken >= DEPTH {
            return Ok(false);
        }
        while (self.workers.len() as u64) < DEPTH {
            let worker = Worker::spawn(self.workers.len() as u64)
                .map_err(|e| format!("assembly thread: {e}"))?;
            self.workers.push(worker);
        }
        let order = order();
        let edited = order.edited;
        self.workers[(self.sent % DEPTH) as usize]
            .orders
            .send(order)
            .map_err(|e| format!("assembly thread: {e}"))?;
        self.sent += 1;
        if edited {
            self.edits = self.sent;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn asset() -> Arc<SculptedCharacterAsset> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/male_canon.abcs");
        Arc::new(SculptedCharacterAsset::load_from_path(&path).unwrap())
    }

    fn order(asset: &Arc<SculptedCharacterAsset>, height_delta: f32) -> Order {
        Order {
            asset: Arc::clone(asset),
            params: CausalDeformParams {
                height_delta,
                ..CausalDeformParams::default()
            },
            detail: MeshDetailLevel::Draft,
            view: ViewStageMode::Single,
            edited: height_delta != 0.0,
        }
    }

    /// The pose shown at `now`, however long the threads take.
    fn shown(line: &mut Assembly, now: Instant) -> Built {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(built) = line.collect(now).unwrap() {
                return built;
            }
            assert!(Instant::now() < deadline, "no pose came back");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn poses_come_back_in_order_match_a_direct_build_and_never_pile_up() {
        let asset = asset();
        let mut line = Assembly::default();
        for i in 0..DEPTH + 4 {
            let sent = line.offer(|| order(&asset, 0.02 * i as f32)).unwrap();
            assert_eq!(sent, i < DEPTH);
        }
        assert_eq!(line.sent, DEPTH, "busy threads take no more orders");
        let mut now = Instant::now();
        for i in 0..DEPTH {
            let built = shown(&mut line, now);
            let o = order(&asset, 0.02 * i as f32);
            let hero = deform_sculpted_character(&o.asset, &o.params, o.detail);
            let mesh = build_sculpted_stage_mesh(o.view, false, &hero, None);
            assert_eq!(built.hero.causal_hashes, hero.causal_hashes);
            assert_eq!(built.mesh.indices, mesh.indices);
            assert!(built.mesh.vertices == mesh.vertices);
            assert_eq!(built.edited, i > 0);
            now += Duration::from_secs(9);
        }
        assert!(line.collect(now).unwrap().is_none());
        assert!(!line.reset(), "every edit was shown");
    }

    #[test]
    fn poses_that_are_ready_together_are_shown_at_even_steps() {
        let asset = asset();
        let mut line = Assembly::default();
        for _ in 0..DEPTH {
            line.offer(|| order(&asset, 0.0)).unwrap();
        }
        let start = Instant::now();
        shown(&mut line, start);
        let step = line.due.unwrap() - start;
        assert!(step >= FASTEST);
        // The same effort for every pose, whatever else the machine does.
        let took = line.effort;
        for worker in &mut line.workers[1..] {
            let finished = Built {
                took,
                ..worker.done.recv().unwrap()
            };
            let (outbox, done) = mpsc::channel();
            outbox.send(finished).ok().unwrap();
            worker.done = done;
        }
        let mut at = |steps: f32| {
            let now = start + step.mul_f32(steps);
            line.collect(now).unwrap().is_some()
        };
        assert!(!at(0.9) && at(1.05));
        // A little late: the next one keeps to the rhythm.
        assert!(!at(1.9) && at(2.01));
    }

    #[test]
    fn a_dragged_slider_never_holds_the_picture_up() {
        use crate::app::{StudioApp, WindowHint};
        use studio_schema::{AppScreen, StudioOverrideBundle};
        use studio_ui::{SliderId, UiAction};
        let window = WindowHint {
            x: None,
            y: None,
            width: 1024,
            height: 640,
        };
        let bundle = StudioOverrideBundle::default();
        let mut app = StudioApp::new(bundle, false, false, Some(1), None, window);
        app.apply_action(UiAction::Navigate(AppScreen::Workspace), 0.0);
        // What the picture would show after a frame.
        let frame = |app: &mut StudioApp| {
            let scene = app.next_scene(Instant::now(), false);
            app.dirty_mesh = false;
            scene.is_some()
        };
        let shows_the_last_edit = |app: &StudioApp| {
            let detail = app.overrides.render.detail_level;
            let direct = deform_sculpted_character(&app.female_asset, &app.deform, detail);
            app.hero.causal_hashes == direct.causal_hashes
                && app.causal == direct.causal_hashes
                && !app.dirty_character
        };
        frame(&mut app);
        assert!(shows_the_last_edit(&app));

        let slider = SliderId::BodyFat;
        let drag = UiAction::SetSlider(slider, -1.0, 1.0);
        app.active_slider = Some((1, 0, slider, -1.0, 1.0));
        app.apply_action(drag, 0.7);
        assert!(!frame(&mut app), "the figure is still being built");
        app.apply_action(drag, 0.8);
        let deadline = Instant::now() + Duration::from_secs(60);
        while !shows_the_last_edit(&app) {
            assert!(Instant::now() < deadline, "the last shape never came");
            frame(&mut app);
            thread::sleep(Duration::from_millis(1));
        }

        // A change of the scene leaves out what is in progress, but not the
        // edit itself.
        app.apply_action(drag, 0.3);
        assert!(!frame(&mut app) && !app.dirty_character);
        app.dirty_mesh = true;
        assert!(frame(&mut app) && shows_the_last_edit(&app));

        // A press of a button does not wait for threads.
        app.active_slider = None;
        app.apply_action(drag, 0.6);
        assert!(frame(&mut app) && shows_the_last_edit(&app));
    }

    #[test]
    fn a_rebuild_drops_the_poses_in_progress() {
        let asset = asset();
        let mut line = Assembly::default();
        line.offer(|| order(&asset, 0.0)).unwrap();
        assert!(!line.reset(), "a pose is not missed");
        line.offer(|| order(&asset, 0.1)).unwrap();
        assert!(line.reset(), "an edit is");
        line.offer(|| order(&asset, 0.2)).unwrap();
        let tall = shown(&mut line, Instant::now());
        assert!(
            tall.hero.total_height_m > 1.9,
            "{}",
            tall.hero.total_height_m
        );
        assert_eq!(line.taken, 3);
    }
}
