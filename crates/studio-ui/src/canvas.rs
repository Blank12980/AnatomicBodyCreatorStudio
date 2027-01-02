use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasFont {
    Regular,
    Bold,
    Mono,
}

/// Loaded Windows system Cyrillic TTF fonts rasterized via pure-Rust `ab_glyph`.
pub struct StudioFontSet {
    regular: Option<FontArc>,
    bold: Option<FontArc>,
    mono: Option<FontArc>,
}

impl Default for StudioFontSet {
    fn default() -> Self {
        Self::load_system()
    }
}

impl StudioFontSet {
    #[must_use]
    pub fn load_system() -> Self {
        let regular = load_first_font(&[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ]);
        let bold = load_first_font(&[
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ])
        .or_else(|| regular.clone());
        let mono = load_first_font(&[
            r"C:\Windows\Fonts\consolab.ttf",
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\cour.ttf",
        ])
        .or_else(|| regular.clone());
        Self {
            regular,
            bold,
            mono,
        }
    }

    fn pick(&self, kind: CanvasFont) -> Option<&FontArc> {
        match kind {
            CanvasFont::Regular => self.regular.as_ref(),
            CanvasFont::Bold => self.bold.as_ref(),
            CanvasFont::Mono => self.mono.as_ref(),
        }
    }
}

fn load_first_font(candidates: &[&str]) -> Option<FontArc> {
    for path in candidates {
        if let Ok(bytes) = fs::read(Path::new(path)) {
            if let Ok(font) = FontArc::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

/// Software straight-RGBA8 sRGB vector canvas used to render HiDPI Cyrillic diegetic 3D UI screens.
pub struct Canvas2D {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Canvas2D {
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            pixels: vec![0u8; (w * h * 4) as usize],
        }
    }

    pub fn clear(&mut self, rgba: [u8; 4]) {
        for chunk in self.pixels.chunks_exact_mut(4) {
            chunk.copy_from_slice(&rgba);
        }
    }

    #[inline]
    fn blend_px_unchecked(&mut self, idx: usize, rgba: [u8; 4], sa_u8: u32) {
        if sa_u8 == 0 {
            return;
        }
        if sa_u8 >= 255 {
            self.pixels[idx] = rgba[0];
            self.pixels[idx + 1] = rgba[1];
            self.pixels[idx + 2] = rgba[2];
            self.pixels[idx + 3] = 255;
            return;
        }
        let da_u8 = u32::from(self.pixels[idx + 3]);
        if da_u8 == 255 {
            let inv = 255 - sa_u8;
            self.pixels[idx] =
                ((u32::from(rgba[0]) * sa_u8 + u32::from(self.pixels[idx]) * inv + 127) / 255)
                    as u8;
            self.pixels[idx + 1] =
                ((u32::from(rgba[1]) * sa_u8 + u32::from(self.pixels[idx + 1]) * inv + 127) / 255)
                    as u8;
            self.pixels[idx + 2] =
                ((u32::from(rgba[2]) * sa_u8 + u32::from(self.pixels[idx + 2]) * inv + 127) / 255)
                    as u8;
            self.pixels[idx + 3] = 255;
            return;
        }
        let sa = sa_u8 as f32 / 255.0;
        let da = da_u8 as f32 / 255.0;
        let inv_sa = 1.0 - sa;
        let out_a = sa + da * inv_sa;
        if out_a <= 1e-4 {
            return;
        }
        let inv_oa = 1.0 / out_a;
        let out_r = (f32::from(rgba[0]) * sa + f32::from(self.pixels[idx]) * da * inv_sa) * inv_oa;
        let out_g =
            (f32::from(rgba[1]) * sa + f32::from(self.pixels[idx + 1]) * da * inv_sa) * inv_oa;
        let out_b =
            (f32::from(rgba[2]) * sa + f32::from(self.pixels[idx + 2]) * da * inv_sa) * inv_oa;
        self.pixels[idx] = out_r.round().clamp(0.0, 255.0) as u8;
        self.pixels[idx + 1] = out_g.round().clamp(0.0, 255.0) as u8;
        self.pixels[idx + 2] = out_b.round().clamp(0.0, 255.0) as u8;
        self.pixels[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, rgba: [u8; 4], cov: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        if cov <= 0.004 || rgba[3] == 0 {
            return;
        }
        let idx = ((y as u32 * self.width + x as u32) * 4) as usize;
        if rgba[3] == 255 && cov >= 0.996 {
            self.pixels[idx] = rgba[0];
            self.pixels[idx + 1] = rgba[1];
            self.pixels[idx + 2] = rgba[2];
            self.pixels[idx + 3] = 255;
            return;
        }
        let cov_u8 = (cov.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        let sa_u8 = (u32::from(rgba[3]) * cov_u8 + 127) / 255;
        self.blend_px_unchecked(idx, rgba, sa_u8);
    }

    #[inline]
    fn fill_row_solid(&mut self, py: i32, x0: i32, x1: i32, rgba: [u8; 4]) {
        if py < 0 || py >= self.height as i32 || x1 <= x0 || rgba[3] == 0 {
            return;
        }
        let sx = x0.max(0) as usize;
        let ex = x1.min(self.width as i32) as usize;
        if ex <= sx {
            return;
        }
        let row_off = (py as usize) * (self.width as usize) * 4;
        if rgba[3] == 255 {
            for px in self.pixels[row_off + sx * 4..row_off + ex * 4].chunks_exact_mut(4) {
                px.copy_from_slice(&rgba);
            }
            return;
        }
        let sa_u8 = u32::from(rgba[3]);
        for x in sx..ex {
            self.blend_px_unchecked(row_off + x * 4, rgba, sa_u8);
        }
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: [u8; 4]) {
        let x0 = x.floor().max(0.0) as i32;
        let y0 = y.floor().max(0.0) as i32;
        let x1 = (x + w).ceil().min(self.width as f32) as i32;
        let y1 = (y + h).ceil().min(self.height as f32) as i32;
        for py in y0..y1 {
            self.fill_row_solid(py, x0, x1, rgba);
        }
    }

    pub fn fill_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        rgba: [u8; 4],
    ) {
        self.fill_rounded_rect_vgrad([x, y, w, h], radius, rgba, rgba);
    }

    pub fn fill_rounded_rect_vgrad(
        &mut self,
        rect: [f32; 4],
        radius: f32,
        top_rgba: [u8; 4],
        bot_rgba: [u8; 4],
    ) {
        let [x, y, w, h] = rect;
        if w <= 0.0 || h <= 0.0 || (top_rgba[3] == 0 && bot_rgba[3] == 0) {
            return;
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = (w * 0.5 - r).max(0.0);
        let hy = (h * 0.5 - r).max(0.0);

        let x0 = (x - 1.5).floor().max(0.0) as i32;
        let y0 = (y - 1.5).floor().max(0.0) as i32;
        let x1 = (x + w + 1.5).ceil().min(self.width as f32) as i32;
        let y1 = (y + h + 1.5).ceil().min(self.height as f32) as i32;
        let same_col = top_rgba == bot_rgba;

        // Interior x/y spans guaranteed strictly inside SDF <= -0.5 (full coverage, zero sqrt!)
        let ix0 = (cx - hx + 0.5).ceil().clamp(x0 as f32, x1 as f32) as i32;
        let ix1 = (cx + hx - 0.5).floor().clamp(ix0 as f32, x1 as f32) as i32;
        let iy0 = (cy - hy + 0.5).ceil().clamp(y0 as f32, y1 as f32) as i32;
        let iy1 = (cy + hy - 0.5).floor().clamp(iy0 as f32, y1 as f32) as i32;
        let fx0 = (x + 0.5).ceil().clamp(x0 as f32, x1 as f32) as i32;
        let fx1 = (x + w - 0.5).floor().clamp(fx0 as f32, x1 as f32) as i32;
        let fy0 = (y + 0.5).ceil().clamp(y0 as f32, y1 as f32) as i32;
        let fy1 = (y + h - 0.5).floor().clamp(fy0 as f32, y1 as f32) as i32;

        for py in y0..y1 {
            let col = if same_col {
                top_rgba
            } else {
                let t = ((py as f32 + 0.5 - y) / h).clamp(0.0, 1.0);
                [
                    lerp_u8(top_rgba[0], bot_rgba[0], t),
                    lerp_u8(top_rgba[1], bot_rgba[1], t),
                    lerp_u8(top_rgba[2], bot_rgba[2], t),
                    lerp_u8(top_rgba[3], bot_rgba[3], t),
                ]
            };
            let fy = (py as f32 + 0.5) - cy;
            let qy = fy.abs() - hy;
            let in_full_y = py >= fy0 && py < fy1;
            let is_mid_y = py >= iy0 && py < iy1;
            let (row_mid_l, row_mid_r) = if is_mid_y {
                (fx0, fx1)
            } else if in_full_y {
                (ix0, ix1)
            } else {
                (0, 0)
            };

            if row_mid_r > row_mid_l {
                for px in x0..row_mid_l {
                    let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let sdf = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r;
                    if sdf < 0.75 {
                        self.blend_px(px, py, col, (0.5 - sdf).clamp(0.0, 1.0));
                    }
                }
                self.fill_row_solid(py, row_mid_l, row_mid_r, col);
                for px in row_mid_r..x1 {
                    let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let sdf = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r;
                    if sdf < 0.75 {
                        self.blend_px(px, py, col, (0.5 - sdf).clamp(0.0, 1.0));
                    }
                }
            } else {
                for px in x0..x1 {
                    let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let sdf = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r;
                    if sdf < 0.75 {
                        self.blend_px(px, py, col, (0.5 - sdf).clamp(0.0, 1.0));
                    }
                }
            }
        }
    }

    pub fn stroke_rounded_rect(
        &mut self,
        rect: [f32; 4],
        radius: f32,
        thickness: f32,
        rgba: [u8; 4],
    ) {
        let [x, y, w, h] = rect;
        if w <= 0.0 || h <= 0.0 || thickness <= 0.0 || rgba[3] == 0 {
            return;
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = (w * 0.5 - r).max(0.0);
        let hy = (h * 0.5 - r).max(0.0);
        let half_t = thickness * 0.5;
        let pad = half_t + 1.5;

        let x0 = (x - pad).floor().max(0.0) as i32;
        let y0 = (y - pad).floor().max(0.0) as i32;
        let x1 = (x + w + pad).ceil().min(self.width as f32) as i32;
        let y1 = (y + h + pad).ceil().min(self.height as f32) as i32;

        // Inner empty hole guaranteed strictly outside the stroke ring (skip ~98% of interior pixels)
        let hole_x0 = (x + pad).ceil().clamp(x0 as f32, x1 as f32) as i32;
        let hole_x1 = (x + w - pad).floor().clamp(hole_x0 as f32, x1 as f32) as i32;
        let inner_x0 = (x + r + pad).ceil().clamp(hole_x0 as f32, x1 as f32) as i32;
        let inner_x1 = (x + w - r - pad).floor().clamp(inner_x0 as f32, x1 as f32) as i32;
        let hole_y0 = (y + pad).ceil().clamp(y0 as f32, y1 as f32) as i32;
        let hole_y1 = (y + h - pad).floor().clamp(hole_y0 as f32, y1 as f32) as i32;
        let corn_y0 = (cy - hy + 0.5).ceil().clamp(y0 as f32, y1 as f32) as i32;
        let corn_y1 = (cy + hy - 0.5).floor().clamp(corn_y0 as f32, y1 as f32) as i32;

        for py in y0..y1 {
            let fy = (py as f32 + 0.5) - cy;
            let qy = fy.abs() - hy;
            let in_hole_y = py >= hole_y0 && py < hole_y1;
            let in_vert_band = py >= corn_y0 && py < corn_y1;
            let (skip_l, skip_r) = if in_hole_y && in_vert_band {
                (hole_x0, hole_x1)
            } else if in_hole_y {
                (inner_x0, inner_x1)
            } else {
                (0, 0)
            };

            if skip_r > skip_l {
                for px in x0..skip_l {
                    let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let d = ((ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r).abs() - half_t;
                    if d < 0.75 {
                        self.blend_px(px, py, rgba, (0.5 - d).clamp(0.0, 1.0));
                    }
                }
                for px in skip_r..x1 {
                    let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let d = ((ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r).abs() - half_t;
                    if d < 0.75 {
                        self.blend_px(px, py, rgba, (0.5 - d).clamp(0.0, 1.0));
                    }
                }
            } else {
                for px in x0..x1 {
                    let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let d = ((ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r).abs() - half_t;
                    if d < 0.75 {
                        self.blend_px(px, py, rgba, (0.5 - d).clamp(0.0, 1.0));
                    }
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, rgba: [u8; 4]) {
        if r <= 0.0 {
            return;
        }
        let x0 = (cx - r - 1.5).floor().max(0.0) as i32;
        let y0 = (cy - r - 1.5).floor().max(0.0) as i32;
        let x1 = (cx + r + 1.5).ceil().min(self.width as f32) as i32;
        let y1 = (cy + r + 1.5).ceil().min(self.height as f32) as i32;
        for py in y0..y1 {
            let dy = (py as f32 + 0.5) - cy;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5) - cx;
                let sdf = (dx * dx + dy * dy).sqrt() - r;
                if sdf < 0.75 {
                    self.blend_px(px, py, rgba, (0.5 - sdf).clamp(0.0, 1.0));
                }
            }
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, rgba: [u8; 4]) {
        let half = width * 0.5;
        let bx0 = (x0.min(x1) - half - 1.5).floor().max(0.0) as i32;
        let by0 = (y0.min(y1) - half - 1.5).floor().max(0.0) as i32;
        let bx1 = (x0.max(x1) + half + 1.5).ceil().min(self.width as f32) as i32;
        let by1 = (y0.max(y1) + half + 1.5).ceil().min(self.height as f32) as i32;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let l2 = (vx * vx + vy * vy).max(1e-6);
        for py in by0..by1 {
            for px in bx0..bx1 {
                let wx = (px as f32 + 0.5) - x0;
                let wy = (py as f32 + 0.5) - y0;
                let t = ((wx * vx + wy * vy) / l2).clamp(0.0, 1.0);
                let dx = wx - vx * t;
                let dy = wy - vy * t;
                let d = (dx * dx + dy * dy).sqrt() - half;
                if d < 0.75 {
                    self.blend_px(px, py, rgba, (0.5 - d).clamp(0.0, 1.0));
                }
            }
        }
    }

    #[must_use]
    pub fn measure_text(fonts: &StudioFontSet, size_px: f32, kind: CanvasFont, text: &str) -> f32 {
        let Some(font) = fonts.pick(kind) else {
            return (text.chars().count() as f32) * size_px * 0.55;
        };
        let sf = font.as_scaled(PxScale::from(size_px));
        let mut width = 0.0_f32;
        let mut prev = None;
        for ch in text.chars() {
            let gid = sf.glyph_id(ch);
            if let Some(p) = prev {
                width += sf.kern(p, gid);
            }
            width += sf.h_advance(gid);
            prev = Some(gid);
        }
        width
    }

    /// Draws UTF-8 text (including Cyrillic) with vertical center aligned near `pos[1] + size_px * 0.5`.
    pub fn draw_text(
        &mut self,
        fonts: &StudioFontSet,
        pos: [f32; 2],
        size_px: f32,
        kind: CanvasFont,
        text: &str,
        rgba: [u8; 4],
    ) {
        let [x, y_top] = pos;
        let Some(font) = fonts.pick(kind) else {
            return;
        };
        let sf = font.as_scaled(PxScale::from(size_px));
        let baseline_y = y_top + sf.ascent();
        let mut pen_x = x;
        if rgba[3] == 0 {
            return;
        }
        let alpha_u32 = u32::from(rgba[3]);
        let w_i = self.width as i32;
        let h_i = self.height as i32;
        let mut prev = None;
        for ch in text.chars() {
            let gid = sf.glyph_id(ch);
            if let Some(p) = prev {
                pen_x += sf.kern(p, gid);
            }
            let glyph = gid.with_scale_and_position(
                PxScale::from(size_px),
                ab_glyph::point(pen_x, baseline_y),
            );
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                let bx = bounds.min.x.round() as i32;
                let by = bounds.min.y.round() as i32;
                outlined.draw(|gx, gy, cov| {
                    if cov <= 0.004 {
                        return;
                    }
                    let px = bx + gx as i32;
                    let py = by + gy as i32;
                    if px >= 0 && py >= 0 && px < w_i && py < h_i {
                        let idx = ((py as u32 * self.width + px as u32) * 4) as usize;
                        let cov_u8 = (cov.min(1.0) * 255.0 + 0.5) as u32;
                        let sa_u8 = (alpha_u32 * cov_u8 + 127) / 255;
                        self.blend_px_unchecked(idx, rgba, sa_u8);
                    }
                });
            }
            pen_x += sf.h_advance(gid);
            prev = Some(gid);
        }
    }

    pub fn draw_text_centered(
        &mut self,
        fonts: &StudioFontSet,
        center: [f32; 2],
        size_px: f32,
        kind: CanvasFont,
        text: &str,
        rgba: [u8; 4],
    ) {
        let [cx, cy] = center;
        let tw = Self::measure_text(fonts, size_px, kind, text);
        let top = cy - size_px * 0.62;
        self.draw_text(fonts, [cx - tw * 0.5, top], size_px, kind, text, rgba);
    }

    pub fn draw_text_right(
        &mut self,
        fonts: &StudioFontSet,
        right_top: [f32; 2],
        size_px: f32,
        kind: CanvasFont,
        text: &str,
        rgba: [u8; 4],
    ) {
        let [right_x, y_top] = right_top;
        let tw = Self::measure_text(fonts, size_px, kind, text);
        self.draw_text(fonts, [right_x - tw, y_top], size_px, kind, text, rgba);
    }
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ref_blend_px(dst: &mut [u8; 4], rgba: [u8; 4], cov: f32) {
        let sa = (f32::from(rgba[3]) / 255.0) * cov.clamp(0.0, 1.0);
        if sa <= 0.002 {
            return;
        }
        let da = f32::from(dst[3]) / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-4 {
            return;
        }
        for c in 0..3 {
            let sr = f32::from(rgba[c]) / 255.0;
            let dr = f32::from(dst[c]) / 255.0;
            dst[c] = ((sr * sa + dr * da * (1.0 - sa)) / out_a * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    #[test]
    fn fast_rounded_rect_and_stroke_match_reference() {
        type RectCase = ([f32; 4], f32, [u8; 4], [u8; 4], bool);
        let cases: &[RectCase] = &[
            (
                [4.0, 4.0, 56.0, 40.0],
                10.0,
                [20, 40, 80, 255],
                [20, 40, 80, 255],
                false,
            ),
            (
                [4.0, 4.0, 56.0, 40.0],
                12.0,
                [240, 220, 180, 210],
                [100, 120, 200, 235],
                false,
            ),
            (
                [-4.0, -3.0, 40.0, 32.0],
                0.0,
                [200, 50, 90, 180],
                [200, 50, 90, 180],
                false,
            ),
            (
                [6.0, 6.0, 52.0, 36.0],
                10.0,
                [220, 230, 240, 255],
                [220, 230, 240, 255],
                true,
            ),
            (
                [6.0, 6.0, 52.0, 36.0],
                10.0,
                [80, 180, 140, 160],
                [80, 180, 140, 160],
                true,
            ),
        ];
        for &(rect, radius, top, bot, is_stroke) in cases {
            let mut fast = Canvas2D::new(64, 48);
            let mut slow = Canvas2D::new(64, 48);
            fast.clear([18, 22, 28, 255]);
            slow.clear([18, 22, 28, 255]);
            let [x, y, w, h] = rect;
            let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let hx = (w * 0.5 - r).max(0.0);
            let hy = (h * 0.5 - r).max(0.0);

            if is_stroke {
                fast.stroke_rounded_rect(rect, radius, 2.5, top);
                for py in 0..48 {
                    for px in 0..64 {
                        let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                        let qy = ((py as f32 + 0.5) - cy).abs() - hy;
                        let sdf = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                            + qx.max(qy).min(0.0)
                            - r;
                        let d = sdf.abs() - 1.25;
                        if d < 0.75 {
                            let idx = (py * 64 + px) * 4;
                            let mut p: [u8; 4] = slow.pixels[idx..idx + 4].try_into().unwrap();
                            ref_blend_px(&mut p, top, (0.5 - d).clamp(0.0, 1.0));
                            slow.pixels[idx..idx + 4].copy_from_slice(&p);
                        }
                    }
                }
            } else {
                fast.fill_rounded_rect_vgrad(rect, radius, top, bot);
                for py in 0..48 {
                    let t = ((py as f32 + 0.5 - y) / h).clamp(0.0, 1.0);
                    let col = [
                        lerp_u8(top[0], bot[0], t),
                        lerp_u8(top[1], bot[1], t),
                        lerp_u8(top[2], bot[2], t),
                        lerp_u8(top[3], bot[3], t),
                    ];
                    for px in 0..64 {
                        let qx = ((px as f32 + 0.5) - cx).abs() - hx;
                        let qy = ((py as f32 + 0.5) - cy).abs() - hy;
                        let sdf = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                            + qx.max(qy).min(0.0)
                            - r;
                        if sdf < 0.75 {
                            let idx = (py * 64 + px) * 4;
                            let mut p: [u8; 4] = slow.pixels[idx..idx + 4].try_into().unwrap();
                            ref_blend_px(&mut p, col, (0.5 - sdf).clamp(0.0, 1.0));
                            slow.pixels[idx..idx + 4].copy_from_slice(&p);
                        }
                    }
                }
            }

            let mut max_diff = 0i32;
            for (a, b) in fast.pixels.iter().zip(slow.pixels.iter()) {
                max_diff = max_diff.max((i32::from(*a) - i32::from(*b)).abs());
            }
            assert!(
                max_diff <= 1,
                "max channel diff {max_diff} exceeded 1 for rect={rect:?} stroke={is_stroke}"
            );
        }
    }
}
