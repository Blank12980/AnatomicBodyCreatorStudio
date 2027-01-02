use egui::{Color32, CornerRadius, Stroke, Visuals};
use studio_schema::{
    contrast_ratio_hex, hex_to_srgb_rgb, pick_accent_ink_hex, AccentConfig, StudioThemeMode,
    StudioThemePalette,
};

#[must_use]
pub fn color32_from_hex(hex: &str) -> Color32 {
    match hex_to_srgb_rgb(hex) {
        Ok([r, g, b]) => Color32::from_rgb(r, g, b),
        Err(_) => Color32::from_rgb(116, 188, 164),
    }
}

/// Applies one of the 4 studio themes (`Dark`, `Light`, `DarkHighContrast`, `LightHighContrast`)
/// paired with a customizable accent color (automatically picking WCAG-contrasting `accent_ink`).
pub fn apply_studio_theme(ctx: &egui::Context, mode: StudioThemeMode) {
    apply_studio_theme_with_accent(ctx, mode, &AccentConfig::default());
}

/// Extended theme applier supporting custom accent presets or arbitrary `#RRGGBB`.
pub fn apply_studio_theme_with_accent(
    ctx: &egui::Context,
    mode: StudioThemeMode,
    accent_cfg: &AccentConfig,
) {
    let pal = StudioThemePalette::for_mode(mode);
    let mut visuals = if pal.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };

    let accent_hex = accent_cfg.resolve_hex(mode);
    let accent_ink_hex = pick_accent_ink_hex(accent_hex);

    let panel_fill = color32_from_hex(pal.surface);
    let window_fill = color32_from_hex(pal.canvas);
    let inset = color32_from_hex(pal.inset);
    let elevated = color32_from_hex(pal.elevated);
    let border = color32_from_hex(pal.border_default);
    let border_emp = color32_from_hex(pal.border_emphasis);
    let ink = color32_from_hex(pal.ink_primary);
    let accent = color32_from_hex(accent_hex);
    let accent_ink = color32_from_hex(accent_ink_hex);
    let [ar, ag, ab] = [accent.r(), accent.g(), accent.b()];
    let accent_dim =
        Color32::from_rgba_unmultiplied(ar, ag, ab, if pal.is_light { 34 } else { 44 });

    visuals.panel_fill = panel_fill;
    visuals.window_fill = window_fill;
    visuals.extreme_bg_color = inset;
    visuals.faint_bg_color = elevated;
    visuals.override_text_color = Some(ink);
    visuals.selection.bg_fill = accent_dim;
    visuals.selection.stroke = Stroke::new(1.0, accent);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.inactive.bg_fill = elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = elevated;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, border_emp);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, accent_ink);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.bg_fill = elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, accent);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, border);
    visuals.menu_corner_radius = CornerRadius::same(7);

    let _ = contrast_ratio_hex(accent_hex, accent_ink_hex);
    ctx.set_visuals(visuals);
}
