//! The drawn face as a texture for exported models. It repeats `paint_face` in
//! character_pbr_npr.hlsl and multiplies the skin colour.
use super::super::{
    smoothstep01, CausalDeformParams, FaceDetailParams, FaceUvAnchors, SculptedCharacterAsset,
};
use super::visage::{self, Mask};
use super::{eyes, Atlas, Vec2, Vec3};
use studio_math::color;
use studio_schema::{FrecklePattern, MolePreset};

fn step(a: f32, b: f32, x: f32) -> f32 {
    smoothstep01((x - a) / (b - a))
}

fn bell(d: Vec2) -> f32 {
    (-d.length_squared()).exp()
}

fn rgb([r, g, b, _]: [f32; 4]) -> Vec3 {
    Vec3::new(r, g, b)
}

/// What a chosen colour takes away from the skin, against the value that the
/// face was drawn with.
fn stain(color: [f32; 4], value: f32) -> Vec3 {
    (Vec3::ONE - rgb(color) / value).clamp(Vec3::ZERO, Vec3::ONE)
}

/// Beauty marks on the paint of the face: the place, then one over the radius
/// along both axes. The paint is squeezed here and there, a mark stays round.
pub(in crate::blender_asset) fn marks(mask: Mask, params: &CausalDeformParams) -> [[f32; 4]; 4] {
    let [inner, outer, low, _] = eyes::rim(mask, params);
    let lips = mask.lips();
    let mouth = 11.6 / mask.paint(lips + Vec2::X).x;
    let eye = 0.5 * (inner.x + outer.x);
    let under =
        |along: f32, below: f32| Vec2::new(inner.x + (outer.x - inner.x) * along, low.y - below);
    let beside = |along: f32, above: f32| lips + Vec2::new(along * mouth, above);
    let spots = match params.face_detail.mole_preset {
        MolePreset::None => vec![],
        MolePreset::UnderEye => vec![(under(0.66, 4.8), 1.25)],
        MolePreset::UpperLip => vec![(beside(0.66, 7.4), 1.10)],
        MolePreset::Cheek => vec![(beside(0.0, 22.0) - Vec2::X * 1.05 * eye, 1.30)],
        MolePreset::Scatter => vec![
            (under(0.72, 5.6), 1.15),
            (beside(-0.72, -9.5), 1.05),
            (beside(0.0, 13.0) + Vec2::X * 0.72 * eye, 0.95),
            (under(0.58, 11.5) * Vec2::new(-1.0, 1.0), 0.90),
        ],
    };
    // What is not wanted lies far outside the face.
    let mut out = [[1.0e4, 1.0e4, 1.0, 1.0]; 4];
    for (slot, (at, radius)) in out.iter_mut().zip(spots) {
        let center = mask.paint(at);
        let wide = mask.paint(at + Vec2::X).x - center.x;
        let tall = mask.paint(at + Vec2::Y).y - center.y;
        let [x, y] = [wide, tall].map(|k| 1.0 / (radius * k));
        *slot = [center.x, center.y, x, y];
    }
    out
}

fn hash(p: Vec2, seed: f32) -> Vec2 {
    let p = Vec3::new(
        p.x + seed * 1.37,
        p.y + seed * 2.13,
        p.x * 0.73 + p.y * 1.19 + seed,
    );
    let p = (p * 0.1031).fract_gl();
    let p = p + p.dot(Vec3::new(p.y, p.z, p.x) + 33.33);
    (Vec2::new(p.x + p.y, p.x + p.z) * Vec2::new(p.z, p.y)).fract_gl()
}

/// A pattern that lies on the skin without any stretch.
const EVEN: Vec3 = Vec3::new(1.0, 0.0, 1.0);

/// One layer of spots, at most one in every cell of a grid.
struct Layer {
    /// Cells in one unit of the pattern.
    scale: f32,
    /// Share of the cells that hold a spot.
    density: f32,
    seed: f32,
    /// Share of the radius over which a spot fades out.
    soft: f32,
}

impl Layer {
    /// `shape` turns steps of the grid into even ones on the skin.
    fn cover(&self, at: Vec2, shape: Vec3) -> f32 {
        let p = at * self.scale;
        let (cell, inside) = (p.floor(), p.fract_gl());
        let bare = 1.0 - (self.density * 0.88).clamp(0.0, 1.0);
        let mut cover = 0.0f32;
        for (i, j) in (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))) {
            let next = Vec2::new(i as f32, j as f32);
            let luck = hash(cell + next, self.seed + 19.7);
            if luck.x < bare {
                continue;
            }
            let place = 0.16 + 0.68 * hash(cell + next, self.seed);
            let d = next + place - inside;
            let d = Vec2::new(shape.x * d.x + shape.y * d.y, shape.z * d.y);
            let d = Vec2::from_angle(luck.y * std::f32::consts::TAU).rotate(d);
            let d = d * Vec2::new(1.0, 1.0 + (luck.y - 0.5) * 0.45);
            let radius = 0.115 + 0.14 * luck.y * luck.y;
            let spot = 1.0 - step(radius * (1.0 - self.soft), radius, d.length());
            cover = cover.max(spot * (0.45 + 0.55 * luck.y));
        }
        cover
    }
}

struct Freckles {
    pattern: FrecklePattern,
    density: f32,
    fine: f32,
    spread: f32,
    seed: f32,
    strength: f32,
    /// Colour of a full spot, as a multiplier.
    melanin: Vec3,
}

impl Freckles {
    fn new(d: &FaceDetailParams) -> Self {
        let [cool, warm] = [Vec3::new(0.44, 0.27, 0.20), Vec3::new(0.64, 0.33, 0.17)];
        Self {
            pattern: d.freckle_pattern,
            density: d.freckle_density,
            fine: 1.0 / d.freckle_size.clamp(0.30, 2.0),
            spread: 0.75 + 0.70 * d.freckle_spread.clamp(0.0, 1.0),
            seed: d.freckle_seed,
            strength: d.freckle_intensity,
            melanin: cool.lerp(warm, d.freckle_warmth.clamp(0.0, 1.0)),
        }
    }

    /// Where the pattern puts freckles. X in eye spacings from the middle, Y
    /// in heights from the nose tip to the eyes.
    fn area(&self, f: Vec2) -> f32 {
        let s = self.spread;
        let patch = |x: f32, y: f32, w: f32, h: f32| {
            bell((Vec2::new(f.x.abs(), f.y) - Vec2::new(x, y)) / Vec2::new(w, h))
        };
        match self.pattern {
            FrecklePattern::NoseBridge => patch(0.0, 0.22, 0.68 * s, 0.42 * s),
            FrecklePattern::CheeksAndNose => {
                let nose = patch(0.0, 0.20, 0.62 * s, 0.40 * s);
                nose.max(0.95 * patch(0.90, 0.26, 0.72 * s, 0.46 * s))
            }
            FrecklePattern::FullFace => {
                let all = patch(0.0, 0.20, 1.75 * s, 1.90 * s);
                (0.75 * all + 0.35 * patch(0.85, 0.24, 0.72, 0.55)).min(1.0)
            }
            FrecklePattern::SunKissed => {
                let cheeks = patch(0.86, 0.26, 0.78 * s, 0.58 * s);
                let bridge = patch(0.0, 0.25, 0.78 * s, 0.48 * s);
                let forehead = 0.65 * patch(0.0, 1.38, 1.35 * s, 0.52 * s);
                cheeks.max(bridge).max(forehead)
            }
        }
    }

    fn on_face(&self, f: Vec2, lips: f32, shape: Vec3) -> f32 {
        let area = self.area(f) * (1.0 - lips.clamp(0.0, 1.0));
        if self.density <= 0.002 || area <= 0.01 {
            return 0.0;
        }
        let spots = |shift: Vec2, scale: f32, share: f32, seed: f32, soft: f32| {
            let layer = Layer {
                scale: scale * self.fine,
                density: self.density * share * area,
                seed: self.seed + seed,
                soft,
            };
            layer.cover(f + shift, shape)
        };
        let large = spots(Vec2::ZERO, 6.8, 0.78, 0.0, 0.28);
        let small = spots(Vec2::new(3.7, -1.9), 12.2, 0.92, 11.3, 0.34);
        let tiny = spots(Vec2::new(-2.1, 4.3), 21.5, 0.95, 29.1, 0.40);
        large.max(0.88 * small).max(0.68 * tiny) * area
    }

    /// Chest and shoulders in the skin texture.
    fn on_shoulders(&self, uv: Vec2) -> f32 {
        let area = step(0.735, 0.790, uv.y)
            * (1.0 - step(0.860, 0.900, uv.y))
            * (1.0 - step(0.165, 0.215, (uv.x - 0.375).abs()));
        if self.pattern != FrecklePattern::SunKissed || self.density <= 0.002 || area <= 0.01 {
            return 0.0;
        }
        let spots = |shift: Vec2, scale: f32, share: f32, seed: f32, soft: f32| {
            let layer = Layer {
                scale: scale * self.fine,
                density: self.density * share * area,
                seed: self.seed + seed,
                soft,
            };
            layer.cover(uv * 40.0 + shift, EVEN)
        };
        let wide = spots(Vec2::ZERO, 5.2, 0.55, 5.0, 0.34);
        let fine = spots(Vec2::new(4.1, 2.3), 10.4, 0.70, 12.9, 0.38);
        wide.max(0.8 * fine) * area
    }

    fn tint(&self, cover: f32) -> Vec3 {
        Vec3::ONE.lerp(self.melanin, (cover * self.strength).clamp(0.0, 1.0))
    }
}

/// Everything the panel and the form of the face give to the drawing.
struct Paint {
    /// Middle of the eye, its lower and upper lid and half its width.
    eye: [f32; 4],
    marks: [[f32; 4]; 4],
    mole: f32,
    rouge: Vec3,
    blush: f32,
    cold: f32,
    tired: f32,
    nose: f32,
    relief: f32,
    /// Lip colour against the skin, and how far it covers.
    rose: Vec3,
    rouged: f32,
    freckles: Freckles,
    stretch: Stretch,
}

/// How the paint stretches over the face, sampled once. Every sample is the
/// upper triangle that turns steps of the freckle pattern into even ones.
struct Stretch(Vec<[Vec3; Self::WIDE]>);

impl Stretch {
    const STEP: f32 = 4.0;
    const WIDE: usize = 20;
    const FOOT: f32 = -104.0;

    fn new(mask: Mask) -> Self {
        // One unit of the freckle pattern in millimetres of paint.
        let unit = Vec2::new(visage::EYE.x, visage::EYE.y - visage::NOSE);
        let sample = |x: usize, y: usize| {
            let q = Vec2::new(x as f32, y as f32) * Self::STEP + Vec2::Y * Self::FOOT;
            let on_face = |q: Vec2| {
                let p = mask.unpaint(q);
                p.extend(mask.surface(p))
            };
            let at = on_face(q);
            let along = (on_face(q + Vec2::X) - at) * unit.x;
            let up = (on_face(q + Vec2::Y) - at) * unit.y;
            let a = along.length();
            let b = along.dot(up) / a;
            let c = (up.length_squared() - b * b).sqrt();
            let even = Vec3::new(a, b, c) / (a * c).sqrt();
            even.clamp(Vec3::new(0.4, -1.5, 0.4), Vec3::new(2.5, 1.5, 2.5))
        };
        let row = |y: usize| std::array::from_fn(|x| sample(x, y));
        Self((0..48).map(row).collect())
    }

    fn at(&self, q: Vec2) -> Vec3 {
        let last = Vec2::new(Self::WIDE as f32, self.0.len() as f32) - 1.001;
        let p = (Vec2::new(q.x.abs(), q.y - Self::FOOT) / Self::STEP).clamp(Vec2::ZERO, last);
        let (i, j) = (p.x as usize, p.y as usize);
        let row = |j: usize| self.0[j][i].lerp(self.0[j][i + 1], p.x.fract());
        let even = row(j).lerp(row(j + 1), p.y.fract());
        // The other half of the face is the mirror image.
        even * Vec3::new(1.0, q.x.signum(), 1.0)
    }
}

impl Paint {
    fn new(mask: Mask, params: &CausalDeformParams) -> Self {
        let d = &params.face_detail;
        let unit = |x: f32| x.clamp(0.0, 1.0);
        let lips = d.lip_tint_strength;
        let skin = rgb(params.skin_color_linear).max(Vec3::splat(0.04));
        Self {
            eye: eyes::outline(mask, params),
            marks: marks(mask, params),
            mole: unit(d.mole_intensity),
            rouge: stain(d.blush_color_linear, 0.88),
            blush: unit(d.blush_intensity),
            cold: unit(d.nose_blush),
            tired: d.under_eye_shade * d.under_eye_shade,
            nose: unit(d.nose_definition),
            relief: unit(d.face_realism_shading),
            rose: rgb(d.lip_color_linear).max(Vec3::splat(0.005)) / skin,
            rouged: unit(0.04 + lips * (0.50 + 0.46 * lips)),
            freckles: Freckles::new(d),
            stretch: Stretch::new(mask),
        }
    }

    /// Colour multiplier at a place of the skin texture.
    fn tint(&self, anchors: &FaceUvAnchors, at: Vec2) -> Vec3 {
        let shoulders = self.freckles.on_shoulders(at);
        if shoulders > 0.0 {
            return self.freckles.tint(0.8 * shoulders);
        }
        let q = visage::skin_point(anchors, at);
        let p = Vec2::new(q.x.abs(), q.y);
        let face = step(0.74, 0.79, at.x)
            * (1.0 - step(0.950, 0.972, at.x))
            * (1.0 - step(1.55, 1.95, p.x / visage::EYE.x));
        if face <= 0.0 {
            return Vec3::ONE;
        }
        let near = |x: f32, y: f32, w: f32, h: f32| bell((p - Vec2::new(x, y)) / Vec2::new(w, h));
        let (nose, cold) = (self.nose, self.cold);

        let mut c = Vec3::ONE;
        let mut wash = |k: f32, tint: Vec3| c -= k * tint;
        let red = |r: f32, g: f32, b: f32| Vec3::new(r, g, b);
        let cheek = self.blush * near(46.0, -29.0, 18.0, 9.5);
        wash(cheek, red(0.02, 0.0, 0.0) + 0.90 * self.rouge);
        let tip = near(0.0, -33.0, 6.0 + 5.0 * cold, 4.0 + 3.0 * cold);
        wash(tip * (0.095 + 0.42 * cold), self.rouge);
        wash(near(42.0, 9.0, 21.0, 7.0), red(0.02, 0.18, 0.16));

        let [middle, low, high, half] = self.eye;
        let open = (high - low) / 31.4;
        let corner = near(
            middle + 1.02 * half,
            low + 10.9 * open,
            0.42 * half,
            11.0 * open,
        );
        wash(corner, red(0.02, 0.34, 0.31));
        wash(
            near(middle, low - 3.0, 0.80 * half, 3.6),
            red(0.02, 0.12, 0.11),
        );
        let bag = near(middle, low - 3.0, 0.80 * half / 0.94, 3.6 / 0.78);
        wash(self.tired * bag, red(0.16, 0.32, 0.20));

        let shade = near(0.0, -39.6, 4.4 + 2.0 * nose, 1.0 + 0.5 * nose);
        wash(shade * (0.82 + 2.0 * nose), red(0.06, 0.17, 0.16));
        wash(nose * near(5.0, -38.6, 2.1, 0.9), red(0.10, 0.30, 0.27));
        wash(nose * near(9.8, -35.4, 1.5, 3.2), red(0.04, 0.15, 0.14));
        // The stage lights the sculpted nose. Other programs see a smooth egg,
        // so the flanks of the bridge and of the tip are shaded in the paint.
        let flank = near(6.6, -15.0, 3.2, 12.0) + near(8.2, -32.5, 3.4, 5.0);
        wash(nose * flank, red(0.02, 0.085, 0.085));
        let under = near(0.0, -64.6, 6.0, 1.5) * (1.0 + 1.5 * self.relief);
        wash(under, red(0.02, 0.07, 0.07));

        let t = (1.0f32 - (p.x / 12.2).powi(2)).max(0.0);
        let y = p.y + 57.2 - 0.9 * (1.0 - t);
        let bow = 2.9 * t.powf(1.15) - 0.5 * (-(p.x / 2.2).powi(2)).exp();
        let soft = (0.75 - 0.35 * self.rouged) * (0.35 + 2.0 * t).min(1.0);
        let upper = step(-0.2, 0.2, y) * (1.0 - step(bow - soft, bow + soft, y));
        let full = 4.4 * t.powf(0.85);
        let lower = step(-0.2, 0.2, -y) * (1.0 - step(full - 2.0 * soft, full + soft, -y));
        let lips = step(0.0, 0.10, t);
        let cover = lips * self.rouged * (upper + 0.84 * lower);
        let c = c.max(Vec3::splat(0.03)) * self.rose.powf(cover);

        let (eye, tip) = (visage::EYE, visage::NOSE);
        let f = Vec2::new(q.x / eye.x, (q.y - tip) / (eye.y - tip));
        let shape = self.stretch.at(q);
        let spots = self.freckles.on_face(f, lips * upper.max(lower), shape);
        let mole = self.marks.iter().map(|&[x, y, w, h]| {
            let d = ((q - Vec2::new(x, y)) * Vec2::new(w, h)).length();
            1.0 - step(0.62, 1.12, d)
        });
        let mole = mole.fold(0.0, f32::max) * self.mole;
        let c = c
            * self.freckles.tint(1.15 * spots)
            * Vec3::ONE.lerp(Vec3::new(0.17, 0.07, 0.05), mole);
        Vec3::ONE.lerp(c, face)
    }
}

pub(in crate::blender_asset) fn render(
    asset: &SculptedCharacterAsset,
    params: &CausalDeformParams,
    size: u32,
) -> Atlas {
    let paint = Paint::new(Mask::of(params, asset.gender), params);
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / size as f32;
            let c = paint.tint(&asset.face_uv_anchors, at);
            let shown = color::to_display(c.min(Vec3::ONE).to_array());
            let [r, g, b] = shown.map(|v| (v * 255.0).round() as u8);
            rgba8.extend([r, g, b, 255]);
        }
    }
    Atlas { size, rgba8 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_schema::CharacterGender;

    const UV: FaceUvAnchors = FaceUvAnchors {
        uv_sym_v: 0.4832,
        uv_nose_tip_u: 0.8746,
        uv_eye_u: 0.8345,
        uv_eye_dv: 0.0322,
        uv_mouth_u: 0.908,
        uv_chin_u: 0.935,
        uv_forehead_u: 0.806,
    };
    const MASKS: [Mask; 3] = [
        Mask::Doll,
        Mask::Adult(CharacterGender::Female),
        Mask::Adult(CharacterGender::Male),
    ];

    type Edit = fn(&mut FaceDetailParams);

    fn painted(mask: Mask, edit: Edit) -> Paint {
        let mut params = CausalDeformParams::default();
        params.design.drawn = mask == Mask::Doll;
        params.design.adult = mask != Mask::Doll;
        edit(&mut params.face_detail);
        Paint::new(mask, &params)
    }

    /// Colour at a place given in millimetres of the paint.
    fn at(paint: &Paint, x: f32, y: f32) -> Vec3 {
        paint.tint(&UV, visage::skin_uv(&UV, Vec2::new(x, y)))
    }

    #[test]
    fn the_face_is_symmetric_and_the_body_stays_untouched() {
        for mask in MASKS {
            let paint = painted(mask, |d| d.blush_intensity = 0.4);
            for (x, y) in [(3.0, -39.6), (9.0, -59.0), (30.0, -20.0), (41.0, 12.0)] {
                let [a, b] = [-x, x].map(|x| at(&paint, x, y));
                assert!(a.abs_diff_eq(b, 1e-4), "{x} {y}");
            }
            let forehead = at(&paint, 0.0, 30.0);
            assert!(forehead.min_element() > 0.96, "{forehead}");
            // One soft shade marks the nose from below.
            let under = at(&paint, 0.0, -39.6);
            assert!(under.y < forehead.y - 0.12, "{under}");
            // The outer corner of the eye is warmer than the cheek below it.
            let [middle, low, high, half] = paint.eye;
            let corner = at(&paint, middle + half, low + 0.35 * (high - low));
            assert!(corner.y < at(&paint, 40.0, -48.0).y - 0.15, "{corner}");
            assert_eq!(paint.tint(&UV, Vec2::new(0.3, 0.5)), Vec3::ONE);
        }
    }

    #[test]
    fn every_slider_paints_its_own_part_of_the_face() {
        /// Little and much of it, where it changes the face, and a place that
        /// it leaves alone.
        type Case = (Edit, Edit, (f32, f32), (f32, f32));
        let list: [Case; 7] = [
            (
                |d| d.blush_intensity = 0.1,
                |d| d.blush_intensity = 0.6,
                (46.0, -30.0),
                (0.0, -58.5),
            ),
            (
                |d| d.nose_blush = 0.0,
                |d| d.nose_blush = 1.0,
                (0.0, -33.0),
                (46.0, -30.0),
            ),
            (
                |d| d.nose_definition = 0.0,
                |d| d.nose_definition = 1.0,
                (5.0, -38.8),
                (46.0, -30.0),
            ),
            (
                |d| d.face_realism_shading = 0.0,
                |d| d.face_realism_shading = 1.0,
                (0.0, -64.6),
                (46.0, -30.0),
            ),
            (
                |d| d.lip_tint_strength = 0.0,
                |d| d.lip_tint_strength = 1.0,
                (4.0, -59.5),
                (46.0, -30.0),
            ),
            (
                |d| d.lip_color_linear = [0.66, 0.24, 0.26, 1.0],
                |d| d.lip_color_linear = [0.20, 0.02, 0.06, 1.0],
                (4.0, -55.8),
                (0.0, -33.0),
            ),
            (
                |d| d.blush_color_linear = [0.88, 0.28, 0.30, 1.0],
                |d| (d.blush_color_linear, d.blush_intensity) = ([0.88, 0.80, 0.30, 1.0], 0.6),
                (46.0, -30.0),
                (4.0, -58.5),
            ),
        ];
        for mask in MASKS {
            for (i, (calm, strong, own, other)) in list.iter().enumerate() {
                let [a, b] = [*calm, *strong].map(|edit| painted(mask, edit));
                let change = |(x, y): (f32, f32)| (at(&a, x, y) - at(&b, x, y)).length();
                assert!(change(*own) > 0.04, "{mask:?} {i}");
                assert!(change(*other) < 1e-3, "{mask:?} {i}: {}", change(*other));
            }
            // Dark circles belong right below the lid, wherever it is.
            let rested = painted(mask, |_| ());
            let tired = painted(mask, |d| d.under_eye_shade = 1.0);
            let [middle, low, ..] = rested.eye;
            let change = |y: f32| at(&rested, middle, y).y - at(&tired, middle, y).y;
            assert!(change(low - 3.0) > 0.2 && change(low - 20.0) < 0.01);
        }
    }

    #[test]
    fn lips_take_the_colour_that_was_chosen() {
        let plum = [0.20, 0.023, 0.058, 1.0];
        for mask in MASKS {
            let skin = rgb(CausalDeformParams::default().skin_color_linear);
            let paint = |strength: f32| {
                let mut params = CausalDeformParams::default();
                params.face_detail.lip_color_linear = [0.20, 0.023, 0.058, 1.0];
                params.face_detail.lip_tint_strength = strength;
                Paint::new(mask, &params)
            };
            let full = at(&paint(1.0), 4.0, -56.2) * skin;
            assert!(full.abs_diff_eq(rgb(plum), 0.01), "{mask:?} {full}");
            // The sides of the mouth stay skin even then.
            let [bare, rouged] = [0.0, 1.0].map(|k| at(&paint(k), 13.5, -57.0));
            assert!(bare.abs_diff_eq(rouged, 1e-3), "{mask:?}");
            // More on the slider is always more on the lips.
            let steps: Vec<_> = (0..=5)
                .map(|i| at(&paint(i as f32 * 0.2), 4.0, -56.2).y)
                .collect();
            assert!(steps.windows(2).all(|w| w[1] < w[0] - 0.02), "{steps:?}");
        }
    }

    #[test]
    fn beauty_marks_are_round_and_sit_beside_their_features() {
        for mask in MASKS {
            let mut params = CausalDeformParams::default();
            params.design.drawn = mask == Mask::Doll;
            params.face_detail.mole_intensity = 1.0;
            let [inner, outer, low, _] = eyes::rim(mask, &params);
            for (preset, count) in [
                (MolePreset::None, 0),
                (MolePreset::UnderEye, 1),
                (MolePreset::UpperLip, 1),
                (MolePreset::Cheek, 1),
                (MolePreset::Scatter, 4),
            ] {
                params.face_detail.mole_preset = preset;
                let list = marks(mask, &params);
                let worn: Vec<_> = list.iter().filter(|m| m[0].abs() < 100.0).collect();
                assert_eq!(worn.len(), count, "{preset:?}");
                for &&[x, y, w, h] in &worn {
                    let surface = |to: Vec2| mask.unpaint(to);
                    let middle = surface(Vec2::new(x, y));
                    let wide = surface(Vec2::new(x + 1.0 / w, y)).x - middle.x;
                    let tall = surface(Vec2::new(x, y + 1.0 / h)).y - middle.y;
                    assert!((wide / tall - 1.0).abs() < 0.12, "{preset:?} {wide} {tall}");
                    assert!((0.85..1.4).contains(&wide), "{preset:?} {wide}");
                    // Never on the eye, never on the lips.
                    let side = middle.x.abs();
                    let eye = (inner.x..outer.x).contains(&side) && middle.y > low.y - 2.5;
                    let gap = (middle - mask.lips()).y.abs();
                    assert!(!eye && (gap > 6.0 || side > 18.0), "{preset:?} {middle}");
                }
            }
        }
    }

    #[test]
    fn freckles_stay_round_on_every_face() {
        for mask in MASKS {
            let stretch = Stretch::new(mask);
            let on_face = |q: Vec2| {
                let p = mask.unpaint(q);
                assert!(mask.paint(p).abs_diff_eq(q, 0.01), "{mask:?} {q} {p}");
                p.extend(mask.surface(p))
            };
            // A ring of the pattern, unrolled by the stretch, against the same
            // ring on the sculpted face.
            for (x, y) in [(3.0, -52.0), (20.0, -58.0), (34.0, -26.0), (-44.0, -30.0)] {
                let q = Vec2::new(x, y);
                let (at, shape) = (on_face(q), stretch.at(q));
                let scale = (0..12).map(|i| {
                    let d = Vec2::from_angle(i as f32 / 12.0 * std::f32::consts::TAU) * 0.04;
                    let skin = on_face(q + d * Vec2::new(38.5, 28.97)).distance(at);
                    let even = Vec2::new(shape.x * d.x + shape.y * d.y, shape.z * d.y);
                    skin / even.length()
                });
                let scale: Vec<_> = scale.collect();
                let (lo, hi) = scale
                    .iter()
                    .fold((f32::MAX, 0.0f32), |(a, b), &s| (a.min(s), b.max(s)));
                assert!(hi / lo < 1.25, "{mask:?} {q} {scale:?}");
            }
        }
    }

    #[test]
    fn freckles_follow_their_pattern_and_leave_the_lips_clean() {
        let share = |paint: &Paint, lo: Vec2, hi: Vec2| {
            let n = 90;
            let hit = (0..n * n).filter(|i| {
                let k = Vec2::new((i % n) as f32, (i / n) as f32) / n as f32;
                let q = lo + (hi - lo) * k;
                let f = Vec2::new(q.x / 38.5, (q.y + 33.0) / 28.97);
                paint.freckles.on_face(f, 0.0, EVEN) > 0.25
            });
            hit.count() as f32 / (n * n) as f32
        };
        let mask = Mask::Adult(CharacterGender::Female);
        let worn = |pattern: FrecklePattern, density: f32| {
            let mut params = CausalDeformParams::default();
            params.face_detail.freckle_pattern = pattern;
            params.face_detail.freckle_density = density;
            Paint::new(mask, &params)
        };
        let nose = (Vec2::new(-9.0, -34.0), Vec2::new(9.0, -18.0));
        let cheek = (Vec2::new(26.0, -38.0), Vec2::new(46.0, -16.0));
        let chin = (Vec2::new(-12.0, -84.0), Vec2::new(12.0, -70.0));
        let shoulder = |paint: &Paint| {
            let spots = (0..4000).map(|i| {
                let k = Vec2::new((i % 80) as f32 / 80.0, (i / 80) as f32 / 50.0);
                paint.tint(&UV, Vec2::new(0.24, 0.79) + k * Vec2::new(0.27, 0.07))
            });
            spots.filter(|c| c.y < 0.93).count() as f32 / 4000.0
        };
        for pattern in FrecklePattern::ALL {
            assert_eq!(share(&worn(pattern, 0.0), nose.0, nose.1), 0.0);
            let [few, many] = [0.3, 0.9].map(|d| share(&worn(pattern, d), nose.0, nose.1));
            assert!(many > few + 0.03 && many < 0.5, "{pattern:?} {few} {many}");
            let paint = worn(pattern, 0.9);
            let [cheek, chin] = [cheek, chin].map(|(lo, hi)| share(&paint, lo, hi));
            let shoulder = shoulder(&paint);
            match pattern {
                FrecklePattern::NoseBridge => assert!(cheek < 0.02, "{cheek}"),
                FrecklePattern::FullFace => assert!(chin > 0.01, "{chin}"),
                _ => assert!(cheek > 0.05 && chin < 0.02, "{cheek} {chin}"),
            }
            // Only the sun-kissed pattern goes on below the neck.
            let kissed = pattern == FrecklePattern::SunKissed;
            assert!(kissed == (shoulder > 0.02), "{pattern:?} {shoulder}");
        }
        let paint = worn(FrecklePattern::FullFace, 1.0);
        let lips = Vec2::new(0.1, -0.85);
        assert_eq!(paint.freckles.on_face(lips, 1.0, EVEN), 0.0);
    }
}
