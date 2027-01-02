//! A small anti-aliased vector painter. Colours are blended in display space,
//! like in a paint program, so the stored bytes are exactly what was drawn.
use super::super::Vec2;
use studio_math::color;

pub type Ink = [f32; 4];

/// Opaque display colour from `0xRRGGBB`.
pub const fn hex(rgb: u32) -> Ink {
    [
        ((rgb >> 16) & 255) as f32 / 255.,
        ((rgb >> 8) & 255) as f32 / 255.,
        (rgb & 255) as f32 / 255.,
        1.,
    ]
}

/// Display colour of light.
pub fn shown(linear: [f32; 3]) -> Ink {
    let [r, g, b] = color::to_display(linear.map(|v| v.clamp(0., 1.)));
    [r, g, b, 1.]
}

pub fn mix(a: Ink, b: Ink, t: f32) -> Ink {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn alpha(mut c: Ink, a: f32) -> Ink {
    c[3] = a;
    c
}

/// Lighten towards white for positive amounts, darken for negative ones.
pub fn tone(c: Ink, k: f32) -> Ink {
    let to = if k > 0. { 1. } else { 0. };
    let mut out = mix(c, [to, to, to, c[3]], k.abs());
    out[3] = c[3];
    out
}

/// One tile of the atlas. Drawing uses 2048-pixel atlas units with the origin
/// at the tile corner, independent of the resolution of the final image.
pub struct Canvas {
    pub size: Vec2,
    scale: f32,
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
    /// Polished metal and enamel, stored in the alpha channel of the atlas.
    metal: Vec<f32>,
    cover: Vec<f32>,
    /// The pixels touched since the last deposit: first and last corner.
    touched: [[usize; 2]; 2],
}

const UNTOUCHED: [[usize; 2]; 2] = [[usize::MAX; 2], [0; 2]];

impl Canvas {
    pub fn new(size: Vec2, scale: f32, fill: Ink) -> Self {
        let w = (size.x * scale).round().max(1.) as usize;
        let h = (size.y * scale).round().max(1.) as usize;
        Self {
            size,
            scale,
            w,
            h,
            rgb: vec![[fill[0], fill[1], fill[2]]; w * h],
            metal: vec![0.; w * h],
            cover: vec![0.; (w + 2) * h],
            touched: UNTOUCHED,
        }
    }

    pub fn pixels(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    pub fn byte(&self, x: usize, y: usize) -> [u8; 4] {
        let i = y * self.w + x;
        let q = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
        let c = self.rgb[i];
        [q(c[0]), q(c[1]), q(c[2]), q(self.metal[i])]
    }

    /// Repaint every pixel from its normalised position and current colour.
    /// Threads share a large tile.
    pub fn wash(&mut self, f: impl Fn(Vec2, Ink) -> Ink + Sync) {
        const SHARE: usize = 1 << 17;
        let w = self.w;
        let inv = Vec2::new(1. / w as f32, 1. / self.h as f32);
        let paint = |from: usize, rows: &mut [[f32; 3]]| {
            for (i, c) in rows.iter_mut().enumerate() {
                let p = Vec2::new((i % w) as f32 + 0.5, (from + i / w) as f32 + 0.5) * inv;
                let out = f(p, [c[0], c[1], c[2], 1.]);
                let a = out[3];
                for k in 0..3 {
                    c[k] += (out[k] - c[k]) * a;
                }
            }
        };
        if self.rgb.len() <= SHARE {
            paint(0, &mut self.rgb);
            return;
        }
        let rows = SHARE.div_ceil(w);
        std::thread::scope(|s| {
            for (i, part) in self.rgb.chunks_mut(rows * w).enumerate() {
                let paint = &paint;
                s.spawn(move || paint(i * rows, part));
            }
        });
    }

    // Exact area coverage of a directed edge, accumulated along each row.
    fn edge(&mut self, p: Vec2, q: Vec2) {
        if p.y == q.y {
            return;
        }
        let (dir, a, b) = if p.y < q.y { (1., p, q) } else { (-1., q, p) };
        let slope = (b.x - a.x) / (b.y - a.y);
        let top = a.y.max(0.);
        let mut x = a.x + (top - a.y) * slope;
        let stride = self.w + 2;
        let limit = self.w as f32;
        for y in top as usize..(b.y.ceil().max(0.) as usize).min(self.h) {
            let dy = (y as f32 + 1.).min(b.y) - (y as f32).max(a.y);
            if dy <= 0. {
                continue;
            }
            let next = x + slope * dy;
            let d = dy * dir;
            let (lo, hi) = if x < next { (x, next) } else { (next, x) };
            let (lo, hi) = (lo.clamp(0., limit), hi.clamp(0., limit));
            let first = lo.floor();
            let i = first as usize;
            let end = hi.ceil();
            let j = end as usize;
            let [low, high] = &mut self.touched;
            *low = [low[0].min(i), low[1].min(y)];
            *high = [high[0].max(j.max(i + 1)), high[1].max(y)];
            let row = &mut self.cover[y * stride..(y + 1) * stride];
            if j <= i + 1 {
                let mid = 0.5 * (lo + hi) - first;
                row[i] += d * (1. - mid);
                row[i + 1] += d * mid;
            } else {
                let s = 1. / (hi - lo);
                let head = lo - first;
                let a0 = 0.5 * s * (1. - head) * (1. - head);
                let tail = hi - end + 1.;
                let am = 0.5 * s * tail * tail;
                row[i] += d * a0;
                if j == i + 2 {
                    row[i + 1] += d * (1. - a0 - am);
                } else {
                    let a1 = s * (1.5 - head);
                    row[i + 1] += d * (a1 - a0);
                    for cell in &mut row[i + 2..j - 1] {
                        *cell += d * s;
                    }
                    let a2 = a1 + (j - i - 3) as f32 * s;
                    row[j - 1] += d * (1. - a2 - am);
                }
                row[j] += d * am;
            }
            x = next;
        }
    }

    fn contour(&mut self, points: impl IntoIterator<Item = Vec2>) {
        let mut it = points.into_iter().map(|p| p * self.scale);
        let Some(first) = it.next() else { return };
        let path: Vec<Vec2> = std::iter::once(first).chain(it).collect();
        let area: f32 = (0..path.len())
            .map(|i| path[i].perp_dot(path[(i + 1) % path.len()]))
            .sum();
        // A common winding lets overlapping parts of one stroke merge.
        for i in 0..path.len() {
            let (p, q) = (path[i], path[(i + 1) % path.len()]);
            if area > 0. {
                self.edge(p, q);
            } else {
                self.edge(q, p);
            }
        }
    }

    // `paint` gets the place and the colour that is already there.
    fn deposit(&mut self, metal: Option<f32>, paint: impl Fn(Vec2, [f32; 3]) -> Ink) {
        let stride = self.w + 2;
        let unit = 1. / self.scale;
        let [[left, top], [right, bottom]] = std::mem::replace(&mut self.touched, UNTOUCHED);
        if left > right {
            return;
        }
        for y in top..=bottom {
            let row = &mut self.cover[y * stride..(y + 1) * stride];
            let mut sum = 0.;
            for (x, cell) in row.iter_mut().enumerate().take(self.w).skip(left) {
                if x > right {
                    break;
                }
                sum += *cell;
                *cell = 0.;
                let cover = sum.abs().min(1.);
                if cover < 0.002 {
                    continue;
                }
                let i = y * self.w + x;
                let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * unit;
                let ink = paint(at, self.rgb[i]);
                let a = cover * ink[3];
                for (dst, src) in self.rgb[i].iter_mut().zip(ink) {
                    *dst += (src - *dst) * a;
                }
                if let Some(m) = metal {
                    self.metal[i] += (m - self.metal[i]) * a;
                }
            }
            row[self.w] = 0.;
            row[self.w + 1] = 0.;
        }
    }

    pub fn shape(&mut self, path: &[Vec2], paint: impl Fn(Vec2) -> Ink) {
        self.contour(path.iter().copied());
        self.deposit(None, |p, _| paint(p));
    }

    /// Shade that keeps the drawing below it: the colours are multiplied,
    /// and the alpha of the tint is its strength.
    pub fn shadow(&mut self, path: &[Vec2], tint: Ink) {
        self.contour(path.iter().copied());
        self.deposit(None, |_, c| {
            [c[0] * tint[0], c[1] * tint[1], c[2] * tint[2], tint[3]]
        });
    }

    pub fn fill(&mut self, path: &[Vec2], ink: Ink) {
        self.shape(path, |_| ink);
    }

    /// The same shape finished as polished metal.
    pub fn gild(&mut self, path: &[Vec2], paint: impl Fn(Vec2) -> Ink) {
        self.contour(path.iter().copied());
        self.deposit(Some(1.), |p, _| paint(p));
    }

    fn ribbon(&mut self, path: &[(Vec2, f32)], closed: bool) {
        let n = path.len();
        for i in 0..if closed { n } else { n.saturating_sub(1) } {
            let ((a, ra), (b, rb)) = (path[i], path[(i + 1) % n]);
            let across = (b - a).normalize_or_zero().perp();
            self.contour([
                a + across * ra,
                b + across * rb,
                b - across * rb,
                a - across * ra,
            ]);
        }
        for &(p, r) in path {
            if r * self.scale > 0.35 {
                self.contour(
                    (0..12)
                        .map(|k| p + Vec2::from_angle(k as f32 * std::f32::consts::TAU / 12.) * r),
                );
            }
        }
    }

    /// A brush stroke with a radius at every point.
    pub fn stroke(&mut self, path: &[(Vec2, f32)], ink: Ink) {
        self.ribbon(path, false);
        self.deposit(None, |_, _| ink);
    }

    /// Many strokes of one colour in a single pass.
    pub fn strokes<'a>(&mut self, paths: impl IntoIterator<Item = &'a [(Vec2, f32)]>, ink: Ink) {
        for path in paths {
            self.ribbon(path, false);
        }
        self.deposit(None, |_, _| ink);
    }

    pub fn line(&mut self, path: &[Vec2], width: f32, ink: Ink) {
        let path: Vec<_> = path.iter().map(|&p| (p, 0.5 * width)).collect();
        self.stroke(&path, ink);
    }

    pub fn outline(&mut self, path: &[Vec2], width: f32, ink: Ink) {
        let path: Vec<_> = path.iter().map(|&p| (p, 0.5 * width)).collect();
        self.ribbon(&path, true);
        self.deposit(None, |_, _| ink);
    }

    /// Airbrush. The colour alpha is the strength at the centre.
    pub fn glow(&mut self, center: Vec2, radius: Vec2, ink: Ink) {
        let size = self.size;
        self.wash(|p, _| {
            let d = (p * size - center) / radius;
            alpha(ink, ink[3] * (-d.length_squared()).exp())
        });
    }

    pub fn rect(&mut self, lo: Vec2, hi: Vec2, ink: Ink) {
        self.fill(&rect(lo, hi), ink);
    }

    /// Straight bevelled moulding between two points.
    pub fn bar(&mut self, a: Vec2, b: Vec2, width: f32, metal: [Ink; 3]) {
        let n = (b - a).normalize_or_zero().perp() * width * 0.5;
        self.gild(&[a + n, b + n, b - n, a - n], |p| {
            let t = (p - a).dot(n) / n.length_squared();
            if t > 0.62 {
                metal[2]
            } else if t < -0.56 {
                metal[0]
            } else {
                metal[1]
            }
        });
    }
}

pub fn rect(lo: Vec2, hi: Vec2) -> [Vec2; 4] {
    [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)]
}

pub fn ellipse(center: Vec2, radius: Vec2) -> Vec<Vec2> {
    (0..48)
        .map(|i| center + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 48.) * radius)
        .collect()
}

pub fn cubic(a: Vec2, b: Vec2, c: Vec2, d: Vec2, t: f32) -> Vec2 {
    let u = 1. - t;
    a * (u * u * u) + b * (3. * u * u * t) + c * (3. * u * t * t) + d * (t * t * t)
}

/// Closed outline through cubic segments, given as `(control, control, end)`.
pub fn blob(start: Vec2, segments: &[(Vec2, Vec2, Vec2)]) -> Vec<Vec2> {
    let mut out = vec![start];
    let mut from = start;
    for &(b, c, to) in segments {
        for i in 1..=14 {
            out.push(cubic(from, b, c, to, i as f32 / 14.));
        }
        from = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_is_exact_and_clipped_at_the_tile_border() {
        let mut c = Canvas::new(Vec2::splat(8.), 1., hex(0));
        c.rect(Vec2::new(1.5, -4.), Vec2::new(12., 2.25), hex(0xffffff));
        let at = |c: &Canvas, x: usize, y: usize| c.rgb[y * 8 + x][0];
        assert!((at(&c, 1, 0) - 0.5).abs() < 1e-5);
        assert!((at(&c, 7, 1) - 1.0).abs() < 1e-5);
        assert!((at(&c, 4, 2) - 0.25).abs() < 1e-5);
        assert_eq!(at(&c, 0, 0), 0.0);
        assert_eq!(at(&c, 4, 3), 0.0);
        assert!(c.cover.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn crossing_strokes_do_not_cancel_or_darken_twice() {
        let mut c = Canvas::new(Vec2::splat(32.), 1., hex(0));
        let loop_path: Vec<_> = (0..=40)
            .map(|i| {
                let a = i as f32 * 0.25;
                (Vec2::splat(16.) + Vec2::from_angle(a) * (4. + a * 0.4), 3.0)
            })
            .collect();
        c.stroke(&loop_path, [0.5, 0.5, 0.5, 0.5]);
        let peak = c.rgb.iter().map(|p| p[0]).fold(0., f32::max);
        assert!((peak - 0.25).abs() < 1e-4, "{peak}");
        assert!(c.metal.iter().all(|&m| m == 0.0));
    }
}
