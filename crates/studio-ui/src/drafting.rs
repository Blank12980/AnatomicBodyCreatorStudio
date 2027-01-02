use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use studio_anatomy::HorizontalSliceContour;
use studio_rig::ParamGraph;
use studio_schema::{DraftingSliceLevel, StudioThemeMode, StudioThemePalette};

use crate::theme::color32_from_hex;

/// Actions returned by direct manipulation handles on the Stage 1 drafting board.
#[derive(Clone, Debug, Default)]
pub struct DraftingInteraction {
    pub shoulder_width_delta_m: f32,
    pub selected_slice: Option<DraftingSliceLevel>,
}

/// Renders crisp pencil-style drafting frame, horizontal proportion datum ticks (`Макушка .. Пол`),
/// `45°` architectural dimension ticks, Smart Top View hatched cross-section, corner stamp
/// (`ЛИСТ 01 · М 1:10`), and draggable shoulder-width handles over the 4 DX12 ortho viewports.
pub fn drafting_board_overlay(
    ui: &mut egui::Ui,
    rect: Rect,
    theme: StudioThemeMode,
    accent: Color32,
    params: &ParamGraph,
    slice: &HorizontalSliceContour,
    show_construction: bool,
) -> DraftingInteraction {
    let mut out = DraftingInteraction::default();
    let pal = StudioThemePalette::for_mode(theme);
    let rule = color32_from_hex(pal.border_default);
    let rule_strong = color32_from_hex(pal.border_emphasis);
    let ink1 = color32_from_hex(pal.ink_primary);
    let ink2 = color32_from_hex(pal.ink_secondary);
    let ink3 = color32_from_hex(pal.ink_tertiary);
    let surface = color32_from_hex(pal.surface);
    let pencil_2h = Color32::from_rgba_unmultiplied(ink2.r(), ink2.g(), ink2.b(), 88);

    let painter = ui.painter().with_clip_rect(rect);
    let center = rect.center();

    // Outer double hand-ruled drafting margin + L-brackets.
    let inner = rect.shrink(6.0);
    painter.rect_stroke(
        inner,
        4.0,
        Stroke::new(1.0, rule_strong),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        inner.shrink(3.0),
        2.0,
        Stroke::new(0.7, pencil_2h),
        egui::StrokeKind::Inside,
    );

    // 2x2 Quadrant dividers.
    painter.line_segment(
        [
            Pos2::new(center.x, inner.top()),
            Pos2::new(center.x, inner.bottom()),
        ],
        Stroke::new(0.8, rule),
    );
    painter.line_segment(
        [
            Pos2::new(inner.left(), center.y),
            Pos2::new(inner.right(), center.y),
        ],
        Stroke::new(0.8, rule),
    );

    // Quadrant labels matching OrthoViewKind.
    let labels = [
        (
            Pos2::new(inner.left() + 12.0, inner.top() + 10.0),
            "СПЕРЕДИ · FRONT",
        ),
        (
            Pos2::new(center.x + 12.0, inner.top() + 10.0),
            "СБОКУ · SIDE",
        ),
        (
            Pos2::new(inner.left() + 12.0, center.y + 10.0),
            "СЗАДИ · BACK",
        ),
        (
            Pos2::new(center.x + 12.0, center.y + 10.0),
            "СВЕРХУ · SMART TOP",
        ),
    ];
    for (pos, txt) in labels {
        painter.text(pos, Align2::LEFT_TOP, txt, FontId::proportional(11.0), ink2);
    }

    // Horizontal proportion datum ticks along the left side of the Front quadrant.
    if show_construction {
        let q_top = inner.top() + 34.0;
        let q_bot = center.y - 20.0;
        let q_h = (q_bot - q_top).max(40.0);
        let marks: [(f32, &str, bool); 7] = [
            (0.0, "Макушка", false),
            (1.0 / params.head_ratio, "Подбородок", false),
            (
                1.38 / params.head_ratio,
                "Плечи",
                slice.level == DraftingSliceLevel::Shoulders,
            ),
            (
                2.15 / params.head_ratio,
                "Грудь",
                slice.level == DraftingSliceLevel::Chest,
            ),
            (
                3.02 / params.head_ratio,
                "Талия",
                slice.level == DraftingSliceLevel::Waist,
            ),
            (
                3.74 / params.head_ratio,
                "Таз",
                slice.level == DraftingSliceLevel::Hips,
            ),
            (1.0, "Пол 0.0", false),
        ];
        for (frac, lbl, is_active) in marks {
            let y = q_top + frac * q_h;
            let col = if is_active { accent } else { pencil_2h };
            painter.line_segment(
                [
                    Pos2::new(inner.left() + 66.0, y),
                    Pos2::new(inner.right() - 12.0, y),
                ],
                Stroke::new(if is_active { 1.2 } else { 0.6 }, col),
            );
            painter.text(
                Pos2::new(inner.left() + 60.0, y),
                Align2::RIGHT_CENTER,
                lbl,
                FontId::proportional(9.5),
                if is_active { accent } else { ink3 },
            );
        }

        // 45° architectural total height dimension bar on far left of Front quadrant.
        let dx = inner.left() + 14.0;
        painter.line_segment(
            [Pos2::new(dx, q_top - 4.0), Pos2::new(dx, q_bot + 4.0)],
            Stroke::new(0.9, ink2),
        );
        for y in [q_top, q_bot] {
            painter.line_segment(
                [Pos2::new(dx - 4.0, y + 4.0), Pos2::new(dx + 4.0, y - 4.0)],
                Stroke::new(1.3, ink1),
            );
        }
        painter.text(
            Pos2::new(dx + 6.0, q_top + q_h * 0.5),
            Align2::LEFT_CENTER,
            format!("{:.1} cm", params.height_m * 100.0),
            FontId::monospace(9.5),
            ink1,
        );
    }

    // Draggable shoulder handle on Front quadrant.
    let f_rect = Rect::from_min_max(inner.min, center);
    let f_cx = f_rect.center().x;
    let f_sh_y = f_rect.top() + 34.0 + (f_rect.height() - 54.0) * (1.38 / params.head_ratio);
    let sh_half_px = (params.shoulder_width_m * 0.5) * f_rect.height() * 0.72;
    let h_r = Pos2::new(f_cx + sh_half_px, f_sh_y);
    let h_l = Pos2::new(f_cx - sh_half_px, f_sh_y);

    // Architectural 45° shoulder dimension line above crown.
    let dim_y = f_rect.top() + 26.0;
    painter.line_segment(
        [Pos2::new(h_l.x, dim_y), Pos2::new(h_r.x, dim_y)],
        Stroke::new(0.9, ink2),
    );
    for p in [h_l, h_r] {
        painter.line_segment(
            [
                Pos2::new(p.x - 4.0, dim_y + 4.0),
                Pos2::new(p.x + 4.0, dim_y - 4.0),
            ],
            Stroke::new(1.2, ink1),
        );
        painter.circle_filled(p, 5.5, accent);
        painter.circle_stroke(p, 5.5, Stroke::new(1.5, surface));
    }
    painter.text(
        Pos2::new(f_cx, dim_y - 7.0),
        Align2::CENTER_BOTTOM,
        format!("{:.1} cm", params.shoulder_width_m * 100.0),
        FontId::monospace(10.0),
        ink1,
    );

    let handle_rect = Rect::from_center_size(h_r, egui::vec2(22.0, 22.0));
    let drag_resp = ui.interact(
        handle_rect,
        egui::Id::unique("s1_sh_handle_r"),
        Sense::drag(),
    );
    if drag_resp.dragged() {
        out.shoulder_width_delta_m += drag_resp.drag_delta().x * 0.0025;
    }

    // Smart Top View cross-section contour overlay in bottom-right quadrant.
    let t_rect = Rect::from_min_max(center, inner.max);
    let tc = t_rect.center() + egui::vec2(0.0, -10.0);
    let px_per_m = (t_rect.width().min(t_rect.height()) * 1.45).max(80.0);
    let pts: Vec<Pos2> = slice
        .contour_xz
        .iter()
        .map(|[x, z]| Pos2::new(tc.x + *x * px_per_m, tc.y - *z * px_per_m))
        .collect();
    if pts.len() >= 3 {
        let mut closed = pts.clone();
        closed.push(pts[0]);
        painter.line(closed, Stroke::new(1.8, accent));
    }
    painter.text(
        Pos2::new(tc.x, t_rect.bottom() - 78.0),
        Align2::CENTER_BOTTOM,
        format!(
            "СРЕЗ: {} · Ш {:.1} см · Г {:.1} см · П {:.1} см",
            slice.level.label_ru(),
            slice.width_m * 100.0,
            slice.depth_m * 100.0,
            slice.perimeter_m * 100.0,
        ),
        FontId::monospace(9.5),
        ink1,
    );

    // Corner drafting slice chips inside Top View.
    let chip_area = Rect::from_min_size(
        Pos2::new(t_rect.left() + 10.0, t_rect.top() + 26.0),
        egui::vec2(t_rect.width() - 20.0, 26.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(chip_area), |ui| {
        ui.horizontal(|ui| {
            for lvl in DraftingSliceLevel::ALL {
                if ui
                    .selectable_label(slice.level == lvl, lvl.label_ru())
                    .clicked()
                {
                    out.selected_slice = Some(lvl);
                }
            }
        });
    });

    // Corner title block stamp (`ЛИСТ 01 · М 1:10`).
    let stamp = Rect::from_min_size(
        Pos2::new(inner.right() - 216.0, inner.bottom() - 62.0),
        egui::vec2(208.0, 54.0),
    );
    painter.rect_filled(stamp, 2.0, surface);
    painter.rect_stroke(stamp, 2.0, Stroke::new(1.0, ink2), egui::StrokeKind::Inside);
    painter.line_segment(
        [
            Pos2::new(stamp.left(), stamp.top() + 20.0),
            Pos2::new(stamp.right(), stamp.top() + 20.0),
        ],
        Stroke::new(0.7, rule_strong),
    );
    painter.line_segment(
        [
            Pos2::new(stamp.left() + 132.0, stamp.top()),
            Pos2::new(stamp.left() + 132.0, stamp.bottom()),
        ],
        Stroke::new(0.7, rule),
    );
    painter.text(
        Pos2::new(stamp.left() + 8.0, stamp.top() + 10.0),
        Align2::LEFT_CENTER,
        "ЛИСТ 01 · М 1:10",
        FontId::monospace(10.0),
        ink1,
    );
    painter.text(
        Pos2::new(stamp.left() + 170.0, stamp.top() + 10.0),
        Align2::CENTER_CENTER,
        params.style.label().to_ascii_uppercase(),
        FontId::monospace(9.5),
        accent,
    );
    painter.text(
        Pos2::new(stamp.left() + 8.0, stamp.top() + 36.0),
        Align2::LEFT_CENTER,
        format!(
            "{:.0} см · {:.1} H · 2H/HB",
            params.height_m * 100.0,
            params.head_ratio
        ),
        FontId::proportional(9.5),
        ink2,
    );
    painter.text(
        Pos2::new(stamp.left() + 170.0, stamp.top() + 36.0),
        Align2::CENTER_CENTER,
        "A3",
        FontId::monospace(9.5),
        ink3,
    );

    out
}
