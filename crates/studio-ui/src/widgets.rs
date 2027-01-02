use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke};
use studio_math::TelemetrySnapshot;
use studio_rhi::AdapterInfoSummary;
use studio_schema::{CameraPresetId, StudioThemeMode, StudioThemePalette, UxStage};

use crate::theme::color32_from_hex;

/// Translucent floating spatial card frame used across the 3D Start Menu, Settings, and Workspace HUD.
pub fn spatial_card_frame(theme: StudioThemeMode, accent: Color32, active: bool) -> Frame {
    let pal = StudioThemePalette::for_mode(theme);
    let surf = color32_from_hex(pal.surface);
    let alpha = if pal.is_high_contrast { 244 } else { 228 };
    let border = if active {
        accent
    } else {
        color32_from_hex(pal.border_default)
    };
    Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(
            surf.r(),
            surf.g(),
            surf.b(),
            alpha,
        ))
        .stroke(Stroke::new(if active { 1.4 } else { 1.0 }, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 12))
}

/// 5-stage progress rail (`1 Чертёж · 2 Скелет · 3 Мышцы · 4 Кожа · 5 Образ`).
pub fn stage_rail_widget(ui: &mut egui::Ui, active: UxStage) -> Option<UxStage> {
    let mut picked = None;
    ui.horizontal(|ui| {
        for stage in UxStage::ALL {
            if ui
                .selectable_label(active == stage, stage.label_ru())
                .clicked()
            {
                picked = Some(stage);
            }
        }
    });
    picked
}

/// State bundle for [`caliper_peeler_rail`].
#[derive(Clone, Copy, Debug)]
pub struct CaliperRailState {
    pub stage: UxStage,
    pub head_ratio: f32,
    pub height_m: f32,
    pub max_vol_delta_pct: f32,
    pub rom_ok: bool,
    pub theme: StudioThemeMode,
    pub accent: Color32,
}

/// Pinned right-edge **Anatomical Caliper & Layer Peeler Rail**.
pub fn caliper_peeler_rail(ui: &mut egui::Ui, peeler: &mut f32, state: &CaliperRailState) {
    let pal = StudioThemePalette::for_mode(state.theme);
    let accent = state.accent;
    ui.vertical_centered(|ui| {
        ui.add_space(6.0);
        if state.stage == UxStage::Drafting1 {
            ui.label(RichText::new("ШКАЛА\nГОЛОВ").strong().small());
            ui.label(
                RichText::new(format!("{:.1} H", state.head_ratio))
                    .monospace()
                    .color(accent),
            );
            ui.add_space(12.0);
            let n = state.head_ratio.round() as u32;
            for i in 1..=n {
                ui.label(RichText::new(format!("— {i}H")).monospace().small().weak());
            }
            ui.add_space(12.0);
            ui.label(
                RichText::new(format!("{:.0} см", state.height_m * 100.0))
                    .monospace()
                    .small(),
            );
        } else {
            ui.label(RichText::new("LAYER\nPEELER").strong().small());
            ui.label(
                RichText::new(format!("{:.0}%", *peeler * 100.0))
                    .monospace()
                    .strong()
                    .color(accent),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Slider::new(peeler, 0.0..=1.0)
                    .vertical()
                    .show_value(false),
            );
            ui.add_space(6.0);
            for (lbl, t) in [
                ("Образ", 1.0_f32),
                ("Кожа", 0.75),
                ("Мышцы", 0.5),
                ("Скелет", 0.0),
            ] {
                let active = (*peeler - t).abs() <= 0.14;
                let text = RichText::new(lbl).small().monospace();
                ui.label(if active {
                    text.color(accent).strong()
                } else {
                    text.weak()
                });
            }
            ui.separator();
            ui.label(
                RichText::new(format!("ΔV {:.2}%", state.max_vol_delta_pct))
                    .monospace()
                    .small(),
            );
            let rom_col = if state.rom_ok {
                color32_from_hex(pal.pass)
            } else {
                color32_from_hex(pal.tension)
            };
            ui.label(
                RichText::new(if state.rom_ok { "ROM OK" } else { "ROM !" })
                    .monospace()
                    .small()
                    .color(rom_col),
            );
        }
    });
}

/// Non-modal inline status/error banner (full 1px subtle border, never a thick left-only bar).
pub fn inline_banner(
    ui: &mut egui::Ui,
    message: &str,
    is_error: bool,
    theme: StudioThemeMode,
    action_label: &str,
) -> bool {
    let pal = StudioThemePalette::for_mode(theme);
    let border_col = if is_error {
        color32_from_hex(pal.tension)
    } else {
        color32_from_hex(pal.caution)
    };
    let fill = Color32::from_rgba_unmultiplied(border_col.r(), border_col.g(), border_col.b(), 32);
    let mut clicked = false;
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, border_col))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(message).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(action_label).clicked() {
                        clicked = true;
                    }
                });
            });
        });
    clicked
}

/// Compact studio telemetry pill showing FPS, frameMs, 1% low FPS, and active GPU backend.
pub fn perf_hud_widget(ui: &mut egui::Ui, snap: &TelemetrySnapshot, adapter: &AdapterInfoSummary) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{} FPS · {:.1} ms · 1% low {}",
                snap.fps, snap.frame_ms, snap.low_1_fps
            ))
            .monospace()
            .small(),
        );
        ui.separator();
        ui.label(
            RichText::new(format!("{} ({})", adapter.backend.label(), adapter.name))
                .weak()
                .small(),
        );
    });
}

/// Camera preset selector bar matching `selectCameraByIndex` (`1`..`6`).
pub fn camera_preset_bar(ui: &mut egui::Ui, active: CameraPresetId) -> Option<CameraPresetId> {
    let mut selected = None;
    ui.horizontal(|ui| {
        for preset in CameraPresetId::ALL {
            if ui
                .selectable_label(active == preset, preset.label())
                .clicked()
            {
                selected = Some(preset);
            }
        }
    });
    selected
}
