pub mod canvas;
pub mod diegetic;
pub mod drafting;
pub mod loader;
pub mod theme;
pub mod widgets;

use std::fs;
use std::path::Path;
use std::sync::Arc;

pub use canvas::{Canvas2D, CanvasFont, StudioFontSet};
pub use diegetic::{
    build_diegetic_ui, compute_diegetic_fingerprints, ray_intersect_panel, DiegeticSceneFrame,
    DiegeticSnapshot, HitRegion, InteractivePanel, SliderId, UiAction, DIRTY_ALL, DIRTY_LEFT,
    DIRTY_MAIN, DIRTY_RIGHT, DIRTY_TOP,
};
pub use drafting::{drafting_board_overlay, DraftingInteraction};
use egui::{FontData, FontDefinitions, FontFamily};
pub use loader::{
    build_atelier_loader_overlay, build_hourglass_loader_overlay, build_startup_loader_overlay,
    evaluate_hourglass_phase, hourglass_loader_overlay, paint_hourglass, startup_loader_clear_srgb,
    BootStageItem, BootStageStatus, HourglassFrameState, LoaderTextureCache, LoaderThemeStyle,
    StartupLoaderCache, StartupLoaderSnapshot, TEX_INAPP_LOADER_CARD, TEX_LOADER_EMBLEM,
    TEX_STARTUP_LOADER_CARD,
};
pub use theme::{apply_studio_theme, apply_studio_theme_with_accent, color32_from_hex};
pub use widgets::{
    caliper_peeler_rail, camera_preset_bar, inline_banner, perf_hud_widget, spatial_card_frame,
    stage_rail_widget, CaliperRailState,
};

/// Loads Windows system fonts (`Segoe UI` / `Consolas`) so Cyrillic and symbols render cleanly.
pub fn configure_studio_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let proportional_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for candidate in proportional_candidates {
        let p = Path::new(candidate);
        if let Ok(bytes) = fs::read(p) {
            fonts.font_data.insert(
                "studio_sans".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
                list.insert(0, "studio_sans".to_owned());
            }
            break;
        }
    }

    let mono_candidates = [
        r"C:\Windows\Fonts\consola.ttf",
        r"C:\Windows\Fonts\cour.ttf",
    ];
    for candidate in mono_candidates {
        let p = Path::new(candidate);
        if let Ok(bytes) = fs::read(p) {
            fonts.font_data.insert(
                "studio_mono".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
                list.insert(0, "studio_mono".to_owned());
            }
            break;
        }
    }

    ctx.set_fonts(fonts);
}
