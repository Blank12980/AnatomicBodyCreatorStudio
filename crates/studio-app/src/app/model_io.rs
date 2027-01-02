//! Export and import of full studio model configurations (`.json`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use studio_io::{load_model_config_from_path, save_model_config_to_path, ResolvedStudioModel};
use studio_schema::{AppScreen, CharacterGender, ViewStageMode};

use super::{
    fitting, tr, LiveMotion, StudioApp, BROW_LIN_PRESETS, HAIR_LIN_PRESETS, LIP_LIN_PRESETS,
    OUTFIT_LIN_PRESETS, SKIN_LIN_PRESETS,
};

pub(super) fn match_color_preset(presets: &[[f32; 4]; 5], color: [f32; 4]) -> Option<u8> {
    presets
        .iter()
        .position(|preset| preset.iter().zip(color).all(|(a, b)| (a - b).abs() <= 1e-4))
        .map(|i| i as u8)
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model.json")
        .to_owned()
}

fn default_export_name(last_path: Option<&Path>, gender: CharacterGender) -> String {
    if let Some(name) = last_path
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
    {
        if name.to_ascii_lowercase().ends_with(".json") {
            return name.to_owned();
        }
        return format!("{name}.json");
    }
    match gender {
        CharacterGender::Female => "female_model.json".to_owned(),
        CharacterGender::Male => "male_model.json".to_owned(),
    }
}

impl StudioApp {
    /// Captures the edited character (even while the start menu borrows the stage).
    pub(crate) fn snapshot_model_config(&self, name: Option<String>) -> ResolvedStudioModel {
        let (gender, deform) = self.document();
        let default_name = match gender {
            CharacterGender::Female => "FemaleModel",
            CharacterGender::Male => "MaleModel",
        };
        ResolvedStudioModel {
            name: name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| default_name.to_owned()),
            gender,
            style: self.overrides.rig.style,
            detail_level: self.overrides.render.detail_level,
            outline_px: self.outline_px,
            light_azimuth_deg: self.light_azimuth_deg,
            soft_physics: self.soft_cfg,
            deform: deform.clone(),
        }
    }

    pub(crate) fn apply_model_config(&mut self, model: ResolvedStudioModel, source_label: &str) {
        self.leave_developer();
        self.return_to_desk();
        self.show_lore = false;
        self.motion = LiveMotion::default();
        self.fitting = fitting::Desk::default();
        self.show_xray = false;
        self.show_tension = false;
        self.peeler = 1.0;
        self.divider = 0.5;
        self.view_mode = ViewStageMode::Single;

        self.overrides.rig.gender = model.gender;
        self.overrides.rig.style = model.style;
        self.overrides.render.aa_mode = self.overrides.render.quality.default_aa(model.style);
        self.overrides.render.detail_level = model.detail_level;
        self.outline_px = model.outline_px;
        self.light_azimuth_deg = model.light_azimuth_deg;
        self.soft_cfg = model.soft_physics;

        self.skin_preset =
            match_color_preset(&SKIN_LIN_PRESETS, model.deform.skin_color_linear).unwrap_or(0);
        self.hair_preset =
            match_color_preset(&HAIR_LIN_PRESETS, model.deform.hair_color_linear).unwrap_or(0);
        self.outfit_preset =
            match_color_preset(&OUTFIT_LIN_PRESETS, model.deform.outfit_color_linear).unwrap_or(0);
        self.lip_color_preset =
            match_color_preset(&LIP_LIN_PRESETS, model.deform.face_detail.lip_color_linear)
                .unwrap_or(0);
        self.brow_color_preset = match_color_preset(
            &BROW_LIN_PRESETS,
            model.deform.face_detail.brow_color_linear,
        )
        .unwrap_or(0);

        self.deform = model.deform;
        self.deform.linea.anatomy.enabled = false;
        self.guard_fitting();
        self.reset_temporal_next = true;

        let arriving = self.screen != AppScreen::Workspace;
        self.screen = AppScreen::Workspace;
        if arriving {
            self.fly_camera_for_screen(AppScreen::Workspace, false);
        }
        self.status_line = format!(
            "{}: {source_label}",
            tr(self.language, "Загружено", "Loaded")
        );
        self.trigger_heavy_rebuild(format!(
            "{} · {source_label}",
            tr(
                self.language,
                "Загрузка модели из JSON",
                "Loading model from JSON"
            )
        ));
    }

    /// Applies a model loaded from `--model <path.json>` during synchronous startup.
    pub fn apply_startup_model(&mut self, path: PathBuf, model: ResolvedStudioModel) {
        let label = file_label(&path);
        self.last_model_dir = path.parent().map(Path::to_path_buf);
        self.last_model_path = Some(path);
        self.apply_model_config(model, &label);
        self.rebuild_sync();
        self.fly_camera_for_screen(AppScreen::Workspace, true);
    }

    pub(crate) fn export_model_config_to_path(
        &mut self,
        mut path: PathBuf,
    ) -> Result<usize, String> {
        if path.extension().is_none() {
            path.set_extension("json");
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(ToOwned::to_owned);
        let snapshot = self.snapshot_model_config(name);
        match save_model_config_to_path(&path, &snapshot) {
            Ok(bytes) => {
                let label = file_label(&path);
                self.last_model_dir = path.parent().map(Path::to_path_buf);
                self.last_model_path = Some(path);
                self.status_line = format!(
                    "{}: {label} ({:.1} KB)",
                    tr(self.language, "Сохранено", "Saved"),
                    bytes as f64 / 1024.0
                );
                Ok(bytes)
            }
            Err(err) => {
                let msg = err.to_string();
                self.status_line = format!("{}: {msg}", tr(self.language, "Ошибка", "Error"));
                Err(msg)
            }
        }
    }

    pub(crate) fn import_model_config_from_path(&mut self, path: PathBuf) -> Result<(), String> {
        match load_model_config_from_path(&path) {
            Ok(model) => {
                let label = file_label(&path);
                self.last_model_dir = path.parent().map(Path::to_path_buf);
                self.last_model_path = Some(path);
                self.apply_model_config(model, &label);
                Ok(())
            }
            Err(err) => {
                let msg = err.to_string();
                self.status_line = format!("{}: {msg}", tr(self.language, "Ошибка", "Error"));
                Err(msg)
            }
        }
    }

    fn dialogs_allowed(&self) -> bool {
        self.active_loader.is_none()
            && self.gpu.is_some()
            && !self.ipc_enabled
            && self.capture_plan.is_none()
            && self.look_sheet.is_none()
            && self.smoke_frames.is_none()
    }

    fn reset_input_after_dialog(&mut self) {
        self.last_frame_at = Instant::now();
        self.orbit_dragging = false;
        self.pan_dragging = false;
        self.active_slider = None;
        self.hovered_hit = None;
        self.modifiers = winit::keyboard::ModifiersState::empty();
    }

    pub(super) fn prompt_export_model_config(&mut self) {
        if !self.dialogs_allowed() {
            return;
        }
        let (gender, _) = self.document();
        let default_name = default_export_name(self.last_model_path.as_deref(), gender);
        let mut dialog = rfd::FileDialog::new()
            .set_title(tr(
                self.language,
                "Сохранить конфигурацию модели (.json)",
                "Save Model Configuration (.json)",
            ))
            .add_filter(
                tr(
                    self.language,
                    "Конфигурация модели JSON",
                    "Model Config JSON",
                ),
                &["json"],
            )
            .set_file_name(&default_name);
        if let Some(dir) = &self.last_model_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(gpu) = &self.gpu {
            dialog = dialog.set_parent(gpu.window.as_ref());
        }
        let selected = dialog.save_file();
        self.reset_input_after_dialog();
        if let Some(path) = selected {
            let _ = self.export_model_config_to_path(path);
        } else {
            self.status_line = tr(self.language, "Экспорт отменён", "Export cancelled").to_owned();
        }
    }

    pub(super) fn prompt_import_model_config(&mut self) {
        if !self.dialogs_allowed() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title(tr(
                self.language,
                "Загрузить конфигурацию модели (.json)",
                "Open Model Configuration (.json)",
            ))
            .add_filter(
                tr(
                    self.language,
                    "Конфигурация модели JSON",
                    "Model Config JSON",
                ),
                &["json"],
            );
        if let Some(dir) = &self.last_model_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(gpu) = &self.gpu {
            dialog = dialog.set_parent(gpu.window.as_ref());
        }
        let selected = dialog.pick_file();
        self.reset_input_after_dialog();
        if let Some(path) = selected {
            let _ = self.import_model_config_from_path(path);
        } else {
            self.status_line = tr(self.language, "Импорт отменён", "Import cancelled").to_owned();
        }
    }

    pub(super) fn handle_dropped_file(&mut self, path: PathBuf) {
        if self.active_loader.is_some() {
            self.status_line = tr(
                self.language,
                "Подождите завершения текущей операции",
                "Wait for the current operation to finish",
            )
            .to_owned();
            return;
        }
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if is_json {
            let _ = self.import_model_config_from_path(path);
        } else {
            self.import_print(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use studio_anatomy::blender_asset::couture::Scheme;
    use studio_anatomy::CausalDeformParams;
    use studio_physics::SoftTissuePhysicsConfig;
    use studio_schema::{
        AppScreen, CharacterGender, MeshDetailLevel, StudioOverrideBundle, StyleProfile,
    };
    use studio_ui::UiAction;

    use crate::app::{StudioApp, WindowHint, HAIR_LIN_PRESETS, SKIN_LIN_PRESETS};

    fn test_app() -> StudioApp {
        StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            },
        )
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("studio-app-model-io-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn export_from_settings_captures_edited_character_not_menu_heroine() {
        let dir = temp_dir("settings");
        let path = dir.join("edited_male");
        let mut app = test_app();

        app.apply_action(UiAction::Navigate(AppScreen::Workspace), 0.0);
        app.apply_action(UiAction::SelectGender(CharacterGender::Male), 0.0);
        app.deform.height_delta = 0.12;
        app.deform.skin_color_linear = SKIN_LIN_PRESETS[2];
        app.deform.hair_color_linear = HAIR_LIN_PRESETS[3];
        app.overrides.rig.style = StyleProfile::Real;
        app.overrides.render.detail_level = MeshDetailLevel::High;
        app.outline_px = 1.95;
        app.light_azimuth_deg = -75.0;
        app.soft_cfg = SoftTissuePhysicsConfig {
            enabled: false,
            stiffness: 1.4,
            damping: 0.77,
            gravity_scale: 0.8,
            jiggle_scale: 0.5,
        };
        let expected = app.deform.clone();

        // Moving to Settings puts the animated menu heroine on stage; export must still read `desk`.
        app.apply_action(UiAction::Navigate(AppScreen::Settings), 0.0);
        assert!(app.desk.is_some());
        assert_ne!(app.deform, expected);

        app.export_model_config_to_path(path).unwrap();
        let saved_path = dir.join("edited_male.json");
        assert!(saved_path.exists());

        let loaded = studio_io::load_model_config_from_path(&saved_path).unwrap();
        assert_eq!(loaded.gender, CharacterGender::Male);
        assert_eq!(loaded.style, StyleProfile::Real);
        assert_eq!(loaded.detail_level, MeshDetailLevel::High);
        assert_eq!(loaded.outline_px, 1.95);
        assert_eq!(loaded.light_azimuth_deg, -75.0);
        assert_eq!(loaded.soft_physics, app.soft_cfg);
        assert_eq!(loaded.deform.height_delta, 0.12);
        assert_eq!(loaded.deform.skin_color_linear, SKIN_LIN_PRESETS[2]);
        assert_eq!(loaded.deform.hair_color_linear, HAIR_LIN_PRESETS[3]);
        assert_eq!(loaded.deform, expected);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_from_any_screen_restores_model_and_clears_transient_modes() {
        let dir = temp_dir("import");
        let path = dir.join("lotus.json");
        let mut exporter = test_app();
        exporter.apply_action(UiAction::Illustrate(Scheme::Lotus), 0.0);
        exporter.deform.linea.anatomy.enabled = true;
        exporter.deform.linea.anatomy.influence = 0.42;
        exporter.outline_px = 0.85;
        exporter.light_azimuth_deg = 128.0;
        let expected_hashes = exporter.hero.causal_hashes;
        let expected_deform = {
            let mut d = exporter.deform.clone();
            d.linea.anatomy.enabled = false;
            d
        };
        exporter.export_model_config_to_path(path.clone()).unwrap();

        for start_screen in [
            AppScreen::Workspace,
            AppScreen::Settings,
            AppScreen::Presets,
            AppScreen::Developer,
        ] {
            let mut app = test_app();
            app.apply_action(UiAction::Navigate(start_screen), 0.0);
            if start_screen == AppScreen::Presets {
                app.apply_action(UiAction::ShowLore(true), 0.0);
            }
            app.import_model_config_from_path(path.clone()).unwrap();
            assert_eq!(app.screen, AppScreen::Workspace);
            assert!(app.desk.is_none());
            assert!(app.developer.is_none());
            assert!(!app.show_lore);
            assert!(!app.deform.linea.anatomy.enabled);
            assert_eq!(app.deform.linea.anatomy.influence, 0.42);
            assert_eq!(app.deform, expected_deform);
            assert_eq!(app.outline_px, 0.85);
            assert_eq!(app.light_azimuth_deg, 128.0);
            assert_eq!(app.hero.causal_hashes, expected_hashes);
            assert_eq!(app.causal, expected_hashes);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_import_preserves_current_character_and_drop_routes_by_extension() {
        let dir = temp_dir("drop");
        let bad_json = dir.join("broken.json");
        fs::write(&bad_json, "{not valid json").unwrap();

        let mut app = test_app();
        app.apply_action(UiAction::Navigate(AppScreen::Workspace), 0.0);
        app.deform = CausalDeformParams::mira();
        let before = app.deform.clone();
        let before_gender = app.overrides.rig.gender;

        assert!(app.import_model_config_from_path(bad_json.clone()).is_err());
        assert_eq!(app.deform, before);
        assert_eq!(app.overrides.rig.gender, before_gender);
        assert!(app.status_line.starts_with("Ошибка"));

        app.handle_dropped_file(bad_json);
        assert_eq!(app.deform, before);
        assert!(app.status_line.starts_with("Ошибка"));

        // Non-JSON drop routes to LINEA print import instead of JSON config loader.
        let image_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/wardrobe/catalog/F22.webp");
        app.handle_dropped_file(image_path);
        assert_eq!(app.deform, before);
        assert!(
            app.status_line.contains("LINEA") || app.status_line.contains("текстур"),
            "unexpected status: {}",
            app.status_line
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
