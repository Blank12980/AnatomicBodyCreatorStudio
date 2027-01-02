use std::collections::hash_map::DefaultHasher;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use studio_rhi::{OverlayDrawBatch, OverlayDrawCmd, OverlayTextureUpdate, OverlayVertex};
use studio_schema::{hex_to_srgb_rgb, StudioThemeMode, StudioThemePalette, UiLanguage};

use crate::canvas::{Canvas2D, CanvasFont, StudioFontSet};

const PERIOD_SEC: f32 = 2.4;
const BULB_SLICES: usize = 20;
const BULB_LUT_LEN: usize = 65;

/// Texture ID for the cached in-app operation loader card (`OverlayDrawBatch`).
pub const TEX_INAPP_LOADER_CARD: u64 = 900;
/// Texture ID for the cached startup engine & resource loader card (`OverlayDrawBatch`).
pub const TEX_STARTUP_LOADER_CARD: u64 = 901;
/// Texture ID for the live anti-aliased hourglass & progress-ring emblem.
pub const TEX_LOADER_EMBLEM: u64 = 902;

/// Status of one initialization subsystem row on the startup loader.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum BootStageStatus {
    Pending,
    Active,
    Done,
    Failed,
}

/// One row displayed in the startup loader subsystem checklist.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct BootStageItem {
    pub label: String,
    pub detail: String,
    pub status: BootStageStatus,
}

/// Immutable snapshot of startup loader state rendered on a frame.
#[derive(Clone, Copy, Debug)]
pub struct StartupLoaderSnapshot<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub active_detail: &'a str,
    pub progress: f32,
    pub stages: &'a [BootStageItem],
    pub adapter_name: &'a str,
    pub elapsed_sec: f32,
    pub theme: StudioThemeMode,
    pub accent_hex: &'a str,
    pub reduced_motion: bool,
    pub fade_alpha: f32,
}

/// Visual theme parameters for the in-app Atelier operation loader overlay.
#[derive(Clone, Copy, Debug)]
pub struct LoaderThemeStyle<'a> {
    pub theme: StudioThemeMode,
    pub accent_hex: &'a str,
    pub language: UiLanguage,
    pub reduced_motion: bool,
    pub elapsed_sec: f32,
}

impl Default for LoaderThemeStyle<'static> {
    fn default() -> Self {
        Self {
            theme: StudioThemeMode::Dark,
            accent_hex: StudioThemePalette::DARK.accent,
            language: UiLanguage::Ru,
            reduced_motion: false,
            elapsed_sec: 0.0,
        }
    }
}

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

/// Returns the exact sRGB swapchain clear color matching the startup loader canvas for `theme`.
///
/// The DX12 swapchain uses `DXGI_FORMAT_R8G8B8A8_UNORM` (direct sRGB), so clearing with
/// `hex_to_srgb_rgb` avoids any tonal seam against `Canvas2D` pixels.
#[must_use]
pub fn startup_loader_clear_srgb(theme: StudioThemeMode) -> [f32; 4] {
    let pal = StudioThemePalette::for_mode(theme);
    let [r, g, b] = srgb_or(pal.canvas, [0x12, 0x16, 0x15]);
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ]
}

fn srgb_or(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    hex_to_srgb_rgb(hex).unwrap_or(fallback)
}

fn rgba(rgb: [u8; 3], alpha: u8) -> [u8; 4] {
    [rgb[0], rgb[1], rgb[2], alpha]
}

fn scale_alpha(alpha: u8, factor: f32) -> u8 {
    (f32::from(alpha) * factor.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8
}

fn rgba_scaled(rgb: [u8; 3], alpha: u8, factor: f32) -> [u8; 4] {
    [rgb[0], rgb[1], rgb[2], scale_alpha(alpha, factor)]
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        (f32::from(a[0]) + (f32::from(b[0]) - f32::from(a[0])) * k)
            .round()
            .clamp(0.0, 255.0) as u8,
        (f32::from(a[1]) + (f32::from(b[1]) - f32::from(a[1])) * k)
            .round()
            .clamp(0.0, 255.0) as u8,
        (f32::from(a[2]) + (f32::from(b[2]) - f32::from(a[2])) * k)
            .round()
            .clamp(0.0, 255.0) as u8,
    ]
}

fn truncate_to_width(
    fonts: &StudioFontSet,
    size_px: f32,
    kind: CanvasFont,
    text: &str,
    max_width: f32,
) -> String {
    if max_width <= 8.0 {
        return String::new();
    }
    if Canvas2D::measure_text(fonts, size_px, kind, text) <= max_width {
        return text.to_owned();
    }
    let ellipsis = "…";
    let ell_w = Canvas2D::measure_text(fonts, size_px, kind, ellipsis);
    if ell_w >= max_width {
        return String::new();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if Canvas2D::measure_text(fonts, size_px, kind, &out) + ell_w > max_width {
            out.pop();
            break;
        }
    }
    out.push_str(ellipsis);
    out
}

fn build_bulb_luts() -> ([f32; BULB_LUT_LEN], [f32; BULB_LUT_LEN]) {
    let top = std::array::from_fn(|i| {
        let y = 16.0 + (38.2 - 16.0) * (i as f32 / (BULB_LUT_LEN - 1) as f32);
        top_bulb_half_width(y)
    });
    let bot = std::array::from_fn(|i| {
        let y = 41.8 + (64.0 - 41.8) * (i as f32 / (BULB_LUT_LEN - 1) as f32);
        bottom_bulb_half_width(y)
    });
    (top, bot)
}

#[inline]
fn sample_lut(lut: &[f32; BULB_LUT_LEN], y: f32, y_min: f32, y_max: f32) -> f32 {
    let t = ((y - y_min) / (y_max - y_min)).clamp(0.0, 1.0) * (BULB_LUT_LEN - 1) as f32;
    let i0 = (t.floor() as usize).min(BULB_LUT_LEN - 2);
    let f = t - i0 as f32;
    lut[i0] * (1.0 - f) + lut[i0 + 1] * f
}

struct ArcSpec {
    center: [f32; 2],
    radius: f32,
    start_rad: f32,
    sweep_rad: f32,
    thickness: f32,
    color: [u8; 4],
}

fn draw_arc_aa(cv: &mut Canvas2D, spec: ArcSpec) {
    if spec.sweep_rad.abs() <= 0.005 || spec.color[3] == 0 {
        return;
    }
    let [cx, cy] = spec.center;
    let steps = ((spec.sweep_rad.abs() / TAU) * 72.0)
        .ceil()
        .clamp(8.0, 72.0) as usize;
    let mut prev = [
        cx + spec.start_rad.cos() * spec.radius,
        cy + spec.start_rad.sin() * spec.radius,
    ];
    for i in 1..=steps {
        let a = spec.start_rad + spec.sweep_rad * (i as f32 / steps as f32);
        let cur = [cx + a.cos() * spec.radius, cy + a.sin() * spec.radius];
        cv.draw_line(prev[0], prev[1], cur[0], cur[1], spec.thickness, spec.color);
        prev = cur;
    }
}

struct EmblemSpec {
    size_px: u32,
    elapsed_sec: f32,
    progress: Option<f32>,
    bg_rgb: [u8; 3],
    ink_rgb: [u8; 3],
    accent_rgb: [u8; 3],
    track_rgb: [u8; 3],
    reduced_motion: bool,
}

type CubicSeg = ((f32, f32), (f32, f32), (f32, f32), (f32, f32));

/// Rasterizes the anti-aliased hourglass & outer progress ring emblem into a transparent RGBA8 canvas
/// seeded with `bg_rgb` so bilinear filtering never produces dark edge halos.
fn rasterize_hourglass_emblem(spec: EmblemSpec) -> OverlayTextureUpdate {
    let sz = spec.size_px.clamp(56, 192);
    let mut cv = Canvas2D::new(sz, sz);
    cv.clear(rgba(spec.bg_rgb, 0));

    let s = sz as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let ring_stroke = (s / 68.0) * 2.2;
    let ring_r = s * 0.5 - ring_stroke - 2.0 * (s / 68.0);

    // Subtle full outer ring track
    draw_arc_aa(
        &mut cv,
        ArcSpec {
            center: [cx, cy],
            radius: ring_r,
            start_rad: 0.0,
            sweep_rad: TAU,
            thickness: ring_stroke,
            color: rgba(spec.track_rgb, 185),
        },
    );

    // Accent progress arc (determinate for startup, smooth rotating arc for in-app ops)
    match spec.progress {
        Some(p) => {
            let sweep = p.clamp(0.0, 1.0) * TAU;
            if sweep > 0.01 {
                draw_arc_aa(
                    &mut cv,
                    ArcSpec {
                        center: [cx, cy],
                        radius: ring_r,
                        start_rad: -PI * 0.5,
                        sweep_rad: sweep,
                        thickness: ring_stroke * 1.15,
                        color: rgba(spec.accent_rgb, 255),
                    },
                );
            }
        }
        None => {
            let start = if spec.reduced_motion {
                -PI * 0.5
            } else {
                -PI * 0.5 + (spec.elapsed_sec * 2.15).rem_euclid(TAU)
            };
            let sweep = if spec.reduced_motion {
                TAU * 0.25
            } else {
                TAU * 0.30
            };
            draw_arc_aa(
                &mut cv,
                ArcSpec {
                    center: [cx, cy],
                    radius: ring_r,
                    start_rad: start,
                    sweep_rad: sweep,
                    thickness: ring_stroke * 1.15,
                    color: rgba(spec.accent_rgb, 255),
                },
            );
        }
    }

    // Hourglass state (calm mid-drain pose when reduced motion is enabled)
    let anim_t = if spec.reduced_motion {
        PERIOD_SEC * 0.34
    } else {
        spec.elapsed_sec
    };
    let st = evaluate_hourglass_phase(anim_t);
    let hg_size = s * 0.78;
    let scale = hg_size / 80.0;
    let inv_scale = 1.0 / scale;
    let (sin_a, cos_a) = st.flip_rad.sin_cos();

    let (top_lut, bot_lut) = build_bulb_luts();
    let top_y0 = (15.5 + st.top_sand_dy).clamp(16.0, 38.2);
    let top_y1 = (39.0 + st.top_sand_dy).clamp(16.0, 38.2);
    let bot_y0 = (41.0 + st.bottom_sand_dy).clamp(41.8, 64.0);
    let bot_y1 = (64.5 + st.bottom_sand_dy).clamp(41.8, 64.0);

    // Analytical SDF fill for both sand bulbs (zero seams, smooth AA at any flip angle)
    let min_r = (cx - 20.0 * scale).floor().max(0.0) as usize;
    let max_r = (cx + 20.0 * scale).ceil().min(s) as usize;
    let min_y = (cy - 28.0 * scale).floor().max(0.0) as usize;
    let max_y = (cy + 28.0 * scale).ceil().min(s) as usize;
    let sand_col = rgba(spec.accent_rgb, 245);
    let w_usize = sz as usize;
    for py in min_y..max_y {
        let dy = (py as f32 + 0.5) - cy;
        for px in min_r..max_r {
            let dx = (px as f32 + 0.5) - cx;
            // Inverse rotate from canvas pixels into SVG hourglass space
            let sx = 40.0 + (dx * cos_a + dy * sin_a) * inv_scale;
            let sy = 40.0 + (-dx * sin_a + dy * cos_a) * inv_scale;
            let ax = (sx - 40.0).abs();

            let mut max_cov = 0.0_f32;
            if top_y1 > top_y0 + 0.05 {
                let hw = sample_lut(&top_lut, sy, 16.0, 38.2);
                let d_x = (ax - hw) * scale;
                let d_y = (top_y0 - sy).max(sy - top_y1) * scale;
                let sdf = d_x.max(d_y);
                if sdf < 0.75 {
                    max_cov = max_cov.max((0.5 - sdf).clamp(0.0, 1.0));
                }
            }
            if bot_y1 > bot_y0 + 0.05 {
                let hw = sample_lut(&bot_lut, sy, 41.8, 64.0);
                let d_x = (ax - hw) * scale;
                let d_y = (bot_y0 - sy).max(sy - bot_y1) * scale;
                let sdf = d_x.max(d_y);
                if sdf < 0.75 {
                    max_cov = max_cov.max((0.5 - sdf).clamp(0.0, 1.0));
                }
            }
            if max_cov > 0.01 {
                let idx = (py * w_usize + px) * 4;
                let sa = max_cov * (f32::from(sand_col[3]) / 255.0);
                let da = f32::from(cv.pixels[idx + 3]) / 255.0;
                let out_a = sa + da * (1.0 - sa);
                if out_a > 1e-4 {
                    let inv = 1.0 / out_a;
                    for (c, &sc) in sand_col.iter().enumerate().take(3) {
                        let v = (f32::from(sc) * sa
                            + f32::from(cv.pixels[idx + c]) * da * (1.0 - sa))
                            * inv;
                        cv.pixels[idx + c] = v.round().clamp(0.0, 255.0) as u8;
                    }
                    cv.pixels[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    let xf = |x: f32, y: f32| -> [f32; 2] {
        let lx = x - 40.0;
        let ly = y - 40.0;
        [
            cx + (lx * cos_a - ly * sin_a) * scale,
            cy + (lx * sin_a + ly * cos_a) * scale,
        ]
    };

    // Falling sand stream
    if st.stream_opacity > 0.01 && st.stream_scale_y > 0.01 {
        let sy0 = 40.0 + (39.5 - 40.0) * st.stream_scale_y;
        let sy1 = 40.0 + (63.5 - 40.0) * st.stream_scale_y;
        let p0 = xf(40.0, sy0);
        let p1 = xf(40.0, sy1);
        let sa = (st.stream_opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        cv.draw_line(
            p0[0],
            p0[1],
            p1[0],
            p1[1],
            (1.65 * scale).max(1.1),
            rgba(spec.accent_rgb, sa),
        );
    }

    // Crisp anti-aliased glass frame & horizontal caps
    let glass_w = (1.85 * scale).max(1.3);
    let glass_col = rgba(spec.ink_rgb, 240);
    let cap_t0 = xf(24.0, 12.0);
    let cap_t1 = xf(56.0, 12.0);
    let cap_b0 = xf(24.0, 68.0);
    let cap_b1 = xf(56.0, 68.0);
    cv.draw_line(
        cap_t0[0], cap_t0[1], cap_t1[0], cap_t1[1], glass_w, glass_col,
    );
    cv.draw_line(
        cap_b0[0], cap_b0[1], cap_b1[0], cap_b1[1], glass_w, glass_col,
    );

    let draw_glass_side = |cv: &mut Canvas2D, c1: CubicSeg, c2: CubicSeg| {
        let steps = 20usize;
        for seg in [c1, c2] {
            let mut prev = xf(seg.0 .0, seg.0 .1);
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let (x, y) = eval_cubic_2d(seg.0, seg.1, seg.2, seg.3, t);
                let cur = xf(x, y);
                cv.draw_line(prev[0], prev[1], cur[0], cur[1], glass_w, glass_col);
                prev = cur;
            }
        }
    };
    draw_glass_side(
        &mut cv,
        ((25.0, 12.0), (25.0, 22.0), (26.0, 30.0), (38.5, 40.0)),
        ((38.5, 40.0), (26.0, 50.0), (25.0, 58.0), (25.0, 68.0)),
    );
    draw_glass_side(
        &mut cv,
        ((55.0, 12.0), (55.0, 22.0), (54.0, 30.0), (41.5, 40.0)),
        ((41.5, 40.0), (54.0, 50.0), (55.0, 58.0), (55.0, 68.0)),
    );

    OverlayTextureUpdate {
        texture_id: TEX_LOADER_EMBLEM,
        width: sz,
        height: sz,
        rgba8: cv.pixels,
    }
}

/// Cached RGBA8 textures for the full-screen Atelier startup loader.
pub struct StartupLoaderCache {
    last_card_hash: u64,
    card_size_px: [u32; 2],
    last_emblem_key: Option<(u32, u32, [u8; 3], bool)>,
    pub card_texture_id: u64,
    pub emblem_texture_id: u64,
}

impl Default for StartupLoaderCache {
    fn default() -> Self {
        Self {
            last_card_hash: 0,
            card_size_px: [0, 0],
            last_emblem_key: None,
            card_texture_id: TEX_STARTUP_LOADER_CARD,
            emblem_texture_id: TEX_LOADER_EMBLEM,
        }
    }
}

/// Cached RGBA8 textures for the in-app heavy-operation Atelier loader.
pub struct LoaderTextureCache {
    last_card_hash: u64,
    pub card_size_px: [f32; 2],
    last_emblem_key: Option<(u32, u32, [u8; 3], bool)>,
    pub texture_id: u64,
    pub emblem_texture_id: u64,
}

impl Default for LoaderTextureCache {
    fn default() -> Self {
        Self {
            last_card_hash: 0,
            card_size_px: [0.0, 0.0],
            last_emblem_key: None,
            texture_id: TEX_INAPP_LOADER_CARD,
            emblem_texture_id: TEX_LOADER_EMBLEM,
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

fn push_ov_rect(
    verts: &mut Vec<OverlayVertex>,
    indices: &mut Vec<u32>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: [u8; 4],
) {
    if x1 <= x0 || y1 <= y0 || color[3] == 0 {
        return;
    }
    push_ov_quad(
        verts,
        indices,
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        [[0.0, 0.0]; 4],
        color,
    );
}

/// Emits a crisp horizontal bar with subtle chamfered ends using untextured DX12 quads.
fn push_beveled_bar(
    verts: &mut Vec<OverlayVertex>,
    indices: &mut Vec<u32>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: [u8; 4],
) {
    let bw = x1 - x0;
    let bh = y1 - y0;
    if bw <= 0.5 || bh <= 0.5 || color[3] == 0 {
        return;
    }
    let ch = (bh * 0.25).min(bw * 0.25).max(0.0);
    if ch < 0.75 {
        push_ov_rect(verts, indices, x0, y0, x1, y1, color);
        return;
    }
    push_ov_rect(verts, indices, x0 + ch, y0, x1 - ch, y1, color);
    push_ov_rect(verts, indices, x0, y0 + ch, x0 + ch, y1 - ch, color);
    push_ov_rect(verts, indices, x1 - ch, y0 + ch, x1, y1 - ch, color);
}

fn hash_startup_card(
    cw: u32,
    ch: u32,
    dpr_q: u32,
    snap: &StartupLoaderSnapshot<'_>,
    accent_rgb: [u8; 3],
    pct_int: u32,
    elapsed_tenths: u32,
) -> u64 {
    let mut h = DefaultHasher::new();
    cw.hash(&mut h);
    ch.hash(&mut h);
    dpr_q.hash(&mut h);
    (snap.theme as u8).hash(&mut h);
    accent_rgb.hash(&mut h);
    snap.title.hash(&mut h);
    snap.subtitle.hash(&mut h);
    snap.active_detail.hash(&mut h);
    pct_int.hash(&mut h);
    snap.stages.hash(&mut h);
    snap.adapter_name.hash(&mut h);
    elapsed_tenths.hash(&mut h);
    h.finish()
}

/// Builds a native DX12 `OverlayDrawBatch` for the full-screen Atelier Engine & Resource Startup Loader.
///
/// Renders a theme-matched studio backdrop with subtle drafting grid lines and corner caliper ticks,
/// a centered crisp `540×372` Atelier card with a 5-stage subsystem checklist, tabular progress bar,
/// GPU adapter footer, and an anti-aliased `2.4s` hourglass & progress-ring emblem.
#[must_use]
pub fn build_startup_loader_overlay(
    width_px: u32,
    height_px: u32,
    dpi_scale: f32,
    snap: &StartupLoaderSnapshot<'_>,
    fonts: &StudioFontSet,
    cache: &mut StartupLoaderCache,
) -> OverlayDrawBatch {
    let fade = snap.fade_alpha.clamp(0.0, 1.0);
    if fade <= 0.004 || width_px == 0 || height_px == 0 {
        return OverlayDrawBatch::default();
    }

    let w = width_px as f32;
    let h = height_px as f32;
    let dpr = dpi_scale.clamp(1.0, 3.0);
    let pal = StudioThemePalette::for_mode(snap.theme);

    let canvas_rgb = srgb_or(pal.canvas, [0x12, 0x16, 0x15]);
    let surface_rgb = srgb_or(pal.surface, [0x17, 0x1D, 0x1B]);
    let inset_rgb = srgb_or(pal.inset, [0x0E, 0x12, 0x11]);
    let ink1_rgb = srgb_or(pal.ink_primary, [0xE5, 0xEC, 0xE9]);
    let ink2_rgb = srgb_or(pal.ink_secondary, [0xA6, 0xB4, 0xAE]);
    let ink3_rgb = srgb_or(pal.ink_tertiary, [0x75, 0x85, 0x7E]);
    let muted_rgb = srgb_or(pal.ink_muted, [0x50, 0x5E, 0x58]);
    let b_subtle_rgb = srgb_or(pal.border_subtle, [0x24, 0x2E, 0x2A]);
    let b_def_rgb = srgb_or(pal.border_default, [0x31, 0x3E, 0x39]);
    let b_emp_rgb = srgb_or(pal.border_emphasis, [0x49, 0x5B, 0x54]);
    let accent_rgb = srgb_or(snap.accent_hex, srgb_or(pal.accent, [0x74, 0xBC, 0xA4]));
    let pass_rgb = srgb_or(pal.pass, [0x5E, 0xBA, 0x8C]);
    let tension_rgb = srgb_or(pal.tension, [0xD9, 0x6E, 0x5E]);

    let progress = snap.progress.clamp(0.0, 1.0);
    let pct_int = (progress * 100.0).round() as u32;
    let elapsed_tenths = (snap.elapsed_sec.max(0.0) * 10.0).floor() as u32;

    // Responsive card sizing in logical px (safe even on compact windows like 640×480)
    let avail_w = (w / dpr - 32.0).max(260.0);
    let avail_h = (h / dpr - 32.0).max(220.0);
    let card_lw = 540.0_f32.min(avail_w);
    let pad_l = (28.0_f32).min(card_lw * 0.065);
    let header_h = 68.0_f32;
    let row_pitch = 30.0_f32;
    let stages_h = (snap.stages.len() as f32) * row_pitch;
    let footer_h = 34.0_f32;
    let desired_lh = 26.0 + header_h + 22.0 + 42.0 + 18.0 + stages_h + 16.0 + footer_h + 16.0;
    let card_lh = desired_lh.min(avail_h);
    let cw = (card_lw * dpr).round().max(128.0) as u32;
    let ch = (card_lh * dpr).round().max(128.0) as u32;
    let sx = cw as f32 / card_lw;
    let sy = ch as f32 / card_lh;

    let cx0 = ((w - cw as f32) * 0.5).floor();
    let cy0 = ((h - ch as f32) * 0.5).floor();
    let pad = pad_l * sx;
    let inner_w = cw as f32 - pad * 2.0;

    // Track geometry (shared between card rasterizer and live 60 FPS fill bar)
    let top_pad = 24.0 * sy;
    let emblem_size = (64.0 * dpr).round().clamp(56.0, 160.0) as u32;
    let emblem_y = top_pad + ((header_h * sy - emblem_size as f32) * 0.5).max(0.0);
    let prog_label_y = top_pad + header_h * sy + 18.0 * sy;
    let track_y = prog_label_y + 22.0 * sy;
    let track_h = (8.0 * sy).max(6.0);
    let stages_y = track_y + track_h + 20.0 * sy;
    let footer_sep_y = (ch as f32 - footer_h * sy - 10.0 * sy).max(stages_y + 8.0 * sy);

    let mut batch = OverlayDrawBatch::default();

    // 1. Fullscreen themed backdrop + calm architectural drafting grid + corner caliper ticks
    push_ov_rect(
        &mut batch.vertices,
        &mut batch.indices,
        0.0,
        0.0,
        w,
        h,
        rgba_scaled(canvas_rgb, 255, fade),
    );

    let grid_step = (48.0 * dpr).max(24.0);
    let grid_alpha = if pal.is_light { 72 } else { 58 };
    let grid_col = rgba_scaled(b_subtle_rgb, grid_alpha, fade);
    let ox = ((w * 0.5) % grid_step) - grid_step;
    let mut gx = ox;
    while gx < w {
        if gx >= 0.0 {
            push_ov_rect(
                &mut batch.vertices,
                &mut batch.indices,
                gx,
                0.0,
                gx + 1.0,
                h,
                grid_col,
            );
        }
        gx += grid_step;
    }
    let oy = ((h * 0.5) % grid_step) - grid_step;
    let mut gy = oy;
    while gy < h {
        if gy >= 0.0 {
            push_ov_rect(
                &mut batch.vertices,
                &mut batch.indices,
                0.0,
                gy,
                w,
                gy + 1.0,
                grid_col,
            );
        }
        gy += grid_step;
    }

    // Corner L-brackets evoking a drafting board frame
    let tick_m = 20.0 * dpr;
    let tick_len = 16.0 * dpr;
    let tick_t = (1.5 * dpr).max(1.0);
    let tick_col = rgba_scaled(b_def_rgb, 148, fade);
    if w > tick_m * 4.0 && h > tick_m * 4.0 {
        for &(tx, ty, dx, dy) in &[
            (tick_m, tick_m, 1.0, 1.0),
            (w - tick_m, tick_m, -1.0, 1.0),
            (tick_m, h - tick_m, 1.0, -1.0),
            (w - tick_m, h - tick_m, -1.0, -1.0),
        ] {
            let hx0 = tx.min(tx + dx * tick_len);
            let hx1 = tx.max(tx + dx * tick_len);
            let hy0 = if dy > 0.0 { ty } else { ty - tick_t };
            let vy0 = ty.min(ty + dy * tick_len);
            let vy1 = ty.max(ty + dy * tick_len);
            let vx0 = if dx > 0.0 { tx } else { tx - tick_t };
            push_ov_rect(
                &mut batch.vertices,
                &mut batch.indices,
                hx0,
                hy0,
                hx1,
                hy0 + tick_t,
                tick_col,
            );
            push_ov_rect(
                &mut batch.vertices,
                &mut batch.indices,
                vx0,
                vy0,
                vx0 + tick_t,
                vy1,
                tick_col,
            );
        }
    }

    let bg_idx_count = batch.indices.len() as u32;
    batch.cmds.push(OverlayDrawCmd {
        texture_id: 0,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: 0,
        index_count: bg_idx_count,
    });

    // 2. Cached Atelier Card texture
    let dpr_q = (dpr * 100.0).round() as u32;
    let card_hash = hash_startup_card(cw, ch, dpr_q, snap, accent_rgb, pct_int, elapsed_tenths);
    if cache.last_card_hash != card_hash || cache.card_size_px != [cw, ch] {
        let mut cv = Canvas2D::new(cw, ch);
        cv.clear(rgba(canvas_rgb, 0));

        let r = 12.0 * dpr;
        if pal.is_light {
            // Subtle 3-layer ring lift on Light Paper Technical per DESIGN.md §4
            let shadow_col = rgba(mix_rgb(canvas_rgb, [0x17, 0x1D, 0x1B], 0.14), 60);
            cv.fill_rounded_rect(
                0.0,
                2.0 * dpr,
                cw as f32,
                ch as f32 - 2.0 * dpr,
                r,
                shadow_col,
            );
        }
        cv.fill_rounded_rect(
            0.5,
            0.5,
            cw as f32 - 1.0,
            ch as f32 - 2.5,
            r,
            rgba(surface_rgb, 255),
        );
        cv.stroke_rounded_rect(
            [1.0, 1.0, cw as f32 - 2.0, ch as f32 - 4.0],
            r,
            (1.0 * dpr).max(1.0),
            rgba(b_def_rgb, 255),
        );

        // Header text (right of the live emblem slot)
        let text_x = pad + emblem_size as f32 + 18.0 * sx;
        let text_max_w = (cw as f32 - pad - text_x).max(40.0);
        let title_sz = 18.5 * sy;
        let sub_sz = 12.5 * sy;
        let title = truncate_to_width(fonts, title_sz, CanvasFont::Bold, snap.title, text_max_w);
        let sub = truncate_to_width(
            fonts,
            sub_sz,
            CanvasFont::Regular,
            snap.subtitle,
            text_max_w,
        );
        cv.draw_text(
            fonts,
            [text_x, top_pad + 12.0 * sy],
            title_sz,
            CanvasFont::Bold,
            &title,
            rgba(ink1_rgb, 255),
        );
        cv.draw_text(
            fonts,
            [text_x, top_pad + 37.0 * sy],
            sub_sz,
            CanvasFont::Regular,
            &sub,
            rgba(ink2_rgb, 255),
        );

        // Active status line & tabular mono percentage
        let pct_str = format!("{pct_int:3}%");
        let meta_sz = 12.5 * sy;
        let pct_w = Canvas2D::measure_text(fonts, meta_sz, CanvasFont::Mono, &pct_str);
        let active_max_w = (inner_w - pct_w - 14.0 * sx).max(40.0);
        let active_txt = truncate_to_width(
            fonts,
            meta_sz,
            CanvasFont::Regular,
            snap.active_detail,
            active_max_w,
        );
        cv.draw_text(
            fonts,
            [pad, prog_label_y],
            meta_sz,
            CanvasFont::Regular,
            &active_txt,
            rgba(ink1_rgb, 255),
        );
        cv.draw_text_right(
            fonts,
            [cw as f32 - pad, prog_label_y + 0.5 * sy],
            meta_sz,
            CanvasFont::Mono,
            &pct_str,
            rgba(accent_rgb, 255),
        );

        // Inset progress track well
        cv.fill_rounded_rect(
            pad,
            track_y,
            inner_w,
            track_h,
            track_h * 0.5,
            rgba(inset_rgb, 255),
        );
        cv.stroke_rounded_rect(
            [pad, track_y, inner_w, track_h],
            track_h * 0.5,
            (1.0 * dpr).max(1.0),
            rgba(b_subtle_rgb, 255),
        );

        // Subsystem checklist rows
        let row_label_sz = 12.5 * sy;
        let row_det_sz = 11.5 * sy;
        let row_limit_y = footer_sep_y - 10.0 * sy;
        for (idx, st) in snap.stages.iter().enumerate() {
            let ry = stages_y + (idx as f32) * row_pitch * sy;
            if ry + 16.0 * sy > row_limit_y {
                break;
            }
            let rcy = ry + 8.5 * sy;
            let icx = pad + 8.0 * sx;
            let ir = 5.5 * sy;

            match st.status {
                BootStageStatus::Done => {
                    cv.fill_circle(icx, rcy, ir, rgba(pass_rgb, 255));
                    let check_col = rgba(surface_rgb, 255);
                    let lw = (1.5 * sy).max(1.2);
                    cv.draw_line(
                        icx - ir * 0.48,
                        rcy + ir * 0.04,
                        icx - ir * 0.08,
                        rcy + ir * 0.44,
                        lw,
                        check_col,
                    );
                    cv.draw_line(
                        icx - ir * 0.08,
                        rcy + ir * 0.44,
                        icx + ir * 0.52,
                        rcy - ir * 0.36,
                        lw,
                        check_col,
                    );
                }
                BootStageStatus::Active => {
                    cv.stroke_rounded_rect(
                        [icx - ir, rcy - ir, ir * 2.0, ir * 2.0],
                        ir,
                        (1.4 * sy).max(1.1),
                        rgba(accent_rgb, 255),
                    );
                    cv.fill_circle(icx, rcy, ir * 0.44, rgba(accent_rgb, 255));
                }
                BootStageStatus::Pending => {
                    cv.stroke_rounded_rect(
                        [icx - ir, rcy - ir, ir * 2.0, ir * 2.0],
                        ir,
                        (1.2 * sy).max(1.0),
                        rgba(b_emp_rgb, 210),
                    );
                }
                BootStageStatus::Failed => {
                    cv.fill_circle(icx, rcy, ir, rgba(tension_rgb, 255));
                }
            }

            let label_col = match st.status {
                BootStageStatus::Done | BootStageStatus::Active => rgba(ink1_rgb, 255),
                BootStageStatus::Pending => rgba(ink3_rgb, 255),
                BootStageStatus::Failed => rgba(tension_rgb, 255),
            };
            let det_col = match st.status {
                BootStageStatus::Done => rgba(pass_rgb, 255),
                BootStageStatus::Active => rgba(accent_rgb, 255),
                BootStageStatus::Pending => rgba(muted_rgb, 255),
                BootStageStatus::Failed => rgba(tension_rgb, 255),
            };

            let det_max = inner_w * 0.44;
            let det_txt =
                truncate_to_width(fonts, row_det_sz, CanvasFont::Mono, &st.detail, det_max);
            let det_w = Canvas2D::measure_text(fonts, row_det_sz, CanvasFont::Mono, &det_txt);
            let lbl_x = pad + 24.0 * sx;
            let lbl_max = (cw as f32 - pad - det_w - 12.0 * sx - lbl_x).max(32.0);
            let lbl_txt =
                truncate_to_width(fonts, row_label_sz, CanvasFont::Regular, &st.label, lbl_max);

            cv.draw_text(
                fonts,
                [lbl_x, ry],
                row_label_sz,
                CanvasFont::Regular,
                &lbl_txt,
                label_col,
            );
            cv.draw_text_right(
                fonts,
                [cw as f32 - pad, ry + 1.0 * sy],
                row_det_sz,
                CanvasFont::Mono,
                &det_txt,
                det_col,
            );
        }

        // Footer divider & metadata
        cv.fill_rect(pad, footer_sep_y, inner_w, 1.0, rgba(b_subtle_rgb, 255));
        let foot_sz = 11.5 * sy;
        let foot_y = footer_sep_y + 11.0 * sy;
        let time_str = format!("{:.1} s", snap.elapsed_sec.max(0.0));
        let time_w = Canvas2D::measure_text(fonts, foot_sz, CanvasFont::Mono, &time_str);
        let gpu_label = if snap.adapter_name.trim().is_empty() {
            "DX12 Native".to_owned()
        } else {
            format!("DX12 · {}", snap.adapter_name.trim())
        };
        let gpu_txt = truncate_to_width(
            fonts,
            foot_sz,
            CanvasFont::Mono,
            &gpu_label,
            (inner_w - time_w - 14.0 * sx).max(32.0),
        );
        cv.draw_text(
            fonts,
            [pad, foot_y],
            foot_sz,
            CanvasFont::Mono,
            &gpu_txt,
            rgba(ink3_rgb, 255),
        );
        cv.draw_text_right(
            fonts,
            [cw as f32 - pad, foot_y],
            foot_sz,
            CanvasFont::Mono,
            &time_str,
            rgba(ink3_rgb, 255),
        );

        cache.last_card_hash = card_hash;
        cache.card_size_px = [cw, ch];
        batch.texture_updates.push(OverlayTextureUpdate {
            texture_id: cache.card_texture_id,
            width: cw,
            height: ch,
            rgba8: cv.pixels,
        });
    }

    let fade_tint = [255, 255, 255, scale_alpha(255, fade)];
    let card_off = batch.indices.len() as u32;
    push_ov_quad(
        &mut batch.vertices,
        &mut batch.indices,
        [
            [cx0, cy0],
            [cx0 + cw as f32, cy0],
            [cx0 + cw as f32, cy0 + ch as f32],
            [cx0, cy0 + ch as f32],
        ],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        fade_tint,
    );
    batch.cmds.push(OverlayDrawCmd {
        texture_id: cache.card_texture_id,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: card_off,
        index_count: 6,
    });

    // 3. Live 60 FPS progress bar fill (smooth glide with zero card re-rasterization)
    if progress > 0.002 {
        let inset = (1.5 * dpr).max(1.0);
        let fx0 = cx0 + pad + inset;
        let fy0 = cy0 + track_y + inset;
        let fy1 = cy0 + track_y + track_h - inset;
        let max_fw = (inner_w - inset * 2.0).max(0.0);
        let fw = (max_fw * progress).max((fy1 - fy0).min(max_fw));
        let fill_off = batch.indices.len() as u32;
        push_beveled_bar(
            &mut batch.vertices,
            &mut batch.indices,
            fx0,
            fy0,
            fx0 + fw,
            fy1,
            rgba_scaled(accent_rgb, 255, fade),
        );
        let fill_cnt = batch.indices.len() as u32 - fill_off;
        if fill_cnt > 0 {
            batch.cmds.push(OverlayDrawCmd {
                texture_id: 0,
                scissor_px: [0, 0, width_px, height_px],
                index_offset: fill_off,
                index_count: fill_cnt,
            });
        }
    }

    // 4. Live anti-aliased hourglass & progress-ring emblem
    let phase_q = if snap.reduced_motion {
        (progress * 200.0).round() as u32
    } else {
        (snap.elapsed_sec * 120.0).round() as u32
    };
    let emb_key = (emblem_size, phase_q, accent_rgb, snap.reduced_motion);
    if cache.last_emblem_key != Some(emb_key) {
        let emb_up = rasterize_hourglass_emblem(EmblemSpec {
            size_px: emblem_size,
            elapsed_sec: snap.elapsed_sec,
            progress: Some(progress),
            bg_rgb: surface_rgb,
            ink_rgb: ink1_rgb,
            accent_rgb,
            track_rgb: b_def_rgb,
            reduced_motion: snap.reduced_motion,
        });
        cache.last_emblem_key = Some(emb_key);
        batch.texture_updates.push(emb_up);
    }
    let ex0 = (cx0 + pad).round();
    let ey0 = (cy0 + emblem_y).round();
    let esz = emblem_size as f32;
    let emb_off = batch.indices.len() as u32;
    push_ov_quad(
        &mut batch.vertices,
        &mut batch.indices,
        [
            [ex0, ey0],
            [ex0 + esz, ey0],
            [ex0 + esz, ey0 + esz],
            [ex0, ey0 + esz],
        ],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        fade_tint,
    );
    batch.cmds.push(OverlayDrawCmd {
        texture_id: cache.emblem_texture_id,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: emb_off,
        index_count: 6,
    });

    batch
}

/// Builds a native DX12 `OverlayDrawBatch` for the Atelier in-app operation loader
/// (character rebuilds, preset switches, GLB/VRM export) using the active theme and accent.
#[must_use]
pub fn build_atelier_loader_overlay(
    width_px: u32,
    height_px: u32,
    dpi_scale: f32,
    reason: &str,
    style: LoaderThemeStyle<'_>,
    fonts: &StudioFontSet,
    cache: &mut LoaderTextureCache,
) -> OverlayDrawBatch {
    let w = width_px.max(1) as f32;
    let h = height_px.max(1) as f32;
    let dpr = dpi_scale.clamp(1.0, 3.0);
    let pal = StudioThemePalette::for_mode(style.theme);

    let frame_rgb = srgb_or(pal.frame, [0x0E, 0x12, 0x11]);
    let surface_rgb = srgb_or(pal.surface, [0x17, 0x1D, 0x1B]);
    let inset_rgb = srgb_or(pal.inset, [0x0E, 0x12, 0x11]);
    let ink1_rgb = srgb_or(pal.ink_primary, [0xE5, 0xEC, 0xE9]);
    let ink2_rgb = srgb_or(pal.ink_secondary, [0xA6, 0xB4, 0xAE]);
    let ink3_rgb = srgb_or(pal.ink_tertiary, [0x75, 0x85, 0x7E]);
    let b_subtle_rgb = srgb_or(pal.border_subtle, [0x24, 0x2E, 0x2A]);
    let b_def_rgb = srgb_or(pal.border_default, [0x31, 0x3E, 0x39]);
    let accent_rgb = srgb_or(style.accent_hex, srgb_or(pal.accent, [0x74, 0xBC, 0xA4]));

    let scrim_alpha = if pal.is_light { 158 } else { 184 };

    let mut batch = OverlayDrawBatch::default();

    // 1. Fullscreen dimmed themed scrim
    push_ov_rect(
        &mut batch.vertices,
        &mut batch.indices,
        0.0,
        0.0,
        w,
        h,
        rgba(frame_rgb, scrim_alpha),
    );
    let scrim_cnt = batch.indices.len() as u32;
    batch.cmds.push(OverlayDrawCmd {
        texture_id: 0,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: 0,
        index_count: scrim_cnt,
    });

    // 2. Centered compact Atelier card
    let card_lw = 408.0_f32.min((w / dpr - 32.0).max(240.0));
    let card_lh = 124.0_f32.min((h / dpr - 32.0).max(96.0));
    let cw = (card_lw * dpr).round().max(128.0) as u32;
    let ch = (card_lh * dpr).round().max(72.0) as u32;
    let sx = cw as f32 / card_lw;
    let sy = ch as f32 / card_lh;
    let cx0 = ((w - cw as f32) * 0.5).floor();
    let cy0 = ((h - ch as f32) * 0.5).floor();

    let pad_x = 20.0 * sx;
    let emblem_sz = (60.0 * dpr).round().clamp(56.0, 128.0) as u32;
    let emblem_y = ((ch as f32 - 14.0 * sy - emblem_sz as f32) * 0.5).max(8.0 * sy);
    let track_y = ch as f32 - 18.0 * sy;
    let track_h = (5.0 * sy).max(4.0);
    let track_w = cw as f32 - pad_x * 2.0;

    let heading = match style.language {
        UiLanguage::Ru => "Выполняется операция",
        UiLanguage::En => "Processing",
    };
    let clean_reason = if reason.trim().is_empty() {
        match style.language {
            UiLanguage::Ru => "Обновление сцены…",
            UiLanguage::En => "Updating scene…",
        }
    } else {
        reason.trim()
    };
    let elapsed_tenths = (style.elapsed_sec.max(0.0) * 10.0).floor() as u32;
    let mut hasher = DefaultHasher::new();
    cw.hash(&mut hasher);
    ch.hash(&mut hasher);
    (style.theme as u8).hash(&mut hasher);
    accent_rgb.hash(&mut hasher);
    heading.hash(&mut hasher);
    clean_reason.hash(&mut hasher);
    elapsed_tenths.hash(&mut hasher);
    let card_hash = hasher.finish();

    if cache.last_card_hash != card_hash {
        let mut cv = Canvas2D::new(cw, ch);
        cv.clear(rgba(frame_rgb, 0));
        let r = 12.0 * dpr;
        cv.fill_rounded_rect(
            0.5,
            0.5,
            cw as f32 - 1.0,
            ch as f32 - 1.0,
            r,
            rgba(surface_rgb, 252),
        );
        cv.stroke_rounded_rect(
            [1.0, 1.0, cw as f32 - 2.0, ch as f32 - 2.0],
            r,
            (1.0 * dpr).max(1.0),
            rgba(b_def_rgb, 255),
        );

        let tx = pad_x + emblem_sz as f32 + 16.0 * sx;
        let time_str = format!("{:.1} s", style.elapsed_sec.max(0.0));
        let time_sz = 11.5 * sy;
        let time_w = Canvas2D::measure_text(fonts, time_sz, CanvasFont::Mono, &time_str);
        let head_sz = 14.5 * sy;
        let body_sz = 12.5 * sy;
        let head_txt = truncate_to_width(
            fonts,
            head_sz,
            CanvasFont::Bold,
            heading,
            (cw as f32 - pad_x - time_w - 10.0 * sx - tx).max(32.0),
        );
        let body_txt = truncate_to_width(
            fonts,
            body_sz,
            CanvasFont::Regular,
            clean_reason,
            (cw as f32 - pad_x - tx).max(32.0),
        );
        let text_top = emblem_y + (emblem_sz as f32 - 38.0 * sy) * 0.5;
        cv.draw_text(
            fonts,
            [tx, text_top],
            head_sz,
            CanvasFont::Bold,
            &head_txt,
            rgba(ink1_rgb, 255),
        );
        cv.draw_text_right(
            fonts,
            [cw as f32 - pad_x, text_top + 2.0 * sy],
            time_sz,
            CanvasFont::Mono,
            &time_str,
            rgba(ink3_rgb, 255),
        );
        cv.draw_text(
            fonts,
            [tx, text_top + 22.0 * sy],
            body_sz,
            CanvasFont::Regular,
            &body_txt,
            rgba(ink2_rgb, 255),
        );

        // Indeterminate progress track well
        cv.fill_rounded_rect(
            pad_x,
            track_y,
            track_w,
            track_h,
            track_h * 0.5,
            rgba(inset_rgb, 255),
        );
        cv.stroke_rounded_rect(
            [pad_x, track_y, track_w, track_h],
            track_h * 0.5,
            (1.0 * dpr).max(1.0),
            rgba(b_subtle_rgb, 255),
        );

        cache.last_card_hash = card_hash;
        cache.card_size_px = [cw as f32, ch as f32];
        batch.texture_updates.push(OverlayTextureUpdate {
            texture_id: cache.texture_id,
            width: cw,
            height: ch,
            rgba8: cv.pixels,
        });
    }

    let card_off = batch.indices.len() as u32;
    push_ov_quad(
        &mut batch.vertices,
        &mut batch.indices,
        [
            [cx0, cy0],
            [cx0 + cw as f32, cy0],
            [cx0 + cw as f32, cy0 + ch as f32],
            [cx0, cy0 + ch as f32],
        ],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        [255, 255, 255, 255],
    );
    batch.cmds.push(OverlayDrawCmd {
        texture_id: cache.texture_id,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: card_off,
        index_count: 6,
    });

    // 3. Smooth indeterminate accent bar along bottom track
    let seg_w = track_w * 0.34;
    let bar_x = if style.reduced_motion {
        cx0 + pad_x + (track_w - seg_w) * 0.5
    } else {
        let phase = (style.elapsed_sec * 0.85).rem_euclid(1.0);
        let travel = (track_w - seg_w).max(0.0);
        let u = 0.5 - 0.5 * (phase * TAU).cos();
        cx0 + pad_x + u * travel
    };
    let bar_off = batch.indices.len() as u32;
    let inset = (1.0 * dpr).max(0.5);
    push_beveled_bar(
        &mut batch.vertices,
        &mut batch.indices,
        bar_x + inset,
        cy0 + track_y + inset,
        bar_x + seg_w - inset,
        cy0 + track_y + track_h - inset,
        rgba(accent_rgb, 255),
    );
    let bar_cnt = batch.indices.len() as u32 - bar_off;
    if bar_cnt > 0 {
        batch.cmds.push(OverlayDrawCmd {
            texture_id: 0,
            scissor_px: [0, 0, width_px, height_px],
            index_offset: bar_off,
            index_count: bar_cnt,
        });
    }

    // 4. Anti-aliased hourglass & indeterminate ring emblem
    let phase_q = if style.reduced_motion {
        0
    } else {
        (style.elapsed_sec * 120.0).round() as u32
    };
    let emb_key = (emblem_sz, phase_q, accent_rgb, style.reduced_motion);
    if cache.last_emblem_key != Some(emb_key) {
        let emb_up = rasterize_hourglass_emblem(EmblemSpec {
            size_px: emblem_sz,
            elapsed_sec: style.elapsed_sec,
            progress: None,
            bg_rgb: surface_rgb,
            ink_rgb: ink1_rgb,
            accent_rgb,
            track_rgb: b_def_rgb,
            reduced_motion: style.reduced_motion,
        });
        cache.last_emblem_key = Some(emb_key);
        batch.texture_updates.push(emb_up);
    }
    let ex0 = (cx0 + pad_x).round();
    let ey0 = (cy0 + emblem_y).round();
    let esz = emblem_sz as f32;
    let emb_off = batch.indices.len() as u32;
    push_ov_quad(
        &mut batch.vertices,
        &mut batch.indices,
        [
            [ex0, ey0],
            [ex0 + esz, ey0],
            [ex0 + esz, ey0 + esz],
            [ex0, ey0 + esz],
        ],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        [255, 255, 255, 255],
    );
    batch.cmds.push(OverlayDrawCmd {
        texture_id: cache.emblem_texture_id,
        scissor_px: [0, 0, width_px, height_px],
        index_offset: emb_off,
        index_count: 6,
    });

    batch
}

/// Builds a native DX12 `OverlayDrawBatch` for the Atelier in-app loader using the default Dark Verdigris theme.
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
    let style = LoaderThemeStyle {
        elapsed_sec,
        ..LoaderThemeStyle::default()
    };
    build_atelier_loader_overlay(width_px, height_px, dpi_scale, reason, style, fonts, cache)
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

    #[test]
    fn startup_loader_renders_all_themes_sizes_and_caches_card() {
        let fonts = StudioFontSet::load_system();
        let stages = vec![
            BootStageItem {
                label: "DirectX 12 и окно".to_owned(),
                detail: "Готово".to_owned(),
                status: BootStageStatus::Done,
            },
            BootStageItem {
                label: "Шейдеры HLSL SM 5.1".to_owned(),
                detail: "28 / 42".to_owned(),
                status: BootStageStatus::Active,
            },
            BootStageItem {
                label: "Процедурные текстуры и IBL".to_owned(),
                detail: "Генерация...".to_owned(),
                status: BootStageStatus::Active,
            },
            BootStageItem {
                label: "Скульпт-модели ABCS".to_owned(),
                detail: "female / male".to_owned(),
                status: BootStageStatus::Active,
            },
            BootStageItem {
                label: "Конвейер DX12 и VRAM".to_owned(),
                detail: "Ожидание".to_owned(),
                status: BootStageStatus::Pending,
            },
        ];

        for theme in StudioThemeMode::ALL {
            let clear = startup_loader_clear_srgb(theme);
            assert!(clear
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
            let mut cache = StartupLoaderCache::default();
            let snap = StartupLoaderSnapshot {
                title: "AnatomicBodyCreatorStudio",
                subtitle: "Загрузка движка и ресурсов",
                active_detail: "Компиляция шейдеров HLSL...",
                progress: 0.64,
                stages: &stages,
                adapter_name: "NVIDIA GeForce RTX 2060 SUPER",
                elapsed_sec: 1.42,
                theme,
                accent_hex: StudioThemePalette::for_mode(theme).accent,
                reduced_motion: false,
                fade_alpha: 1.0,
            };
            let b1 = build_startup_loader_overlay(1440, 900, 1.0, &snap, &fonts, &mut cache);
            assert!(!b1.vertices.is_empty());
            assert!(b1
                .texture_updates
                .iter()
                .any(|u| u.texture_id == TEX_STARTUP_LOADER_CARD));
            assert!(b1
                .texture_updates
                .iter()
                .any(|u| u.texture_id == TEX_LOADER_EMBLEM));
            for up in &b1.texture_updates {
                assert_eq!(up.rgba8.len(), (up.width * up.height * 4) as usize);
            }

            // Second frame with identical card state & moved animation timestamp skips card re-raster.
            let mut snap2 = snap;
            snap2.elapsed_sec = 1.45;
            let b2 = build_startup_loader_overlay(1440, 900, 1.0, &snap2, &fonts, &mut cache);
            assert!(!b2
                .texture_updates
                .iter()
                .any(|u| u.texture_id == TEX_STARTUP_LOADER_CARD));
            assert!(b2
                .texture_updates
                .iter()
                .any(|u| u.texture_id == TEX_LOADER_EMBLEM));

            // Compact & HiDPI viewports stay valid.
            let b_small = build_startup_loader_overlay(640, 480, 1.0, &snap, &fonts, &mut cache);
            assert!(!b_small.cmds.is_empty());
            let b_hidpi = build_startup_loader_overlay(2560, 1440, 2.0, &snap, &fonts, &mut cache);
            assert!(!b_hidpi.cmds.is_empty());
        }

        // Faded-out snapshot produces empty batch.
        let mut cache = StartupLoaderCache::default();
        let gone = StartupLoaderSnapshot {
            title: "Studio",
            subtitle: "Boot",
            active_detail: "Ready",
            progress: 1.0,
            stages: &stages,
            adapter_name: "DX12",
            elapsed_sec: 2.0,
            theme: StudioThemeMode::Dark,
            accent_hex: "#74BCA4",
            reduced_motion: true,
            fade_alpha: 0.0,
        };
        let empty = build_startup_loader_overlay(1440, 900, 1.0, &gone, &fonts, &mut cache);
        assert!(empty.cmds.is_empty());
        assert!(empty.texture_updates.is_empty());
    }

    #[test]
    fn atelier_inapp_loader_builds_valid_card_and_emblem() {
        let fonts = StudioFontSet::load_system();
        let mut cache = LoaderTextureCache::default();
        let batch = build_hourglass_loader_overlay(
            1280,
            720,
            1.25,
            0.75,
            "Загрузка модели Female...",
            &fonts,
            &mut cache,
        );
        assert!(batch.cmds.len() >= 4);
        assert!(batch
            .texture_updates
            .iter()
            .any(|u| u.texture_id == TEX_INAPP_LOADER_CARD));
        assert!(batch
            .texture_updates
            .iter()
            .any(|u| u.texture_id == TEX_LOADER_EMBLEM));
        for up in &batch.texture_updates {
            assert_eq!(up.rgba8.len(), (up.width * up.height * 4) as usize);
        }
    }
}
