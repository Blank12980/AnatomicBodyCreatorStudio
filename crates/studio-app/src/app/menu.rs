//! The character shown behind the start menu.

use studio_anatomy::blender_asset::couture::Scheme;
use studio_anatomy::CausalDeformParams;
use studio_math::{Vec2, Vec3};
use studio_schema::{AppScreen, CharacterGender, ViewStageMode};

use super::hostess::{Act, Cue, Hostess};

use super::{LiveMotion, StudioApp};

/// Yaw, pitch, distance and target that hold the panel and the character.
pub(crate) const CAMERA: (f32, f32, f32, Vec3) = (0.18, 0.05, 2.80, Vec3::new(-0.42, 1.015, 0.0));

/// The edited character, put aside while the menu has the stage.
pub(crate) struct Desk {
    gender: CharacterGender,
    pub(crate) deform: CausalDeformParams,
    motion: LiveMotion,
    pub(crate) view: ViewStageMode,
    peeler: f32,
}

/// Screens that open from the start menu and share its stage.
pub(super) const fn is_menu(screen: AppScreen) -> bool {
    matches!(
        screen,
        AppScreen::StartMenu | AppScreen::Settings | AppScreen::Presets | AppScreen::About
    )
}

/// The menu character as «Continue» opens it.
fn heroine() -> CausalDeformParams {
    CausalDeformParams::illustrated(Scheme::Peony)
}

/// The same character greeting the user.
fn greeting() -> CausalDeformParams {
    let mut p = heroine();
    Hostess::portrait(Act::Rest, Vec2::new(CAMERA.0.to_degrees(), -4.0), &mut p);
    p
}

/// What a fresh start shows, and what waits behind it.
pub(crate) fn opening() -> (CausalDeformParams, Desk) {
    let desk = Desk {
        gender: CharacterGender::Female,
        deform: heroine(),
        motion: LiveMotion::default(),
        view: ViewStageMode::Single,
        peeler: 1.0,
    };
    (greeting(), desk)
}

impl StudioApp {
    /// Hands the stage over between the editor and the menu.
    pub(super) fn recast(&mut self, from: AppScreen, to: AppScreen) {
        match (is_menu(from), is_menu(to)) {
            (false, true) if self.desk.is_none() => {
                self.desk = Some(Desk {
                    gender: std::mem::replace(
                        &mut self.overrides.rig.gender,
                        CharacterGender::Female,
                    ),
                    deform: std::mem::replace(&mut self.deform, greeting()),
                    motion: std::mem::take(&mut self.motion),
                    view: std::mem::take(&mut self.view_mode),
                    peeler: std::mem::replace(&mut self.peeler, 1.0),
                });
                self.hostess = Hostess::default();
                self.dirty_character = true;
            }
            (true, false) => self.return_to_desk(),
            _ => {}
        }
    }

    /// Puts the edited character back on stage.
    pub(super) fn return_to_desk(&mut self) {
        if let Some(desk) = self.desk.take() {
            self.overrides.rig.gender = desk.gender;
            self.deform = desk.deform;
            self.motion = desk.motion;
            self.view_mode = desk.view;
            self.peeler = desk.peeler;
            self.dirty_character = true;
        }
    }

    /// Lets the menu character react to what happened since the last frame.
    pub(super) fn enliven(&mut self, dt: f32) {
        if self.desk.is_none() || !is_menu(self.screen) {
            return;
        }
        let cue = self.cue();
        self.cursor_stirred = false;
        if self.overrides.reduced_motion {
            let before = self.deform.clone();
            Hostess::calm(&cue, &mut self.deform);
            self.dirty_character |= self.deform != before;
        } else {
            self.hostess.step(dt, &cue, &mut self.deform);
        }
    }

    /// Holds one gesture for a still picture.
    pub(super) fn pose_heroine(&mut self, act: Act) {
        self.deform = heroine();
        Hostess::portrait(act, self.cue().viewer, &mut self.deform);
        self.dirty_character = true;
    }

    fn cue(&self) -> Cue {
        // She faces the front of the stage.
        let eyes = Vec3::new(0.0, self.hero.eye_world_y, 0.09);
        let toward = |at: Vec3| {
            let d = at - eyes;
            let yaw = d.x.atan2(d.z);
            let pitch = d.y.atan2(d.x.hypot(d.z));
            Vec2::new(yaw, pitch).map(f32::to_degrees)
        };
        let viewer = self.camera.eye_position();
        let [w, h] = self.stage_size();
        let [x, y] = self.cursor_px;
        let inside = self.cursor_inside && (0.0..w).contains(&x) && (0.0..h).contains(&y);
        let cursor = inside.then(|| {
            // The cursor floats a step in front of her, not on the glass.
            let (origin, ray) = self.cursor_ray(w, h);
            toward(origin + ray * (viewer.distance(eyes) - 0.9).max(0.3))
        });
        let hovered = self.hovered_hit.and_then(|(panel, hit)| {
            let panel = self.panels.iter().find(|p| p.id == panel)?;
            panel.hits.get(hit).map(|h| h.action)
        });
        Cue {
            viewer: toward(viewer),
            cursor,
            hovered,
            stirred: self.cursor_stirred,
        }
    }

    fn stage_size(&self) -> [f32; 2] {
        self.gpu.as_ref().map_or(
            [
                self.window_hint.width as f32,
                self.window_hint.height as f32,
            ],
            |gpu| [gpu.session.width as f32, gpu.session.height as f32],
        )
    }

    /// The character being edited, on stage or not.
    pub(super) fn document(&self) -> (CharacterGender, &CausalDeformParams) {
        self.desk
            .as_ref()
            .map_or((self.overrides.rig.gender, &self.deform), |desk| {
                (desk.gender, &desk.deform)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::WindowHint;
    use super::*;
    use studio_schema::StudioOverrideBundle;
    use studio_ui::UiAction;

    fn start(automated: bool) -> StudioApp {
        let hint = WindowHint {
            x: None,
            y: None,
            width: 1024,
            height: 640,
        };
        let bundle = StudioOverrideBundle::default();
        StudioApp::new(bundle, automated, false, Some(1), None, hint)
    }

    fn go(app: &mut StudioApp, screen: AppScreen) {
        app.apply_action(UiAction::Navigate(screen), 0.0);
    }

    #[test]
    fn lore_does_not_change_the_character_or_the_preview() {
        let mut app = start(false);
        go(&mut app, AppScreen::Presets);
        let before = app.document().1.clone();
        let preview = app.deform.clone();
        for show in [true, false, true] {
            app.apply_action(UiAction::ShowLore(show), 0.);
            assert_eq!(app.ui_snapshot(0.).show_lore, show);
            assert_eq!(app.document().1, &before);
            assert_eq!(app.deform, preview);
        }
        go(&mut app, AppScreen::StartMenu);
        go(&mut app, AppScreen::Presets);
        assert!(!app.ui_snapshot(0.).show_lore);
    }

    #[test]
    fn a_fresh_menu_greets_with_the_heroine_and_continue_opens_her_for_editing() {
        let mut app = start(false);
        assert_eq!(app.screen, AppScreen::StartMenu);
        assert_eq!(app.deform, greeting());
        assert!(app.deform.needs_atlas() && app.deform.design.drawn);
        for page in [AppScreen::Settings, AppScreen::Presets, AppScreen::About] {
            go(&mut app, page);
            assert_eq!(app.deform, greeting());
        }
        go(&mut app, AppScreen::StartMenu);
        go(&mut app, AppScreen::Workspace);
        assert_eq!(app.deform, heroine());
        assert!(app.dirty_character && app.desk.is_none());

        // The testbench opens straight on the base model it asked for.
        let bench = start(true);
        assert_eq!(bench.screen, AppScreen::Workspace);
        assert!(bench.deform.design.adult && !bench.deform.painted_cut());
        assert!(bench.desk.is_none());
    }

    #[test]
    fn the_edited_character_waits_behind_the_menu() {
        let mut app = start(false);
        go(&mut app, AppScreen::NewCharacter);
        app.apply_action(UiAction::SelectGender(CharacterGender::Male), 0.0);
        app.deform.height_delta = 0.07;
        app.view_mode = ViewStageMode::Triad;
        app.peeler = 0.4;
        let edited = app.deform.clone();
        let returned = |app: &StudioApp| {
            assert_eq!(app.deform, edited);
            assert_eq!(app.overrides.rig.gender, CharacterGender::Male);
            assert_eq!((app.view_mode, app.peeler), (ViewStageMode::Triad, 0.4));
        };

        go(&mut app, AppScreen::StartMenu);
        assert_eq!(app.deform, greeting());
        assert_eq!(app.overrides.rig.gender, CharacterGender::Female);
        assert_eq!((app.view_mode, app.peeler), (ViewStageMode::Single, 1.0));
        // Exports from the settings page still mean the edited character.
        go(&mut app, AppScreen::Settings);
        assert_eq!(app.document(), (CharacterGender::Male, &edited));
        go(&mut app, AppScreen::Workspace);
        returned(&app);

        // The lab opens from the menu and gives the stage back to it.
        go(&mut app, AppScreen::StartMenu);
        go(&mut app, AppScreen::Developer);
        app.apply_action(UiAction::LeaveScene, 0.0);
        assert_eq!(app.screen, AppScreen::StartMenu);
        assert_eq!(app.deform, greeting());
        go(&mut app, AppScreen::NewCharacter);
        go(&mut app, AppScreen::StartMenu);
        go(&mut app, AppScreen::Workspace);
        returned(&app);
    }

    #[test]
    fn choices_made_in_the_menu_reach_the_edited_character() {
        let mut app = start(false);
        go(&mut app, AppScreen::Workspace);
        go(&mut app, AppScreen::Settings);
        app.apply_action(UiAction::SetViewMode(ViewStageMode::Triad), 0.0);
        go(&mut app, AppScreen::Workspace);
        assert_eq!(app.view_mode, ViewStageMode::Triad);

        go(&mut app, AppScreen::Presets);
        app.apply_action(UiAction::ApplyPreset("female_astra"), 0.0);
        assert_eq!(app.screen, AppScreen::Workspace);
        assert_eq!(app.deform, CausalDeformParams::astra());
        go(&mut app, AppScreen::Presets);
        app.apply_action(UiAction::Illustrate(Scheme::Maple), 0.0);
        assert_eq!(app.deform, CausalDeformParams::illustrated(Scheme::Maple));
        assert!(app.desk.is_none());

        go(&mut app, AppScreen::Settings);
        app.apply_action(UiAction::SelectGender(CharacterGender::Male), 0.0);
        let chosen = app.deform.clone();
        go(&mut app, AppScreen::Workspace);
        assert_eq!(app.deform, chosen);
        assert_eq!(app.overrides.rig.gender, CharacterGender::Male);
    }

    #[test]
    fn the_heroine_sees_the_cursor_only_inside_the_window() {
        let mut app = start(false);
        app.camera.update(0.0);
        assert!(app.cue().cursor.is_none());
        app.cursor_inside = true;
        let look = |app: &mut StudioApp, x: f32, y: f32| {
            app.cursor_px = [x, y];
            app.cue().cursor
        };
        let [left, right, high, low] =
            [(10.0, 320.0), (1010.0, 320.0), (640.0, 5.0), (640.0, 630.0)]
                .map(|(x, y)| look(&mut app, x, y).unwrap());
        // Her right hand is on the left of the window, next to the panel.
        assert!(left.x < -20.0 && right.x > 10.0, "{left} {right}");
        assert!(high.y > low.y + 20.0, "{high} {low}");
        assert!(look(&mut app, 1300.0, 320.0).is_none());

        // The idle menu moves, the edited character does not notice.
        let waiting = app.document().1.clone();
        let before = app.deform.clone();
        app.enliven(1.0 / 60.0);
        assert_ne!(app.deform, before);
        assert_eq!(app.document().1, &waiting);
        go(&mut app, AppScreen::Workspace);
        assert_eq!(app.deform, waiting);
        app.enliven(1.0 / 60.0);
        assert_eq!(app.deform, waiting);
        assert!(app.deform.reach.iter().all(|r| r.weight == 0.0));
    }

    #[test]
    fn panels_describe_the_edited_character_and_not_the_moving_heroine() {
        let mut app = start(false);
        let set_up = app.causal;
        app.pose_heroine(Act::Cheer);
        app.rebuild_sync();
        assert_ne!(app.hero.causal_hashes, set_up);
        assert_eq!(app.causal, set_up);

        go(&mut app, AppScreen::Workspace);
        app.rebuild_sync();
        assert_eq!(app.causal, set_up);
        app.deform.height_delta = 0.1;
        app.rebuild_sync();
        assert_ne!(app.causal, set_up);
    }
}
