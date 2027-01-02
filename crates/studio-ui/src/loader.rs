use std::f32::consts::PI;

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use studio_rhi::{OverlayDrawBatch, OverlayDrawCmd, OverlayTextureUpdate, OverlayVertex};

use crate::canvas::{Canvas2D, CanvasFont, StudioFontSet};

const PERIOD_SEC: f32 = 2.4;
const BULB_SLICES: usize = 20;

/// Evaluated keyframe snapshot matching the exact 2.4s animated hourglass SVG/CSS spec.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HourglassFrameState {
    pub flip_rad: f32,
    pub top_sand_dy: f32,
    pub bottom_sand_dy: f32,
    pub stream_opacity: f32,
    pub stream_scale_y: f32,
}

fn cubic_bezier_1d(t: f32, p1: f32, p2: f32) -> f32 {
    let mt = 1.0 - t;
    3.0 * mt * mt * t * p1 + 3.0 * mt * t * t * p2 + t * t * t
}

/// Evaluates CSS `cubic-bezier(x1, y1, x2, y2)` cleanly via monotonic bisection.
fn solve_cubic_bezier_ease(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let target = x.clamp(0.0, 1.0);
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..18 {
        let mid = (lo + hi) * 0.5;
        if cubic_bezier_1d(mid, x1, x2) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic_bezier_1d((lo + hi) * 0.5, y1, y2)
}

/// Computes the exact animation state of the hourglass loader at `elapsed_sec`.
#[must_use]
pub fn evaluate_hourglass_phase(elapsed_sec: f32) -> HourglassFrameState {
    let phase = elapsed_sec.rem_euclid(PERIOD_SEC) / PERIOD_SEC;

    // @keyframes hg-flip { 0%, 74% { 0deg } 98%, 100% { 180deg } }
    // cubic-bezier(.65, 0, .35, 1)
    let flip_rad = if phase <= 0.74 {
        0.0
    } else if phase >= 0.98 {
        PI
    } else {
        let u = (phase - 0.74) / (0.98 - 0.74);
        solve_cubic_bezier_ease(u, 0.65, 0.0, 0.35, 1.0) * PI
    };

    // @keyframes hg-drain { 0%, 4% { 0 } 70%, 100% { 23px } }
    let top_sand_dy = if phase <= 0.04 {
        0.0
    } else if phase >= 0.70 {
        23.0
    } else {
        23.0 * (phase - 0.04) / (0.70 - 0.04)
    };

    // @keyframes hg-fill { 0%, 6% { 23px } 72%, 100% { 0 } }
    let bottom_sand_dy = if phase <= 0.06 {
        23.0
    } else if phase >= 0.72 {
        0.0
    } else {
        23.0 * (1.0 - (phase - 0.06) / (0.72 - 0.06))
    };

    // @keyframes hg-stream { 0%, 3% { 0 } 7%, 68% { 1 } 73%, 100% { 0 } }
    let stream = if phase <= 0.03 || phase >= 0.73 {
        0.0
    } else if phase < 0.07 {
        (phase - 0.03) / (0.07 - 0.03)
    } else if phase <= 0.68 {
        1.0
    } else {
        1.0 - (phase - 0.68) / (0.73 - 0.68)
    };

    HourglassFrameState {
        flip_rad,
        top_sand_dy,
        bottom_sand_dy,
        stream_opacity: stream,
        stream_scale_y: stream,
    }
}

fn eval_cubic_2d(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let mt = 1.0 - t;
    let b0 = mt * mt * mt;
    let b1 = 3.0 * mt * mt * t;
    let b2 = 3.0 * mt * t * t;
    let b3 = t * t * t;
    (
        b0 * p0.0 + b1 * p1.0 + b2 * p2.0 + b3 * p3.0,
        b0 * p0.1 + b1 * p1.1 + b2 * p2.1 + b3 * p3.1,
    )
}

/// Solves `x_right(y)` on a monotonic cubic Bezier segment `y(0) <= y <= y(1)`.
fn solve_x_right_at_y(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    y_target: f32,
) -> f32 {
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        let (_, ym) = eval_cubic_2d(p0, p1, p2, p3, mid);
        if ym < y_target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    eval_cubic_2d(p0, p1, p2, p3, (lo + hi) * 0.5).0
}

fn top_bulb_half_width(y: f32) -> f32 {
    // M 28.5 16 L 51.5 16 C 51.5 24, 49.5 30.5, 40 38.2
    let xr = solve_x_right_at_y((51.5, 16.0), (51.5, 24.0), (49.5, 30.5), (40.0, 38.2), y);
    (xr - 40.0).max(0.0)
}

fn bottom_bulb_half_width(y: f32) -> f32 {
    // M 40 41.8 C 49.5 49.5, 51.5 56, 51.5 64
    let xr = solve_x_right_at_y((40.0, 41.8), (49.5, 49.5), (51.5, 56.0), (51.5, 64.0), y);
    (xr - 40.0).max(0.0)
}

struct SvgTransform {
    center: Pos2,
    scale: f32,
    cos_a: f32,
    sin_a: f32,
}

impl SvgTransform {
    fn map(&self, x: f32, y: f32) -> Pos2 {
        let lx = x - 40.0;
        let ly = y - 40.0;
        let rx = lx * self.cos_a - ly * self.sin_a;
        let ry = lx * self.sin_a + ly * self.cos_a;
        Pos2::new(
            self.center.x + rx * self.scale,
            self.center.y + ry * self.scale,
        )
    }
}

fn paint_clipped_bulb_sand<F>(
    painter: &egui::Painter,
    xf: &SvgTransform,
    y_min: f32,
    y_max: f32,
    half_width_fn: F,
    color: Color32,
) where
    F: Fn(f32) -> f32,
{
    if y_max <= y_min + 0.05 {
        return;
    }
    let dy = (y_max - y_min) / (BULB_SLICES as f32);
    for i in 0..BULB_SLICES {
        let y0 = y_min + (i as f32) * dy;
        let y1 = y0 + dy + 0.08; // Tiny overlap eliminates hairline seams between slices.
        let hw0 = half_width_fn(y0);
        let hw1 = half_width_fn(y1.min(y_max));
        if hw0 < 0.05 && hw1 < 0.05 {
            continue;
        }
        let pts = vec![
            xf.map(40.0 - hw0, y0),
            xf.map(40.0 + hw0, y0),
            xf.map(40.0 + hw1, y1.min(y_max)),
            xf.map(40.0 - hw1, y1.min(y_max)),
        ];
        painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    }
}

/// Paints the exact `80×80` animated hourglass icon centered at `center` with size `size_px`.
pub fn paint_hourglass(
    painter: &egui::Painter,
    center: Pos2,
    size_px: f32,
    elapsed_sec: f32,
    color: Color32,
) {
    let st = evaluate_hourglass_phase(elapsed_sec);
    let scale = size_px / 80.0;
    let (sin_a, cos_a) = st.flip_rad.sin_cos();
    let xf = SvgTransform {
        center,
        scale,
        cos_a,
        sin_a,
    };

    // Top sand clipped inside upper bulb (`16.0..38.2`).
    let top_y0 = (15.5 + st.top_sand_dy).clamp(16.0, 38.2);
    let top_y1 = (39.0 + st.top_sand_dy).clamp(16.0, 38.2);
    paint_clipped_bulb_sand(painter, &xf, top_y0, top_y1, top_bulb_half_width, color);

    // Bottom sand clipped inside lower bulb (`41.8..64.0`).
    let bot_y0 = (41.0 + st.bottom_sand_dy).clamp(41.8, 64.0);
    let bot_y1 = (64.5 + st.bottom_sand_dy).clamp(41.8, 64.0);
    paint_clipped_bulb_sand(painter, &xf, bot_y0, bot_y1, bottom_bulb_half_width, color);

    // Falling stream line `(40, 39.5) -> (40, 63.5)` scaled around `(40, 40)`.
    if st.stream_opacity > 0.01 && st.stream_scale_y > 0.01 {
        let sy0 = 40.0 + (39.5 - 40.0) * st.stream_scale_y;
        let sy1 = 40.0 + (63.5 - 40.0) * st.stream_scale_y;
        let alpha = (st.stream_opacity * f32::from(color.a())).round() as u8;
        let s_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        let p0 = xf.map(40.0, sy0);
        let p1 = xf.map(40.0, sy1);
        painter.line_segment([p0, p1], Stroke::new(1.40 * scale, s_col));
    }

    // Outer glass frame curves & end caps (`stroke-width="1.5"`).
    let frame_stroke = Stroke::new(1.5 * scale, color);
    painter.line_segment([xf.map(24.0, 12.0), xf.map(56.0, 12.0)], frame_stroke);
    painter.line_segment([xf.map(24.0, 68.0), xf.map(56.0, 68.0)], frame_stroke);

    let sample_curve = |p0, p1, p2, p3, out: &mut Vec<Pos2>| {
        let steps = 16usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (x, y) = eval_cubic_2d(p0, p1, p2, p3, t);
            out.push(xf.map(x, y));
        }
    };

    let mut left_pts = Vec::with_capacity(34);
    sample_curve(
        (25.0, 12.0),
        (25.0, 22.0),
        (26.0, 30.0),
        (38.5, 40.0),
        &mut left_pts,
    );
    sample_curve(
        (38.5, 40.0),
        (26.0, 50.0),
        (25.0, 58.0),
        (25.0, 68.0),
        &mut left_pts,
    );
    painter.add(Shape::line(left_pts, frame_stroke));

    let mut right_pts = Vec::with_capacity(34);
    sample_curve(
        (55.0, 12.0),
        (55.0, 22.0),
        (54.0, 30.0),
        (41.5, 40.0),
        &mut right_pts,
    );
    sample_curve(
        (41.5, 40.0),
        (54.0, 50.0),
        (55.0, 58.0),
        (55.0, 68.0),
        &mut right_pts,
    );
    painter.add(Shape::line(right_pts, frame_stroke));
}

/// Renders a fullscreen dimmed overlay with the centered `64×64` `#f4f4f5` animated hourglass
/// and a bottom-right status label describing the reason the loader is visible.
pub fn hourglass_loader_overlay(ctx: &egui::Context, elapsed_sec: f32, reason: &str) {
    let rect = ctx.content_rect();
    let hg_color = Color32::from_rgb(0xF4, 0xF4, 0xF5);
    let scrim = Color32::from_rgba_unmultiplied(8, 10, 11, 188);

    egui::Area::new(egui::Id::unique("studio_hourglass_loader_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .interactable(true)
        .show(ctx, |ui| {
            let _ = ui.allocate_rect(rect, Sense::click_and_drag());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::ZERO, scrim);
            paint_hourglass(painter, rect.center(), 64.0, elapsed_sec, hg_color);

            if !reason.trim().is_empty() {
                let pill_pad = Margin::symmetric(12, 7);
                let galley =
                    painter.layout_no_wrap(reason.to_owned(), FontId::proportional(12.5), hg_color);
                let size = galley.size()
                    + Vec2::new(
                        f32::from(pill_pad.left + pill_pad.right),
                        f32::from(pill_pad.top + pill_pad.bottom),
                    );
                let pill_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - size.x - 22.0, rect.bottom() - size.y - 22.0),
                    size,
                );
                painter.rect_filled(
                    pill_rect,
                    CornerRadius::same(7),
                    Color32::from_rgba_unmultiplied(18, 22, 24, 218),
                );
                painter.rect_stroke(
                    pill_rect,
                    CornerRadius::same(7),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(244, 244, 245, 42)),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    Pos2::new(
                        pill_rect.left() + f32::from(pill_pad.left),
                        pill_rect.top() + f32::from(pill_pad.top),
                    ),
                    galley,
                    hg_color,
                );
                let _ = Align2::RIGHT_BOTTOM;
            }
        });

    ctx.request_repaint();
}

/// Cached RGBA8 pill texture for the bottom-right Hourglass Loader reason label (`texture_id = 900`).
pub struct LoaderTextureCache {
    last_reason: String,
    last_dpi_q: u32,
    pub pill_size: [f32; 2],
    pub texture_id: u64,
}

impl Default for LoaderTextureCache {
    fn default() -> Self {
        Self {
            last_reason: String::new(),
            last_dpi_q: 0,
            pill_size: [0.0, 0.0],
            texture_id: 900,
        }
    }
}

fn push_ov_quad(
    verts: &mut Vec<OverlayVertex>,
    indices: &mut Vec<u32>,
    p: [[f32; 2]; 4],
    uv: [[f32; 2]; 4],
    color: [u8; 4],
) {
    let base = verts.len() as u32;
    for i in 0..4 {
        verts.push(OverlayVertex {
            pos: p[i],
            uv: uv[i],
            color,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_ov_segment(
    verts: &mut Vec<OverlayVertex>,
    indices: &mut Vec<u32>,
    a: [f32; 2],
    b: [f32; 2],
    half_w: f32,
    color: [u8; 4],
) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-4 {
        return;
    }
    let nx = -dy / len * half_w;
    let ny = dx / len * half_w;
    push_ov_quad(
        verts,
        indices,
        [
            [a[0] + nx, a[1] + ny],
            [b[0] + nx, b[1] + ny],
            [b[0] - nx, b[1] - ny],
            [a[0] - nx, a[1] - ny],
        ],
        [[0.0, 0.0]; 4],
        color,
    );
}

fn push_ov_polyline(
    verts: &mut Vec<OverlayVertex>,
    indices: &mut Vec<u32>,
    pts: &[[f32; 2]],
    half_w: f32,
    color: [u8; 4],
) {
    for w in pts.windows(2) {
        push_ov_segment(verts, indices, w[0], w[1], half_w, color);
    }
}

/// Builds a native DX12 `OverlayDrawBatch` for the fullscreen dimmed Hourglass Loader
/// matching the exact 2.4 s SVG/CSS animation (`64×64` `#f4f4f5` + bottom-right reason label).
#[must_use]
pub fn build_hourglass_loader_overlay(
    width_px: u32,
    height_px: u32,
    dpi_scale: f32,
    elapsed_sec: f32,
    reason: &str,
    fonts: &StudioFontSet,
    cache: &mut LoaderTextureCache,
) -> OverlayDrawBatch {
    let w = width_px.max(1) as f32;
    let h = height_px.max(1) as f32;
    let dpr = dpi_scale.max(1.0);
    let fg = [0xF4, 0xF4, 0xF5, 0xFF];
    let scrim = [8, 10, 11, 192];

    let mut batch = OverlayDrawBatch::default();

    // 1. Fullscreen dimmed backdrop
    push_ov_quad(
        &mut batch.vertices,
        &mut batch.indices,
        [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]],
        [[0.0, 0.0]; 4],
        scrim,
    );

    // 2. Centered exact 64×64 animated hourglass
    let st = evaluate_hourglass_phase(elapsed_sec);
    let size_px = 64.0 * dpr;
    let scale = size_px / 80.0;
    let (sin_a, cos_a) = st.flip_rad.sin_cos();
    let cx = w * 0.5;
    let cy = h * 0.5;
    let xf = |x: f32, y: f32| -> [f32; 2] {
        let lx = x - 40.0;
        let ly = y - 40.0;
        [
            cx + (lx * cos_a - ly * sin_a) * scale,
            cy + (lx * sin_a + ly * cos_a) * scale,
        ]
    };

    let mut emit_bulb = |y_min: f32, y_max: f32, hw_fn: &dyn Fn(f32) -> f32| {
        if y_max <= y_min + 0.05 {
            return;
        }
        let dy = (y_max - y_min) / (BULB_SLICES as f32);
        for i in 0..BULB_SLICES {
            let y0 = y_min + (i as f32) * dy;
            let y1 = (y0 + dy + 0.08).min(y_max);
            let hw0 = hw_fn(y0);
            let hw1 = hw_fn(y1);
            if hw0 < 0.05 && hw1 < 0.05 {
                continue;
            }
            push_ov_quad(
                &mut batch.vertices,
                &mut batch.indices,
                [
                    xf(40.0 - hw0, y0),
                    xf(40.0 + hw0, y0),
                    xf(40.0 + hw1, y1),
                    xf(40.0 - hw1, y1),
                ],
                [[0.0, 0.0]; 4],
                fg,
            );
        }
    };

    emit_bulb(
        (15.5 + st.top_sand_dy).clamp(16.0, 38.2),
        (39.0 + st.top_sand_dy).clamp(16.0, 38.2),
        &top_bulb_half_width,
    );
    emit_bulb(
        (41.0 + st.bottom_sand_dy).clamp(41.8, 64.0),
        (64.5 + st.bottom_sand_dy).clamp(41.8, 64.0),
        &bottom_bulb_half_width,
    );

    if st.stream_opacity > 0.01 && st.stream_scale_y > 0.01 {
        let sy0 = 40.0 + (39.5 - 40.0) * st.stream_scale_y;
        let sy1 = 40.0 + (63.5 - 40.0) * st.stream_scale_y;
        let sa = (st.stream_opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        push_ov_segment(
            &mut batch.vertices,
            &mut batch.indices,
            xf(40.0, sy0),
            xf(40.0, sy1),
            0.70 * scale,
            [0xF4, 0xF4, 0xF5, sa],
        );
    }

    let hw = 0.78 * scale;
    push_ov_segment(
        &mut batch.vertices,
        &mut batch.indices,
        xf(24.0, 12.0),
        xf(56.0, 12.0),
        hw,
        fg,
    );
    push_ov_segment(
        &mut batch.vertices,
        &mut batch.indices,
        xf(24.0, 68.0),
        xf(56.0, 68.0),
        hw,
        fg,
    );
    let sample_curve = |p0, p1, p2, p3, out: &mut Vec<[f32; 2]>| {
        let steps = 16usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (x, y) = eval_cubic_2d(p0, p1, p2, p3, t);
            out.push(xf(x, y));
        }
    };
    let mut left_pts = Vec::with_capacity(34);
    sample_curve(
        (25.0, 12.0),
        (25.0, 22.0),
        (26.0, 30.0),
        (38.5, 40.0),
        &mut left_pts,
    );
    sample_curve(
        (38.5, 40.0),
        (26.0, 50.0),
        (25.0, 58.0),
        (25.0, 68.0),
        &mut left_pts,
    );
    push_ov_polyline(&mut batch.vertices, &mut batch.indices, &left_pts, hw, fg);

    let mut right_pts = Vec::with_capacity(34);
    sample_curve(
        (55.0, 12.0),
        (55.0, 22.0),
        (54.0, 30.0),
        (41.5, 40.0),
        &mut right_pts,
    );
    sample_curve(
        (41.5, 40.0),
        (54.0, 50.0),
        (55.0, 58.0),
        (55.0, 68.0),
        &mut right_pts,
    );
    push_ov_polyline(&mut batch.vertices, &mut batch.indices, &right_pts, hw, fg);

    let hg_idx_count = batch.indices.len() as u32;
    batch.cmds.push(OverlayDrawCmd {
        texture_id: 0,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: 0,
        index_count: hg_idx_count,
    });

    // 3. Bottom-right reason pill (rasterized with ab_glyph Cyrillic font & cached)
    let trimmed = reason.trim();
    if !trimmed.is_empty() {
        let dpi_q = (dpr * 100.0).round() as u32;
        if cache.last_reason != trimmed || cache.last_dpi_q != dpi_q {
            let font_sz = 13.5 * dpr;
            let tw = Canvas2D::measure_text(fonts, font_sz, CanvasFont::Regular, trimmed);
            let pad_x = 16.0 * dpr;
            let pad_y = 9.0 * dpr;
            let pw = (tw + pad_x * 2.0).ceil().clamp(64.0, w * 0.72) as u32;
            let ph = (font_sz + pad_y * 2.0).ceil().max(28.0) as u32;
            let mut cv = Canvas2D::new(pw, ph);
            cv.clear([0, 0, 0, 0]);
            cv.fill_rounded_rect(
                1.0,
                1.0,
                pw as f32 - 2.0,
                ph as f32 - 2.0,
                8.0 * dpr,
                [18, 22, 24, 228],
            );
            cv.stroke_rounded_rect(
                [1.0, 1.0, pw as f32 - 2.0, ph as f32 - 2.0],
                8.0 * dpr,
                1.2 * dpr,
                [244, 244, 245, 58],
            );
            cv.draw_text(
                fonts,
                [pad_x, pad_y - 1.5 * dpr],
                font_sz,
                CanvasFont::Regular,
                trimmed,
                fg,
            );
            cache.last_reason = trimmed.to_owned();
            cache.last_dpi_q = dpi_q;
            cache.pill_size = [pw as f32, ph as f32];
            batch.texture_updates.push(OverlayTextureUpdate {
                texture_id: cache.texture_id,
                width: pw,
                height: ph,
                rgba8: cv.pixels,
            });
        }

        let [pw, ph] = cache.pill_size;
        let margin = 24.0 * dpr;
        let x0 = w - pw - margin;
        let y0 = h - ph - margin;
        let off = batch.indices.len() as u32;
        push_ov_quad(
            &mut batch.vertices,
            &mut batch.indices,
            [[x0, y0], [x0 + pw, y0], [x0 + pw, y0 + ph], [x0, y0 + ph]],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            [255, 255, 255, 255],
        );
        batch.cmds.push(OverlayDrawCmd {
            texture_id: cache.texture_id,
            scissor_px: [0, 0, width_px, height_px],
            index_offset: off,
            index_count: 6,
        });
    }

    batch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hourglass_keyframes_match_spec_and_stay_finite() {
        let s0 = evaluate_hourglass_phase(0.0);
        assert_eq!(s0.flip_rad, 0.0);
        assert_eq!(s0.top_sand_dy, 0.0);
        assert_eq!(s0.bottom_sand_dy, 23.0);
        assert_eq!(s0.stream_opacity, 0.0);

        // Mid-drain (~37% of 2.4s = 0.888s)
        let s_mid = evaluate_hourglass_phase(0.888);
        assert!(s_mid.flip_rad == 0.0);
        assert!(s_mid.top_sand_dy > 10.0 && s_mid.top_sand_dy < 13.5);
        assert!(s_mid.bottom_sand_dy > 10.0 && s_mid.bottom_sand_dy < 13.5);
        assert!((s_mid.stream_opacity - 1.0).abs() < 1e-4);

        // During flip (74%..98%)
        let s_f0 = evaluate_hourglass_phase(2.4 * 0.78);
        let s_f1 = evaluate_hourglass_phase(2.4 * 0.86);
        let s_f2 = evaluate_hourglass_phase(2.4 * 0.94);
        assert!(s_f0.flip_rad > 0.0 && s_f0.flip_rad < s_f1.flip_rad);
        assert!(s_f1.flip_rad < s_f2.flip_rad && s_f2.flip_rad < PI);

        // End of cycle (98%..100%)
        let s_end = evaluate_hourglass_phase(2.39);
        assert!((s_end.flip_rad - PI).abs() < 1e-4);
        assert_eq!(s_end.stream_opacity, 0.0);
        assert_eq!(s_end.top_sand_dy, 23.0);
        assert_eq!(s_end.bottom_sand_dy, 0.0);

        // Bulb Bezier half-widths stay finite and taper cleanly toward the neck.
        let top_wide = top_bulb_half_width(16.0);
        let top_neck = top_bulb_half_width(38.0);
        assert!(top_wide > top_neck && top_neck.is_finite());
        let bot_neck = bottom_bulb_half_width(42.0);
        let bot_wide = bottom_bulb_half_width(64.0);
        assert!(bot_wide > bot_neck && bot_neck.is_finite());
    }
}
