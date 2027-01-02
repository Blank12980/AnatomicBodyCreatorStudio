//! The drawn face as a sculpture. Flat ink needs a face that also holds up in
//! soft light, so the front of the head is rebuilt once per asset: a rounded
//! mask with its own nose, sockets, cheeks and chin. The result is stored as
//! an offset per control vertex, which leaves sliders, expressions and the
//! jaw exactly as they were.
use super::super::{
    deform_sculpted_character, smoothstep01, BoneRole, CharacterGender, EvaluatedVertex,
    FaceAnatomyParams, FaceUvAnchors, Mat4, MeshDetailLevel, SculptedCharacterAsset,
    SculptedSubmesh, SculptedVertex,
};
use super::form::Reshape;
use super::nose::Nose;
use super::solid::Solid;
use super::{CausalDeformParams, Scheme, Vec2, Vec3};

/// Depth of the axis that the cheeks turn around, in head millimetres.
pub(in crate::blender_asset) const AXIS: f32 = 8.0;
/// Between a circle and a box: a broad front that turns at the cheekbone.
pub(in crate::blender_asset) const POWER: f32 = 2.35;
/// Centre of the drawn eye, height of the nose tip and of the closed lips.
pub(super) const EYE: Vec2 = Vec2::new(38.5, -6.5 * COMPACT);
pub(super) const NOSE: f32 = -33.0;
const LIPS: Vec2 = Vec2::new(0.0, -57.0);
/// Linings above this height belong to the eyes, below it to the mouth.
pub(super) const MOUTH_TOP: f32 = -21.0;
/// Vertical proportions that the sculpture was made for.
pub(super) const COMPACT: f32 = 0.62;

pub(in crate::blender_asset) fn ramp(from: f32, to: f32, x: f32) -> f32 {
    smoothstep01((x - from) / (to - from))
}

pub(super) fn bell(x: f32, y: f32) -> f32 {
    (-(x * x) - y * y).exp()
}

/// Smooth curve through points sorted from high to low.
pub(in crate::blender_asset) fn curve(points: &[(f32, f32)], y: f32) -> f32 {
    let last = points.len() - 1;
    let i = points
        .partition_point(|p| p.0 >= y)
        .saturating_sub(1)
        .min(last - 1);
    let at = |k: usize| points[k.min(last)];
    let (y0, a) = at(i);
    let (y1, b) = at(i + 1);
    let slope = |k: usize| {
        let (p, q) = (at(k.saturating_sub(1)), at(k + 1));
        (q.1 - p.1) / (q.0 - p.0)
    };
    let h = y1 - y0;
    let t = ((y - y0) / h).clamp(0.0, 1.0);
    let s = 1.0 - t;
    a * s * s * (1.0 + 2.0 * t)
        + b * t * t * (3.0 - 2.0 * t)
        + h * t * s * (slope(i) * s - slope(i + 1) * t)
}

/// Forehead, bridge, lips and chin seen from the side, without the nose.
fn front(y: f32) -> f32 {
    curve(
        &[
            (96.0, 77.0),
            (85.0, 85.2),
            (72.0, 94.2),
            (60.0, 97.8),
            (48.0, 99.0),
            (36.0, 98.4),
            (24.0, 96.6),
            (12.0, 94.0),
            (1.0, 91.4),
            (-9.0, 89.8),
            (-20.0, 89.6),
            (-32.0, 90.4),
            (-44.0, 90.8),
            (-55.0, 90.2),
            (-64.0, 88.0),
            (-71.0, 86.6),
            (-76.5, 84.4),
            (-80.5, 80.0),
            (-84.0, 73.0),
            (-91.0, 58.0),
        ],
        y,
    )
}

/// Half width of the face, from the temples through full cheeks to the chin.
fn side(y: f32) -> f32 {
    curve(
        &[
            (90.0, 77.0),
            (62.0, 80.0),
            (40.0, 80.5),
            (20.0, 78.5),
            (4.0, 75.0),
            (-8.0, 72.0),
            (-20.0, 69.2),
            (-32.0, 66.0),
            (-44.0, 60.2),
            (-54.0, 52.6),
            (-62.0, 44.0),
            (-69.0, 34.4),
            (-75.0, 24.6),
            (-80.0, 16.4),
            (-86.0, 9.0),
        ],
        y,
    )
}

/// Everything that rises from or sinks into the rounded mask.
fn doll_relief(p: Vec2) -> f32 {
    let (x, y) = (p.x.abs(), p.y);
    let (rise, width) = Nose::of(Mask::Doll).ridge(y);
    let nose = rise * bell(x / width, 0.0) + 1.1 * bell((x - 7.6) / 3.4, (y + 36.2) / 3.8)
        - 0.4 * bell((x - 4.4) / 2.4, (y + 39.6) / 1.8);
    let socket = 3.2 * bell((x - 20.0) / 9.0, (y + 3.0) / 10.0)
        + 1.4 * bell((x - 40.0) / 20.0, (y + 4.0) / 13.0);
    let brow = 1.3 * bell((x - 30.0) / 17.0, (y - 20.0) / 8.0);
    let cheek = 1.6 * bell((x - 37.0) / 16.0, (y + 34.0) / 13.0);
    let mouth = 1.0 * bell(x / 21.0, (y + 53.0) / 10.0)
        - 0.6 * bell((x - 17.5) / 4.5, (y + 57.5) / 5.5)
        - 0.5 * bell(x / 2.4, (y + 47.0) / 4.0);
    nose - socket + brow + cheek + mouth
}

/// Whose proportions the face has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::blender_asset) enum Mask {
    /// The round face of the illustrated characters.
    Doll,
    /// The two adult mannequins.
    Adult(CharacterGender),
}

/// One slider of the face.
pub(super) type Slider = fn(&mut FaceAnatomyParams) -> &mut f32;

/// The opening of an eye, which is skin alone.
const LIDS: [Slider; 4] = [
    |f| &mut f.eye_size,
    |f| &mut f.eye_openness,
    |f| &mut f.eye_slant,
    |f| &mut f.eyelid_hood,
];

/// The form of a face, which bones and muscles follow. The last eleven
/// belong to the nose.
pub(in crate::blender_asset) const FORM: [Slider; 21] = [
    |f| &mut f.eye_spacing,
    |f| &mut f.eye_height,
    |f| &mut f.eye_depth,
    |f| &mut f.brow_ridge,
    |f| &mut f.cheekbone_prominence,
    |f| &mut f.cheekbone_height,
    |f| &mut f.cheek_fullness,
    |f| &mut f.jaw_angle,
    |f| &mut f.chin_width,
    |f| &mut f.chin_projection,
    |f| &mut f.nose_length,
    |f| &mut f.nose_projection,
    |f| &mut f.nose_bridge_height,
    |f| &mut f.nose_bridge_width,
    |f| &mut f.nose_bridge_curve,
    |f| &mut f.nose_tip_size,
    |f| &mut f.nose_tip_upturn,
    |f| &mut f.nose_width,
    |f| &mut f.nostril_flare,
    |f| &mut f.nostril_height,
    |f| &mut f.nose_asymmetry,
];

/// A face with the same form and everything else at rest: lids, brows, lips
/// and ears.
pub(in crate::blender_asset) fn form(face: &FaceAnatomyParams) -> FaceAnatomyParams {
    let mut own = face.clone();
    let mut form = FaceAnatomyParams {
        forehead_height: own.forehead_height,
        ..Default::default()
    };
    for slider in FORM {
        *slider(&mut form) = *slider(&mut own);
    }
    form
}

/// What the drawing shapes by itself. The modelled features under it stay as
/// it found them.
fn drawn() -> impl Iterator<Item = &'static Slider> {
    LIDS.iter().chain(&FORM)
}

impl Mask {
    /// The sliders that the drawing was made for.
    pub(super) fn rest(self) -> FaceAnatomyParams {
        match self {
            Self::Doll => CausalDeformParams::illustrated(Scheme::Peony).face,
            Self::Adult(_) => FaceAnatomyParams::default(),
        }
    }

    /// How much of the face is drawn. A doll can keep part of the modelled
    /// one.
    fn share(self, params: &CausalDeformParams) -> f32 {
        match self {
            Self::Doll => Visage::share(params),
            Self::Adult(_) => 1.0,
        }
    }

    /// What the sliders ask of the drawing, from the face it was made for.
    pub(super) fn asked(self, params: &CausalDeformParams) -> FaceAnatomyParams {
        let share = self.share(params);
        let (mut asked, mut rest) = (params.face.clone(), self.rest());
        for slider in drawn() {
            let value = slider(&mut asked);
            *value = (*value - *slider(&mut rest)) * share;
        }
        asked
    }

    /// What is left of them for the modelled face under it.
    pub(in crate::blender_asset) fn under(self, params: &CausalDeformParams) -> FaceAnatomyParams {
        let (mut under, mut asked) = (params.face.clone(), self.asked(params));
        for slider in drawn() {
            *slider(&mut under) -= *slider(&mut asked);
        }
        under
    }

    pub(in crate::blender_asset) fn of(
        params: &CausalDeformParams,
        gender: CharacterGender,
    ) -> Self {
        if params.design.drawn {
            Self::Doll
        } else {
            Self::Adult(gender)
        }
    }

    /// Centre of the drawn eye.
    pub(super) fn eye(self) -> Vec2 {
        match self {
            Self::Doll => EYE,
            Self::Adult(CharacterGender::Female) => Vec2::new(34.5, -3.0),
            Self::Adult(CharacterGender::Male) => Vec2::new(36.0, -3.0),
        }
    }

    /// Centre of the closed lips.
    pub(super) fn lips(self) -> Vec2 {
        match self {
            Self::Doll => LIPS,
            Self::Adult(CharacterGender::Female) => Vec2::new(0.0, -57.6),
            Self::Adult(CharacterGender::Male) => Vec2::new(0.0, -59.0),
        }
    }

    /// Depth of the finished face over a point of the frontal plane.
    pub(super) fn surface(self, p: Vec2) -> f32 {
        match self {
            Self::Doll => {
                let t = (p.x.abs() / side(p.y)).min(0.999).powf(POWER);
                AXIS + (front(p.y) - AXIS) * (1.0 - t).powf(1.0 / POWER) + doll_relief(p)
            }
            Self::Adult(gender) => {
                Solid::new(gender).depth(p.x, p.y) + super::features::relief(gender, p)
            }
        }
    }

    /// Where the paint of a point is kept. All faces share one layout of
    /// blush, lips and shades, see `paint_face` in character_pbr_npr.hlsl.
    pub(super) fn paint(self, p: Vec2) -> Vec2 {
        match self {
            Self::Doll => p,
            Self::Adult(gender) => super::features::paint(gender, p),
        }
    }

    /// The place on the face that wears a place of the paint.
    pub(super) fn unpaint(self, q: Vec2) -> Vec2 {
        let (mut low, mut high) = (-130.0f32, 130.0f32);
        for _ in 0..22 {
            let middle = 0.5 * (low + high);
            if self.paint(Vec2::Y * middle).y < q.y {
                low = middle;
            } else {
                high = middle;
            }
        }
        let y = 0.5 * (low + high);
        Vec2::new(q.x / self.paint(Vec2::new(1.0, y)).x, y)
    }
}

/// Depth of the face around an eye, sampled once. The drawn eyes ask for it
/// thousands of times in every frame.
#[derive(Clone, Debug)]
pub(super) struct Orbit {
    corner: Vec2,
    step: f32,
    wide: usize,
    depth: Vec<f32>,
}

impl Orbit {
    fn sample(corner: Vec2, step: f32, wide: usize, f: impl Fn(Vec2) -> f32) -> Self {
        let place = |k: usize| Vec2::new((k % wide) as f32, (k / wide) as f32);
        Self {
            corner,
            step,
            wide,
            depth: (0..wide * wide)
                .map(|k| f(corner + place(k) * step))
                .collect(),
        }
    }

    pub(super) fn new(mask: Mask) -> Self {
        let corner = mask.eye() - Vec2::new(36.0, 42.0);
        Self::sample(corner, 2.0, 44, |p| mask.surface(p))
    }

    /// The same places with a depth that follows from the one they have.
    pub(super) fn map(&self, f: impl Fn(Vec2, f32) -> f32) -> Self {
        let mut own = self.depth.iter();
        let mut next = || own.next().copied().unwrap_or_default();
        let place = |k: usize| Vec2::new((k % self.wide) as f32, (k / self.wide) as f32);
        Self {
            depth: (0..self.depth.len())
                .map(|k| f(self.corner + place(k) * self.step, next()))
                .collect(),
            ..*self
        }
    }

    /// The same area in half as many steps, for a field that takes longer.
    pub(super) fn coarse(&self, f: impl Fn(Vec2) -> f32) -> Self {
        let step = 2.0 * self.step;
        Self::sample(self.corner - step, step, self.wide / 2 + 3, f)
    }

    /// Smooth depth in between the samples.
    pub(super) fn at(&self, p: Vec2) -> f32 {
        let q = (p - self.corner) / self.step;
        let q = q.clamp(Vec2::ONE, Vec2::splat(self.wide as f32 - 3.001));
        let (i, j) = (q.x as usize, q.y as usize);
        let cubic = |v: [f32; 4], t: f32| {
            let [a, b, c, d] = v;
            b + 0.5
                * t
                * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        };
        let rows = [0, 1, 2, 3].map(|k| {
            let row = (j + k - 1) * self.wide + i;
            cubic([0, 1, 2, 3].map(|n| self.depth[row + n - 1]), q.x.fract())
        });
        cubic(rows, q.y.fract())
    }
}

/// Shortens the chin and thins the neck below it.
fn slender(p: Vec3) -> Vec3 {
    let chin = 5.0 * ramp(-66.0, -84.0, p.y) * ramp(-118.0, -98.0, p.y) * ramp(10.0, 45.0, p.z);
    let axis = Vec3::new(0.0, p.y, -3.0);
    let out = p - axis;
    let neck =
        0.17 * ramp(-76.0, -88.0, p.y) * ramp(-126.0, -102.0, p.y) * ramp(58.0, 42.0, out.length());
    axis + out * (1.0 - neck) + Vec3::Y * chin
}

/// Even polynomial of the area around the modelled lips, without the lips.
#[derive(Clone, Copy, Debug)]
pub(super) struct Muzzle {
    /// Where the lips of the control mesh meet.
    lips: Vec2,
    terms: [f32; 5],
}

impl Muzzle {
    fn basis(self, p: Vec2) -> [f32; 5] {
        let q = (p - self.lips) / 20.0;
        [1.0, q.x * q.x, q.y, q.y * q.y, q.x * q.x * q.y]
    }

    pub(super) fn at(self, p: Vec2) -> f32 {
        let basis = self.basis(p);
        basis.iter().zip(self.terms).map(|(a, b)| a * b).sum()
    }
}

/// Offsets that turn a modelled head into the drawn one.
#[derive(Clone, Debug)]
pub(in crate::blender_asset) struct Visage {
    pub(super) mask: Mask,
    /// The point between the eyes.
    pub(super) origin: Vec3,
    /// Position of each control vertex on the finished face, metres.
    pub(in crate::blender_asset) clean: Vec<Vec3>,
    pub(super) offset: Vec<Vec3>,
    /// Flat face coordinates and how far they replace the skin's own.
    pub(super) uv: Vec<(Vec2, f32)>,
    /// Share of the painted face in the shading of an adult head.
    pub(super) front: Vec<f32>,
    pub(super) orbit: Orbit,
    pub(in crate::blender_asset) rim: super::mouth::Rim,
}

impl Visage {
    /// Measures the untouched illustrated head and sculpts it.
    pub(in crate::blender_asset) fn sculpt(asset: &SculptedCharacterAsset) -> Option<Self> {
        let mut params = CausalDeformParams::illustrated(Scheme::Peony);
        params.design.drawn = false;
        params.hair_style = 0;
        params.outfit_style = 0;
        params.wardrobe = Default::default();
        let head = asset.bones.iter().position(|b| b.role == BoneRole::Head)?;
        let is_body = |s: &&SculptedSubmesh| s.material_id == 7 && !s.quads.is_empty();
        let body = asset.submeshes.iter().find(is_body)?;
        let model = deform_sculpted_character(asset, &params, MeshDetailLevel::Draft);
        let posed = model.submeshes.iter().find(|s| s.name == body.name)?;
        let inverse = model.pose.mats.get(head)?.inverse();
        let origin = Vec3::new(0.0, asset.face_landmarks.eye_l.y, 0.0);
        let points: Vec<_> = posed
            .vertices
            .iter()
            .map(|v| (inverse.transform_point3(v.pos) - origin) * 1000.0)
            .collect();
        Some(Self::from_cage(
            &points,
            body,
            &asset.face_uv_anchors,
            origin,
        ))
    }

    fn from_cage(
        points: &[Vec3],
        body: &SculptedSubmesh,
        anchors: &FaceUvAnchors,
        origin: Vec3,
    ) -> Self {
        let near: Vec<bool> = body
            .vertices
            .iter()
            .map(|v| v.pos.y - origin.y > -0.126)
            .collect();
        let mask = Mask::Doll;
        let lining = Self::linings(points, body);
        let muzzle = fit_muzzle(points, body, &near, &lining, LIPS);

        // The mask: every point slides along the ray from the head's axis.
        let mut shape: Vec<_> = points.iter().map(|&p| slender(p)).collect();
        let mut weight = vec![0.0f32; points.len()];
        for i in 0..points.len() {
            let p = shape[i];
            if !near[i] || p.y > 95.0 || p.y < -91.0 {
                continue;
            }
            let ray = Vec2::new(p.x.abs(), p.z - AXIS);
            let turn = ray.x.atan2(ray.y).to_degrees();
            let limit = curve(
                &[
                    (0.0, 118.0),
                    (-34.0, 114.0),
                    (-53.0, 94.0),
                    (-66.0, 72.0),
                    (-80.0, 54.0),
                ],
                p.y,
            );
            // Points behind the axis have no place on the mask.
            if turn >= limit {
                continue;
            }
            // The ear and its root keep their place.
            let ear = ramp(30.0, 12.0, p.z) * ramp(24.0, 6.0, p.y);
            let dir = ray.normalize_or(Vec2::Y);
            let (a, b) = (side(p.y), front(p.y) - AXIS);
            let reach =
                ((dir.x / a).powf(POWER) + (dir.y.max(0.0) / b).powf(POWER)).powf(-1.0 / POWER);
            let w = (1.0 - ramp(limit - 30.0, limit, turn))
                * (1.0 - ear)
                * (1.0 - ramp(60.0, 94.0, p.y))
                * ramp(-91.0, -82.0, p.y)
                // Below the chin the neck stands behind the mask.
                * ramp(44.0, 58.0, p.z).max(ramp(-82.0, -74.0, p.y))
                * ramp(0.72, 0.86, ray.length() / reach);
            let ideal = dir * reach;
            let x = p.x + (ideal.x.copysign(p.x) - p.x) * w;
            shape[i] = Vec3::new(x, p.y, p.z + (AXIS + ideal.y - p.z) * w);
            weight[i] = w;
        }
        let hollow = relax(&mut shape, &mut weight, body, &near, &lining, &doll_zones());
        for (i, p) in shape.iter_mut().enumerate() {
            let w = weight[i];
            if w <= 0.0 {
                continue;
            }
            let q = p.truncate();
            let detail = points[i].z - muzzle.at(q);
            if lining[i] && points[i].y < MOUTH_TOP {
                // The inside of the mouth follows the lips, a little deeper.
                let deeper = 2.5 * ramp(0.5, -2.5, detail) + 3.5 * ramp(-58.5, -63.0, q.y);
                let shift = Self::lift(mask, muzzle, q, q) - deeper;
                *p = points[i] + Vec3::Z * shift;
                continue;
            }
            let lips = 1.0 - ramp(1.0, 1.5, ((q - LIPS) / Vec2::new(23.0, 10.0)).length());
            let sunk = lining[i] || hollow[body.seam_weld_groups[i] as usize];
            let depth = mask.surface(q) + detail.min(6.0) * lips - 6.0 * f32::from(sunk);
            p.z += (depth - p.z) * w;
        }

        soften(&mut shape, &weight, body);

        let uv = shape
            .iter()
            .zip(&weight)
            .map(|(p, &w)| (skin_uv(anchors, p.truncate()), smoothstep01(w * 1.6)))
            .collect();
        Self {
            mask,
            offset: shape
                .iter()
                .zip(points)
                .map(|(a, b)| (*a - *b) * 0.001)
                .collect(),
            origin,
            clean: shape.iter().map(|p| *p * 0.001 + origin).collect(),
            uv,
            front: Vec::new(),
            orbit: Orbit::new(mask),
            rim: super::mouth::Rim::find(points, body, LIPS),
        }
    }

    /// Insides of the mouth and sockets. They have islands of their own in
    /// the texture layout, which tell them from the skin of the face.
    pub(super) fn linings(points: &[Vec3], body: &SculptedSubmesh) -> Vec<bool> {
        let lining = |(p, v): (&Vec3, &SculptedVertex)| {
            let mouth = v.uv.x > 0.755 && v.uv.y < 0.14 && p.y > -110.0;
            let socket = v.uv.x < 0.155 && (0.54..0.64).contains(&v.uv.y) && p.y > -40.0;
            mouth || socket
        };
        points.iter().zip(&body.vertices).map(lining).collect()
    }

    /// How much of the illustrated proportions a head has. The sculpture
    /// belongs to them and fades out together with them.
    pub(in crate::blender_asset) fn share(params: &CausalDeformParams) -> f32 {
        let p = &params.portrait;
        (p.compact / COMPACT).clamp(0.0, 1.0) * p.profile.clamp(0.0, 1.0)
    }

    /// Moves the skin's control vertices by the given share.
    pub(in crate::blender_asset) fn apply(
        &self,
        verts: &mut [EvaluatedVertex],
        head: Mat4,
        amount: f32,
    ) {
        for ((v, offset), (uv, w)) in verts.iter_mut().zip(&self.offset).zip(&self.uv) {
            if *w > 0.0 || *offset != Vec3::ZERO {
                v.pos += head.transform_vector3(*offset * amount);
                v.uv = v.uv.lerp(*uv, *w);
            }
        }
    }

    /// Whether these sliders ask for another face than the drawn one.
    pub(in crate::blender_asset) fn is_reshaped(&self, params: &CausalDeformParams) -> bool {
        let mut asked = self.mask.asked(params);
        drawn().any(|slider| *slider(&mut asked) != 0.0)
    }

    /// Gives the finished head the form that the sliders ask for.
    pub(in crate::blender_asset) fn reshape(
        &self,
        verts: &mut [EvaluatedVertex],
        head: Mat4,
        params: &CausalDeformParams,
    ) {
        let shape = Reshape::new(self.mask, self.mask.asked(params));
        for (v, clean) in verts.iter_mut().zip(&self.clean) {
            let way = shape.way((*clean - self.origin) * 1000.0);
            v.pos += head.transform_vector3(way * 0.001);
        }
    }

    /// How far the mouth as a whole moves forward, between its place on the
    /// control mesh and the one on the finished face.
    pub(super) fn lift(mask: Mask, muzzle: Muzzle, from: Vec2, to: Vec2) -> f32 {
        let near = |lips: Vec2, p: Vec2| lips + (p - lips).clamp(-Self::MOUTH.0, Self::MOUTH.1);
        mask.surface(near(mask.lips(), to)) - muzzle.at(near(muzzle.lips, from))
    }

    /// Area below and above the closed lips that moves as one.
    const MOUTH: (Vec2, Vec2) = (Vec2::new(22.0, 11.0), Vec2::new(22.0, 9.0));

    /// Depth that expressions and modelled sliders added to the finished face
    /// at a vertex, millimetres, and the place that both of its sides share.
    /// Nothing for points outside of the face.
    pub(super) fn drift(
        &self,
        index: usize,
        local: Vec3,
        shape: &Reshape,
        depth: &Orbit,
    ) -> Option<([i32; 2], f32)> {
        if self.uv[index].1 < 1.0 {
            return None;
        }
        let front = |p: Vec3| Vec2::new(p.x.abs(), p.y);
        let clean = (self.clean[index] - self.origin) * 1000.0;
        let (at, to) = ((local - self.origin) * 1000.0, clean + shape.way(clean));
        // Another place on the same face is no change of its depth.
        let slid = depth.at(front(at)) - depth.at(front(to));
        let place = (front(clean) * 2.0).round().as_ivec2().to_array();
        Some((place, at.z - to.z - slid))
    }
}

/// Flat skin coordinates of a point of the frontal plane.
pub(super) fn skin_uv(anchors: &FaceUvAnchors, p: Vec2) -> Vec2 {
    let tall = (anchors.uv_nose_tip_u - anchors.uv_eye_u).max(0.018);
    Vec2::new(
        anchors.uv_nose_tip_u - (p.y - NOSE) / (EYE.y - NOSE) * tall,
        anchors.uv_sym_v + p.x / EYE.x * anchors.uv_eye_dv,
    )
}

/// The place on the face, in millimetres, that wears such a coordinate.
pub(super) fn skin_point(anchors: &FaceUvAnchors, uv: Vec2) -> Vec2 {
    let tall = (anchors.uv_nose_tip_u - anchors.uv_eye_u).max(0.018);
    Vec2::new(
        (uv.y - anchors.uv_sym_v) / anchors.uv_eye_dv.max(0.012) * EYE.x,
        (anchors.uv_nose_tip_u - uv.x) / tall * (EYE.y - NOSE) + NOSE,
    )
}

/// Fits the plain area around the closed lips of the control mesh.
pub(super) fn fit_muzzle(
    points: &[Vec3],
    body: &SculptedSubmesh,
    near: &[bool],
    lining: &[bool],
    lips: Vec2,
) -> Muzzle {
    const N: usize = 5;
    let mut muzzle = Muzzle {
        lips,
        terms: [88.0, 0.0, 0.0, 0.0, 0.0],
    };
    let mut m = [[0.0f64; N + 1]; N];
    for (i, p) in points.iter().enumerate() {
        let q = p.truncate();
        let outer = body.vertices[i].normal.z > 0.45 && p.z > 50.0 && !lining[i];
        let inside = ((q - lips) / Vec2::new(19.0, 7.0)).length() < 1.0;
        let around = p.x.abs() <= 30.0 && (-19.0..12.0).contains(&(p.y - lips.y));
        if !near[i] || !outer || !around || inside {
            continue;
        }
        let b = muzzle.basis(q).map(f64::from);
        for r in 0..N {
            for c in 0..N {
                m[r][c] += b[r] * b[c];
            }
            m[r][N] += b[r] * f64::from(p.z);
        }
    }
    // Symmetric and positive definite, so plain elimination is stable.
    for r in 0..N {
        let row = m[r];
        if row[r].abs() < 1e-9 {
            return muzzle;
        }
        for (k, other) in m.iter_mut().enumerate() {
            if k != r {
                let f = other[r] / row[r];
                other.iter_mut().zip(row).for_each(|(o, v)| *o -= f * v);
            }
        }
    }
    muzzle.terms = std::array::from_fn(|i| (m[i][N] / m[i][i]) as f32);
    muzzle
}

/// An opening of the skin that the sculpture closes or tidies up.
pub(super) struct Zone {
    pub(super) at: Vec2,
    pub(super) size: Vec2,
    /// Where an open rim goes, relative to the zone.
    pub(super) rim: f32,
}

fn doll_zones() -> Vec<Zone> {
    let mut zones = Vec::new();
    for s in [1.0, -1.0] {
        let v = |x: f32, y: f32| Vec2::new(s * x, y);
        zones.push(Zone {
            at: v(40.0, -4.0),
            size: Vec2::new(29.0, 27.0),
            rim: 0.42,
        });
        zones.push(Zone {
            at: v(9.0, -37.2),
            size: Vec2::new(8.0, 6.0),
            rim: 0.12,
        });
    }
    zones
}

/// Spreads the folded rims of the eye openings and nostrils evenly over the
/// frontal plane, so that they lie flat on the new surface. Returns the weld
/// groups that line the inside of a socket.
pub(super) fn relax(
    shape: &mut [Vec3],
    weight: &mut [f32],
    body: &SculptedSubmesh,
    near: &[bool],
    lining: &[bool],
    zones: &[Zone],
) -> Vec<bool> {
    let groups = &body.seam_weld_groups;
    let count = body.weld_group_count as usize;
    let mut flat = vec![Vec2::ZERO; count];
    let mut zone = vec![usize::MAX; count];
    let mut hollow = vec![false; count];
    let mut skin = vec![false; count];
    for (i, p) in shape.iter().enumerate() {
        let g = groups[i] as usize;
        flat[g] = p.truncate();
        if near[i] && p.z > 20.0 && !(lining[i] && p.y < MOUTH_TOP) {
            // A socket is wider than its opening. All of it comes along, or
            // the rest would pull the rim of the opening away.
            let reach = if lining[i] { 2.0 } else { 1.0 };
            let inside = |z: &Zone| ((p.truncate() - z.at) / z.size).length() < reach;
            if let Some(found) = zones.iter().position(inside) {
                zone[g] = found;
                hollow[g] |= lining[i];
            }
            skin[g] |= !lining[i];
        }
    }
    let mut ring = neighbours(body, |g| zone[g] != usize::MAX);
    let mut free = Vec::new();
    for g in 0..count {
        let Some(z) = zones.get(zone[g]) else {
            continue;
        };
        ring[g].sort_unstable();
        // An edge listed once borders the opening, and so does the seam
        // between the skin and the lining.
        let n = &ring[g];
        let open = (0..n.len()).any(|k| {
            let twin = (k > 0 && n[k - 1] == n[k]) || (k + 1 < n.len() && n[k + 1] == n[k]);
            !twin
        });
        if open || (hollow[g] && skin[g]) {
            let dir = ((flat[g] - z.at) / z.size).normalize_or(Vec2::X);
            flat[g] = z.at + dir * z.size * z.rim;
        } else {
            free.push(g);
        }
    }
    for _ in 0..400 {
        for &g in &free {
            let sum: Vec2 = ring[g].iter().map(|&n| flat[n]).sum();
            let step = sum / ring[g].len().max(1) as f32 - flat[g];
            flat[g] += step * 1.5;
        }
    }
    for (i, p) in shape.iter_mut().enumerate() {
        let g = groups[i] as usize;
        if zone[g] != usize::MAX {
            *p = flat[g].extend(p.z);
            weight[i] = 1.0;
        }
    }
    hollow
}

/// Welded edges around every chosen group. An inner edge is listed twice.
pub(in crate::blender_asset) fn neighbours(
    body: &SculptedSubmesh,
    wanted: impl Fn(usize) -> bool,
) -> Vec<Vec<usize>> {
    let mut ring = vec![Vec::new(); body.weld_group_count as usize];
    for q in &body.quads {
        for k in 0..4 {
            let [a, b] = [q[k], q[(k + 1) % 4]].map(|v| body.seam_weld_groups[v as usize] as usize);
            for (from, to) in [(a, b), (b, a)] {
                if wanted(from) {
                    ring[from].push(to);
                }
            }
        }
    }
    ring
}

/// Evens out the strip where the mask turns into the untouched head.
fn soften(shape: &mut [Vec3], weight: &[f32], body: &SculptedSubmesh) {
    let groups = &body.seam_weld_groups;
    let count = body.weld_group_count as usize;
    let mut at = vec![Vec3::ZERO; count];
    let mut seam = vec![0.0f32; count];
    for (i, p) in shape.iter().enumerate() {
        let g = groups[i] as usize;
        at[g] = *p;
        // The scalp above has a coarse cage that would shrink.
        seam[g] = (4.0 * weight[i] * (1.0 - weight[i])).sqrt() * ramp(48.0, 26.0, p.y);
    }
    let ring = neighbours(body, |g| seam[g] > 0.05);
    for _ in 0..24 {
        let next: Vec<_> = (0..count)
            .map(|g| match ring[g].len() {
                0 => at[g],
                n => at[g].lerp(
                    ring[g].iter().map(|&k| at[k]).sum::<Vec3>() / n as f32,
                    0.5 * seam[g],
                ),
            })
            .collect();
        at = next;
    }
    for (i, p) in shape.iter_mut().enumerate() {
        let g = groups[i] as usize;
        if seam[g] > 0.05 {
            *p = at[g];
        }
    }
}
