use studio_anatomy::{CausalDeformParams, SoftTissueFrameOffsets};
use studio_physics::SoftTissuePhysicsConfig;
use studio_render::OrbitCamera;
use studio_schema::{
    AppScreen, BustPreset, CharacterGender, MeshDetailLevel, PhysicsMotionMode,
    StudioOverrideBundle, StyleProfile, ViewStageMode,
};

use super::{LiveMotion, StudioApp, HAIR_LIN_PRESETS, SKIN_LIN_PRESETS};

/// The lab owns a temporary character. Keep the editor and the solver's
/// velocity history together so returning cannot inject an impulse.
pub(super) struct Session {
    screen: AppScreen,
    overrides: StudioOverrideBundle,
    camera: OrbitCamera,
    deform: CausalDeformParams,
    config: SoftTissuePhysicsConfig,
    motion: LiveMotion,
    view: ViewStageMode,
    peeler: f32,
    xray: bool,
    tension: bool,
    pub(super) offsets: SoftTissueFrameOffsets,
    // Advance the two off-screen solvers as well. No extra skinning or GPU
    // uploads are needed, and switching preserves contact and impulse history.
    other_models: [(CausalDeformParams, LiveMotion); 2],
}

fn lab_model(preset: BustPreset) -> CausalDeformParams {
    let mut model = CausalDeformParams {
        outfit_style: CausalDeformParams::BLACK_UNDERWEAR,
        hair_style: 3,
        skin_color_linear: SKIN_LIN_PRESETS[0],
        hair_color_linear: HAIR_LIN_PRESETS[0],
        ..Default::default()
    };
    model.set_bust(preset);
    model
}

impl StudioApp {
    pub fn start_developer(&mut self) {
        self.open_motion_capture(true);
    }

    pub(super) fn open_motion_capture(&mut self, developer_only: bool) {
        self.enter_developer();
        if let Some(plan) = &mut self.capture_plan {
            plan.step = 15;
            plan.developer_only = developer_only;
            self.freeze_developer_frame(44);
        }
    }

    pub(super) fn freeze_developer_frame(&mut self, frames: usize) {
        self.physics_frozen_for_shot = true;
        self.motion.paused = true;
        for _ in 0..frames {
            self.advance_motion(1.0 / 60.0);
        }
        self.rebuild_sync();
    }

    pub(super) fn enter_developer(&mut self) {
        if self.developer.is_some() || self.active_loader.is_some() {
            return;
        }
        self.developer = Some(Session {
            screen: self.screen,
            overrides: self.overrides.clone(),
            camera: self.camera.clone(),
            deform: std::mem::take(&mut self.deform),
            config: std::mem::take(&mut self.soft_cfg),
            motion: std::mem::take(&mut self.motion),
            view: self.view_mode,
            peeler: self.peeler,
            xray: self.show_xray,
            tension: self.show_tension,
            offsets: SoftTissueFrameOffsets::default(),
            other_models: [BustPreset::Minimal, BustPreset::Small]
                .map(|preset| (lab_model(preset), LiveMotion::default())),
        });
        self.screen = AppScreen::Developer;
        self.view_mode = ViewStageMode::Single;
        self.peeler = 1.0;
        self.show_xray = false;
        self.show_tension = false;
        self.overrides.rig.gender = CharacterGender::Female;
        self.overrides.rig.style = StyleProfile::Anime;
        self.overrides.render.aa_mode = self
            .overrides
            .render
            .quality
            .default_aa(StyleProfile::Anime);
        self.overrides.render.detail_level = MeshDetailLevel::Standard;
        self.deform = lab_model(BustPreset::Large);
        self.hovered_hit = None;
        self.uploaded = super::UploadedTopology::default();
        self.motion.paused = self.overrides.reduced_motion;
        self.restart_scene(PhysicsMotionMode::Bounce);
        self.fly_camera_for_screen(self.screen, true);
    }

    pub(super) fn leave_developer(&mut self) {
        if let Some(saved) = self.developer.take() {
            self.screen = saved.screen;
            self.overrides = saved.overrides;
            self.camera = saved.camera;
            self.deform = saved.deform;
            self.soft_cfg = saved.config;
            self.motion = saved.motion;
            self.view_mode = saved.view;
            self.peeler = saved.peeler;
            self.show_xray = saved.xray;
            self.show_tension = saved.tension;
            self.hovered_hit = None;
            self.active_slider = None;
            self.uploaded = super::UploadedTopology::default();
            self.reset_temporal_next = true;
            self.dirty_character = true;
        }
    }

    pub(super) fn choose_hair(&mut self, style: u8) {
        if self.deform.hair_style == style {
            return;
        }
        let change = |p: &mut CausalDeformParams, motion: &mut LiveMotion| {
            p.hair_style = style;
            p.hair_offsets.clear();
            motion.hair.clear();
        };
        change(&mut self.deform, &mut self.motion);
        if let Some(session) = &mut self.developer {
            for (p, motion) in &mut session.other_models {
                change(p, motion);
            }
        }
        self.dirty_character = true;
        self.reset_temporal_next = true;
    }

    pub(super) fn choose_bust(&mut self, preset: BustPreset) {
        if let Some(session) = &mut self.developer {
            if let Some((other, motion)) = session
                .other_models
                .iter_mut()
                .find(|(p, _)| p.bust_preset() == Some(preset))
            {
                self.deform.soft_offsets = session.offsets;
                self.motion.hair.sample(&mut self.deform.hair_offsets);
                std::mem::swap(&mut self.deform, other);
                session.offsets = self.deform.soft_offsets;
                self.deform.soft_offsets = if self.soft_cfg.enabled {
                    session.offsets
                } else {
                    self.deform.hair_offsets.clear();
                    Default::default()
                };
                motion.paused = self.motion.paused;
                motion.slow = self.motion.slow;
                std::mem::swap(motion, &mut self.motion);
            }
        } else {
            self.deform.set_bust(preset);
        }
        self.reset_temporal_next = true;
        self.dirty_character = true;
    }

    pub(super) fn impulse(&mut self) {
        self.motion.test_impulse();
        if let Some(session) = &mut self.developer {
            for (_, motion) in &mut session.other_models {
                motion.test_impulse();
            }
            self.motion.paused = false;
        }
    }

    pub(super) fn restart_scene(&mut self, mode: PhysicsMotionMode) {
        if let Some(session) = &mut self.developer {
            session.offsets = SoftTissueFrameOffsets::default();
            for (p, motion) in &mut session.other_models {
                *motion = LiveMotion::default();
                motion.select(mode);
                p.soft_offsets = SoftTissueFrameOffsets::default();
            }
        }
        let old = std::mem::take(&mut self.motion);
        self.motion.select(mode);
        self.motion.slow = old.slow;
        self.motion.paused = old.paused;
        self.advance_motion(1.0 / 240.0);
        self.reset_temporal_next = true;
        self.dirty_character = true;
    }

    pub(super) fn advance_motion(&mut self, dt: f32) -> bool {
        let asset = self.active_asset();
        let mut cfg = self.soft_cfg;
        // In the lab keep an unbroken simulated reference so that A/B
        // comparison also works on the exact same paused frame.
        if let Some(session) = &mut self.developer {
            cfg.enabled = true;
            for (p, motion) in &mut session.other_models {
                motion.advance(dt, &asset, p, &cfg);
            }
            self.deform.soft_offsets = session.offsets;
        }
        self.motion.hasty = self.active_slider.is_some();
        let changed = self.motion.advance(dt, &asset, &mut self.deform, &cfg);
        if let Some(session) = &mut self.developer {
            session.offsets = self.deform.soft_offsets;
            if !self.soft_cfg.enabled {
                self.deform.hair_offsets.clear();
                self.deform.soft_offsets = SoftTissueFrameOffsets::default();
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::WindowHint;
    use studio_ui::UiAction;

    #[test]
    fn full_capture_keeps_the_mira_views_after_motion_scenes() {
        let hint = WindowHint {
            x: None,
            y: None,
            width: 1024,
            height: 640,
        };
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            None,
            Some(std::path::PathBuf::new()),
            hint,
        );
        app.open_motion_capture(false);
        let plan = app.capture_plan.as_ref().unwrap();
        assert_eq!(plan.step, 15);
        assert!(!plan.developer_only);
        app.leave_developer();
        app.start_developer();
        let plan = app.capture_plan.as_ref().unwrap();
        assert_eq!(plan.step, 15);
        assert!(plan.developer_only);
    }

    #[test]
    fn scene_switches_preserve_phase_and_restore_the_editor() {
        let hint = WindowHint {
            x: None,
            y: None,
            width: 1024,
            height: 640,
        };
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            None,
            None,
            hint,
        );
        app.overrides.rig.gender = CharacterGender::Male;
        app.overrides.rig.style = StyleProfile::Real;
        app.overrides.reduced_motion = true;
        app.deform.height_delta = -0.1;
        app.view_mode = ViewStageMode::Triad;
        app.peeler = 0.45;
        app.soft_cfg.damping = 0.92;
        app.motion.select(PhysicsMotionMode::SpinTurn);
        let before = app.deform.clone();
        let camera = app.camera.eye_position();
        app.apply_action(UiAction::Navigate(AppScreen::Developer), 0.0);
        assert_eq!(app.screen, AppScreen::Developer);
        assert_eq!(app.overrides.rig.style, StyleProfile::Anime);
        assert_eq!(app.deform.outfit_style, CausalDeformParams::BLACK_UNDERWEAR);
        assert!(app.motion.paused);
        assert_eq!(app.motion.mode, PhysicsMotionMode::Bounce);
        assert_eq!(app.deform.hair_style, 3);
        app.apply_action(UiAction::SetHairStyle(2), 0.0);
        assert_eq!(app.deform.hair_style, 2);
        assert!(app.deform.hair_offsets.is_empty());
        app.apply_action(UiAction::SetHairStyle(3), 0.0);
        app.apply_action(UiAction::SetPhysicsMotion(PhysicsMotionMode::Run), 0.0);
        app.apply_action(UiAction::SlowScene, 0.0);
        for _ in 0..39 {
            app.apply_action(UiAction::StepScene, 0.0);
        }
        let large = app.deform.clone();
        assert!(large
            .hair_offsets
            .iter()
            .any(|chain| chain[6].length() > 0.001));
        assert_ne!(large.action.thigh[0], large.action.thigh[1]);
        assert_ne!(large.soft_offsets, SoftTissueFrameOffsets::default());
        app.apply_action(UiAction::ToggleSoftPhysics, 0.0);
        assert!(app.deform.hair_offsets.is_empty());
        assert_eq!(app.deform.soft_offsets, SoftTissueFrameOffsets::default());
        app.apply_action(UiAction::SetBust(BustPreset::Minimal), 0.0);
        assert!(app.deform.hair_offsets.is_empty());
        assert_eq!(app.deform.hair_style, 3);
        assert_eq!(app.deform.outfit_style, CausalDeformParams::BLACK_UNDERWEAR);
        assert_eq!(app.deform.action, large.action);
        assert_eq!(app.deform.soft_offsets, SoftTissueFrameOffsets::default());
        app.apply_action(UiAction::ToggleSoftPhysics, 0.0);
        assert!(!app.deform.hair_offsets.is_empty());
        assert!(app.deform.soft_offsets.breast_l.disp_m.length() < 0.003);
        app.apply_action(UiAction::SetBust(BustPreset::Large), 0.0);
        assert_eq!(app.deform, large);
        assert!(app.motion.paused && app.motion.slow);
        app.apply_action(UiAction::RestartScene, 0.0);
        for _ in 0..39 {
            app.apply_action(UiAction::StepScene, 0.0);
        }
        assert_eq!(app.deform, large);
        app.apply_action(UiAction::TriggerPhysicsImpulse, 0.0);
        assert!(!app.motion.paused);
        app.apply_action(UiAction::LeaveScene, 0.0);
        assert_eq!(app.screen, AppScreen::StartMenu);
        assert_eq!(app.camera.eye_position(), camera);
        assert_eq!(app.overrides.rig.gender, CharacterGender::Male);
        assert_eq!(app.overrides.rig.style, StyleProfile::Real);
        assert_eq!(app.deform, before);
        assert_eq!(app.motion.mode, PhysicsMotionMode::SpinTurn);
        assert_eq!(app.view_mode, ViewStageMode::Triad);
        assert_eq!(app.peeler, 0.45);
        assert_eq!(app.soft_cfg.damping, 0.92);
    }
}
