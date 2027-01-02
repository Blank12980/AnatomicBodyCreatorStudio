//! Drawn eyes. A sheet of skin follows the sculpted face over the modelled
//! socket. Lids are curves on that sheet, and everything between them is one
//! textured surface, so gaze and blinks cannot open gaps.
use super::super::CharacterGender::{Female, Male};
use super::super::{
    smoothstep01, EvaluatedSculptedSubmesh, EvaluatedVertex, ExpressionBlendParams, FaceLandmarks,
    FaceUvAnchors, Mat4, SculptedCharacterAsset, SubmeshLayer,
};
use super::canvas::{cubic, hex, mix, shown, Ink};
use super::form::Reshape;
use super::plate::Plate;
use super::visage::{self, Mask, Orbit, Visage};
use super::{CausalDeformParams, Tile, Vec2, Vec3};
use std::{borrow::Cow, collections::BTreeMap};
use studio_math::color;

/// Size of the painted iris inside its tile, the rest is the white of the eye.
pub(super) const IRIS: f32 = 0.60;
/// Size of the tile inside the picture of an eye in layers.
pub(super) const PICTURE: f32 = 0.60;

/// Eyes and brows of one kind of face, in millimetres of the sheet.
struct Cut {
    /// Control points of the open lids from the inner to the outer corner.
    upper: [Vec2; 4],
    lower: [Vec2; 4],
    /// How far a wide or a squinting eye moves the control points.
    play: f32,
    iris: Vec2,
    center: Vec2,
    /// The skin opens inside this ellipse. The sheet closes it for a blink
    /// and stays behind the white of an open eye.
    reach: Vec2,
    /// Depth of the shadow under the upper lid.
    shade: f32,
    lash: f32,
    wing: Vec2,
    /// Separate points: place on the lid, reach and width.
    points: &'static [(f32, f32, f32, f32)],
    /// Height of the fold over the lid at both ends.
    fold: [f32; 2],
    brow: Brow,
    rest: Rest,
}

struct Brow {
    height: f32,
    from: f32,
    to: f32,
    arch: f32,
    thick: f32,
}

/// Slider positions that the drawing was made for.
#[derive(Default)]
struct Rest {
    size: f32,
    open: f32,
    slant: f32,
    iris: f32,
    brow_height: f32,
    brow_tilt: f32,
    brow_thick: f32,
}

const DOLL: Cut = Cut {
    upper: [
        Vec2::new(-19.0, -1.6),
        Vec2::new(-17.5, 16.6),
        Vec2::new(6.0, 17.6),
        Vec2::new(21.0, -0.8),
    ],
    lower: [
        Vec2::new(-19.0, -1.6),
        Vec2::new(-15.5, -22.5),
        Vec2::new(8.5, -27.0),
        Vec2::new(21.0, -0.8),
    ],
    play: 1.0,
    iris: Vec2::new(12.7, 16.2),
    center: Vec2::new(-0.6, -4.0),
    reach: Vec2::new(17.6, 15.6),
    shade: 4.0,
    lash: 1.0,
    wing: Vec2::new(9.2, 0.6),
    points: &[
        (0.84, 8.0, 7.6, 2.9),
        (0.70, 4.2, 9.2, 2.4),
        (0.93, 7.8, -3.0, 2.0),
        (0.16, -2.2, 3.2, 1.0),
    ],
    fold: [5.4, 7.3],
    brow: Brow {
        height: 28.6,
        from: -17.0,
        to: 23.0,
        arch: 4.6,
        thick: 1.30,
    },
    rest: Rest {
        size: 0.37,
        open: 0.245,
        slant: 0.09,
        iris: 0.44,
        brow_height: -0.28,
        brow_tilt: -0.24,
        brow_thick: -0.11,
    },
};

const WOMAN: Cut = Cut {
    upper: [
        Vec2::new(-16.4, -3.2),
        Vec2::new(-12.6, 12.2),
        Vec2::new(6.4, 14.6),
        Vec2::new(17.0, 1.6),
    ],
    lower: [
        Vec2::new(-16.4, -3.2),
        Vec2::new(-11.0, -13.6),
        Vec2::new(9.0, -14.2),
        Vec2::new(17.0, 1.6),
    ],
    play: 0.62,
    iris: Vec2::new(8.7, 10.7),
    center: Vec2::new(-0.2, -1.0),
    reach: Vec2::new(15.4, 10.4),
    shade: 2.6,
    lash: 0.62,
    wing: Vec2::new(7.4, 2.6),
    points: &[
        (0.86, 7.0, 5.8, 1.9),
        (0.72, 4.0, 6.6, 1.5),
        (0.94, 6.6, -1.2, 1.3),
    ],
    fold: [3.4, 4.6],
    brow: Brow {
        height: 19.6,
        from: -15.0,
        to: 23.0,
        arch: 4.4,
        thick: 1.12,
    },
    rest: Rest {
        size: 0.0,
        open: 0.0,
        slant: 0.0,
        iris: 0.0,
        brow_height: 0.0,
        brow_tilt: 0.0,
        brow_thick: 0.0,
    },
};

const MAN: Cut = Cut {
    upper: [
        Vec2::new(-15.6, -2.6),
        Vec2::new(-12.0, 8.6),
        Vec2::new(6.6, 10.4),
        Vec2::new(16.4, 1.0),
    ],
    lower: [
        Vec2::new(-15.6, -2.6),
        Vec2::new(-10.0, -9.8),
        Vec2::new(8.6, -10.4),
        Vec2::new(16.4, 1.0),
    ],
    play: 0.50,
    iris: Vec2::new(7.5, 8.9),
    center: Vec2::new(-0.2, -0.4),
    reach: Vec2::new(14.6, 8.0),
    shade: 2.2,
    lash: 0.44,
    wing: Vec2::new(3.6, 0.4),
    points: &[],
    fold: [2.8, 3.4],
    brow: Brow {
        height: 15.4,
        from: -15.5,
        to: 25.0,
        arch: 3.4,
        thick: 1.95,
    },
    rest: Rest {
        size: 0.0,
        open: 0.0,
        slant: 0.0,
        iris: 0.0,
        brow_height: 0.0,
        brow_tilt: 0.0,
        brow_thick: 0.0,
    },
};

impl Mask {
    fn cut(self) -> &'static Cut {
        match self {
            Self::Doll => &DOLL,
            Self::Adult(Female) => &WOMAN,
            Self::Adult(Male) => &MAN,
        }
    }
}

/// Centre of the drawn eye on the head, after the sliders.
fn center(mask: Mask, lm: &FaceLandmarks, params: &CausalDeformParams) -> Vec2 {
    let shift = crate::face_sculpt::eye_shift(1.0, &params.face).truncate() * 1000.0;
    match mask {
        Mask::Doll => shift + Vec2::new(lm.eye_l.x * 1000.0 - 1.2, -6.5 * params.portrait.compact),
        Mask::Adult(_) => mask.eye() + shift,
    }
}

/// Where the modelled skin folds up below the drawing: the lids behind the
/// sheet of an eye and the wings of the nose. A program that grows an outline
/// out of the mesh would bring such a fold up over the face.
pub(in crate::blender_asset) struct Folds {
    inverse: Mat4,
    origin: Vec3,
    /// Centre and reach of the places, millimetres of the head.
    places: [(Vec2, Vec2); 2],
}

impl Folds {
    pub(in crate::blender_asset) fn new(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        head: Mat4,
    ) -> Self {
        let lm = &asset.face_landmarks;
        let mask = Mask::of(params, asset.gender);
        let eye = center(mask, lm, params);
        let wing = mask.unpaint(Vec2::new(9.8, -35.4));
        Self {
            inverse: head.inverse(),
            origin: Vec3::new(0.0, lm.eye_l.y, 0.0),
            places: [
                (eye, mask.cut().reach + Vec2::new(16.0, 14.0)),
                (wing, Vec2::new(5.5, 8.0)),
            ],
        }
    }

    /// True for a triangle there that does not face the viewer.
    pub(in crate::blender_asset) fn hold(&self, corners: [Vec3; 3]) -> bool {
        let [a, b, c] = corners.map(|p| (self.inverse.transform_point3(p) - self.origin) * 1000.0);
        let at = (a + b + c) / 3.0;
        let at = Vec2::new(at.x.abs(), at.y);
        let near = |&(middle, reach): &(Vec2, Vec2)| ((at - middle) / reach).length() < 1.0;
        let way = (b - a).cross(c - a);
        a.z > 30.0 && way.z < 0.3 * way.length() && self.places.iter().any(near)
    }
}

/// Sheet coordinates: millimetres from the eye centre, X towards the temple.
pub(in crate::blender_asset) struct Socket<'a> {
    mask: Mask,
    orbit: Cow<'a, Orbit>,
    head: Mat4,
    origin: Vec3,
    center: Vec2,
    anchors: FaceUvAnchors,
}

impl<'a> Socket<'a> {
    /// Lifts the sheet off the finished face, past the temple along a tangent
    /// so that the outer lashes keep facing the viewer.
    fn depth(&self, q: Vec2) -> f32 {
        const TURN: f32 = 14.0;
        let on = |x: f32| self.orbit.at(self.center + Vec2::new(x, q.y));
        let over = q.x - TURN;
        let bent = on(q.x);
        if over > 0.0 {
            let slope = on(TURN) - on(TURN - 1.0);
            bent + (on(TURN) + slope * over - bent) * 0.55
        } else {
            bent
        }
    }

    /// Hides the modelled lids behind the sheet that `draw` lays over them.
    pub(in crate::blender_asset) fn carve(
        verts: &mut [EvaluatedVertex],
        head: Mat4,
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        visage: &'a Visage,
    ) -> Self {
        let lm = &asset.face_landmarks;
        let mask = visage.mask;
        let opening = mask.cut().reach;
        let center = center(mask, lm, params);
        let origin = Vec3::new(0.0, lm.eye_l.y, 0.0);
        let inverse = head.inverse();
        let mut orbit = Cow::Borrowed(&visage.orbit);
        let shape = Reshape::new(mask, mask.asked(params));
        if visage.is_reshaped(params) {
            orbit = Cow::Owned(orbit.map(|p, _| shape.depth(p, |p| visage.orbit.at(p))));
        }
        // What expressions and the modelled sliders add to that depth, where
        // the skin stays. Both sides of the face share one sheet.
        let mut rise: BTreeMap<[i32; 2], (Vec2, f32, f32)> = BTreeMap::new();
        let mut under = Vec::new();
        for (i, v) in verts.iter().enumerate() {
            let p = inverse.transform_point3(v.pos);
            let q = Vec2::new(p.x.abs() * 1000.0, (p.y - origin.y) * 1000.0) - center;
            let r = (q / opening).length();
            if p.z < 0.030 || r > 2.6 {
                continue;
            }
            if r < 1.15 {
                under.push((i, q, r));
            } else if let Some((place, high)) = visage.drift(i, p, &shape, &orbit) {
                let sum = rise.entry(place).or_default();
                *sum = (sum.0 + center + q, sum.1 + high, sum.2 + 1.0);
            }
        }
        let rise: Vec<_> = rise
            .into_values()
            .map(|(q, high, n)| (q / n, high / n))
            .collect();
        if rise.iter().any(|(_, high)| high.abs() > 0.02) {
            // Linings lie far behind the skin next to them.
            let skin = |(q, high): &&(Vec2, f32)| {
                let over = |(p, other): &(Vec2, f32)| p.distance(*q) < 6.0 && other - high > 2.5;
                !rise.iter().any(over)
            };
            let skin: Vec<_> = rise.iter().filter(skin).copied().collect();
            if let Some(plate) = Plate::through(&skin) {
                let rise = orbit.coarse(|p| plate.at(p));
                orbit = Cow::Owned(orbit.map(|p, depth| depth + rise.at(p)));
            }
        }
        let socket = Self {
            mask,
            orbit,
            head,
            origin,
            center,
            anchors: asset.face_uv_anchors,
        };
        for (i, q, r) in under {
            let mut p = inverse.transform_point3(verts[i].pos);
            let sheet = socket.depth(q);
            // The skin is back under the edge of the sheet, or a ledge shows.
            let sink = 3.4 * smoothstep01((0.99 - r) / 0.18);
            p.z = p.z.min((sheet - sink) * 0.001);
            verts[i].pos = head.transform_point3(p);
        }
        socket
    }

    fn place(&self, side: f32, q: Vec2, lift: f32) -> (Vec3, Vec3) {
        let point = |q: Vec2| {
            let z = self.depth(q) + lift;
            let at = Vec3::new(side * (self.center.x + q.x), self.center.y + q.y, z);
            self.head.transform_point3(at * 0.001 + self.origin)
        };
        let p = point(q);
        let (dx, dy) = (point(q + Vec2::X) - p, point(q + Vec2::Y) - p);
        (p, dx.cross(dy).normalize_or(Vec3::Z) * side)
    }

    fn skin_uv(&self, side: f32, q: Vec2) -> Vec2 {
        let at = (self.center + q) * Vec2::new(side, 1.0);
        visage::skin_uv(&self.anchors, self.mask.paint(at))
    }
}

/// Vertex colours are linear, inks are chosen in display space.
pub(super) fn linear([r, g, b, _]: Ink) -> [f32; 4] {
    let [r, g, b] = color::to_linear([r, g, b]);
    [r, g, b, 1.0]
}

struct Sheet<'a> {
    socket: &'a Socket<'a>,
    side: f32,
    /// Skin of the figure, for the lids.
    color: [f32; 4],
    out: EvaluatedSculptedSubmesh,
}

struct Dot {
    at: Vec2,
    lift: f32,
    uv: Vec2,
    color: [f32; 4],
}

impl<'a> Sheet<'a> {
    fn new(socket: &'a Socket<'a>, name: &str, material_id: u8) -> Self {
        Self {
            socket,
            side: 1.0,
            color: [1.0; 4],
            out: EvaluatedSculptedSubmesh {
                name: format!("Drawn | {name}:{material_id}"),
                layer: SubmeshLayer::L3FaceDetail,
                material_id,
                vertices: Vec::new(),
                indices: Vec::new(),
            },
        }
    }

    fn grid(&mut self, nu: u32, nv: u32, f: impl Fn(f32, f32) -> Dot) {
        let base = self.out.vertices.len() as u32;
        for j in 0..=nv {
            for i in 0..=nu {
                let dot = f(i as f32 / nu as f32, j as f32 / nv as f32);
                let (pos, normal) = self.socket.place(self.side, dot.at, dot.lift);
                self.out.vertices.push(EvaluatedVertex {
                    pos,
                    normal,
                    uv: dot.uv,
                    color: dot.color,
                    layer_id: 2.0,
                    material_id: self.out.material_id,
                    face_mask: 1.0,
                    tension: 0.0,
                    part_id: 2,
                });
                if i < nu && j < nv {
                    let a = base + j * (nu + 1) + i;
                    let mut quad = [a, a + 1, a + nu + 2, a + nu + 1];
                    if self.side < 0.0 {
                        quad.reverse();
                    }
                    self.out.indices.extend([0, 1, 2, 0, 2, 3].map(|k| quad[k]));
                }
            }
        }
    }

    /// Tapered stroke. `half` is the reach to either side of the line.
    fn stroke(
        &mut self,
        steps: u32,
        line: impl Fn(f32) -> Vec2,
        half: impl Fn(f32) -> [f32; 2],
        lift: impl Fn(f32, f32) -> f32,
        ink: impl Fn(f32) -> Ink,
    ) {
        self.grid(steps, 2, |t, v| {
            let dir = line((t + 0.01).min(1.0)) - line((t - 0.01).max(0.0));
            let across = dir.normalize_or(Vec2::X).perp();
            let [below, above] = half(t);
            let k = v * 2.0 - 1.0;
            let reach = if k < 0.0 { k * below } else { k * above };
            Dot {
                at: line(t) + across * reach,
                lift: lift(t, k),
                uv: Vec2::ZERO,
                color: linear(ink(t)),
            }
        });
    }
}

/// Lid curves in sheet millimetres after sliders and expression.
struct Lids {
    upper: [Vec2; 4],
    lower: [Vec2; 4],
    scale: Vec2,
    slant: f32,
    blink: f32,
    smile: f32,
}

impl Lids {
    fn new(cut: &Cut, params: &CausalDeformParams, e: &ExpressionBlendParams, blink: f32) -> Self {
        let (f, rest) = (&params.face, &cut.rest);
        let size = 1.0 + 0.26 * (f.eye_size - rest.size);
        let open = 1.0 + 0.55 * (f.eye_openness - rest.open) - 0.08 * f.eyelid_hood;
        let raise = cut.play * (1.8 * e.eye_wide - 3.4 * e.eye_squint);
        let lift = cut.play * (4.6 * e.eye_squint - 0.8 * e.eye_wide);
        let arc = |c: &[Vec2; 4], by: f32| [c[0], c[1] + Vec2::Y * by, c[2] + Vec2::Y * by, c[3]];
        Self {
            upper: arc(&cut.upper, raise),
            lower: arc(&cut.lower, lift),
            scale: Vec2::new(size, size * open.clamp(0.4, 1.5)),
            slant: 0.35 * (f.eye_slant - rest.slant),
            blink: smoothstep01(blink),
            smile: smoothstep01(e.smile_corners_y / 0.006),
        }
    }

    fn curve(&self, c: &[Vec2; 4], t: f32) -> Vec2 {
        let p = cubic(c[0], c[1], c[2], c[3], t) * self.scale;
        Vec2::from_angle(self.slant).rotate(p)
    }

    fn open_upper(&self, t: f32) -> Vec2 {
        self.curve(&self.upper, t)
    }

    fn lower(&self, t: f32) -> Vec2 {
        let open = self.curve(&self.lower, t);
        // A smiling eye closes into an arch, a resting one along the lower lid.
        let arch = self.open_upper(t).lerp(open, 0.62);
        open.lerp(arch, self.blink * (0.10 + 0.70 * self.smile))
    }

    fn upper(&self, t: f32) -> Vec2 {
        self.open_upper(t).lerp(self.lower(t), self.blink)
    }
}

/// Material of the shade that lies over an eye in layers. Its vertex colour
/// covers what is below by its alpha.
pub(in crate::blender_asset) const VEIL: u8 = 24;

/// Shade under the upper lid and the flesh at the rims, as a multiplier.
fn tint(cut: &Cut, lids: &Lids, t: f32, q: Vec2) -> [f32; 3] {
    let shadow = [0.62, 0.52, 0.55];
    let below = (lids.upper(t).y - q.y).max(0.0);
    let k = 1.0 - smoothstep01((below - cut.shade) / (0.65 * cut.shade));
    let corner = 0.32 * smoothstep01(((t - 0.5).abs() - 0.32) / 0.18);
    let k = k.max(corner);
    // The wet rim of the lower lid and the pink inner corner.
    let rim = 1.0 - smoothstep01((q.y - lids.lower(t).y - 0.3) / 1.3);
    let flesh = (0.55 * rim).max(1.0 - smoothstep01((t - 0.02) / 0.09));
    std::array::from_fn(|i| {
        let shade = 1.0 + (shadow[i] - 1.0) * k;
        shade * (1.0 + ([1.0, 0.70, 0.67][i] - 1.0) * flesh)
    })
}

/// Colour and alpha that shade a white surface like this multiplier.
fn veil(tint: [f32; 3]) -> [f32; 4] {
    // The hue of the shade would glow on a dark iris at its full strength.
    const HUE: f32 = 0.6;
    let least = tint.into_iter().fold(1.0, f32::min);
    let alpha = 1.0 - least;
    let [r, g, b] = tint.map(|c| HUE * (c - least) / alpha.max(1e-3));
    [r, g, b, alpha]
}

/// An eye that stays where it is, wide open, and lids that roll over it.
struct Layers<'a> {
    eyes: [Sheet<'a>; 2],
    veil: Sheet<'a>,
}

impl<'a> Layers<'a> {
    fn new(socket: &'a Socket<'a>) -> Self {
        Self {
            eyes: ["Eye.L", "Eye.R"].map(|name| Sheet::new(socket, name, 22)),
            veil: Sheet::new(socket, "Eye shade", VEIL),
        }
    }

    /// `iris` leads from the sheet to the painted tile.
    fn add(
        &mut self,
        skin: &mut Sheet,
        cut: &Cut,
        lids: &Lids,
        [widest, closed]: &[Lids; 2],
        iris: impl Fn(Vec2) -> Vec2,
    ) {
        let socket = self.veil.socket;
        let eye = &mut self.eyes[usize::from(skin.side < 0.0)];
        (eye.side, self.veil.side) = (skin.side, skin.side);
        eye.grid(28, 16, |t, v| {
            let q = widest.lower(t).lerp(widest.upper(t), v);
            Dot {
                at: q,
                lift: 0.34,
                uv: (iris(q) - 0.5) * PICTURE + 0.5,
                color: [1.0; 4],
            }
        });
        self.veil.grid(28, 16, |t, v| {
            let q = lids.lower(t).lerp(lids.upper(t), 1.0 - (1.0 - v).powf(1.5));
            Dot {
                at: q,
                lift: 0.38,
                uv: Vec2::ZERO,
                color: veil(tint(cut, lids, t, q)),
            }
        });
        let (side, color) = (skin.side, skin.color);
        let roll = |rim: fn(&Lids, f32) -> Vec2| {
            move |t: f32, v: f32| Dot {
                at: rim(widest, t).lerp(rim(lids, t), v),
                lift: 0.44,
                // The closed lid is the one that is seen.
                uv: socket.skin_uv(side, rim(widest, t).lerp(rim(closed, t), v)),
                color,
            }
        };
        // Rows go upwards, as they do in the eye.
        let upper = roll(Lids::upper);
        skin.grid(28, 8, |t, v| upper(t, 1.0 - v));
        skin.grid(28, 8, roll(Lids::lower));
    }

    fn pieces(self) -> [EvaluatedSculptedSubmesh; 3] {
        let [left, right] = self.eyes;
        [left, right, self.veil].map(|sheet| sheet.out)
    }
}

/// Shifts that a look to the left and a look up give to the picture of an eye.
pub(in crate::blender_asset) fn gaze(params: &CausalDeformParams, mask: Mask) -> [Vec2; 2] {
    let cut = mask.cut();
    let lids = Lids::new(cut, params, &ExpressionBlendParams::default(), 0.0);
    let iris = iris_size(cut, params, &lids);
    let way = |yaw: f32, pitch: f32| {
        let d = travel(cut, 1.0, yaw, pitch) / iris * IRIS * PICTURE * 0.5;
        Vec2::new(-d.x, d.y)
    };
    [way(MOST_YAW, 0.0), way(0.0, MOST_PITCH)]
}

/// The open eye on the face: its inner and its outer corner, then the middle
/// of the lower and of the upper lid. Shades and marks are laid out from here.
pub(super) fn rim(mask: Mask, params: &CausalDeformParams) -> [Vec2; 4] {
    let calm = ExpressionBlendParams::default();
    let lids = Lids::new(mask.cut(), params, &calm, 0.0);
    let ends = [lids.lower(0.0), lids.lower(1.0)];
    [ends[0], ends[1], lids.lower(0.5), lids.upper(0.5)].map(|q| mask.eye() + q)
}

/// The same on the paint of the face, in millimetres: the middle of the eye,
/// the edges of its lower and its upper lid and half its width.
pub(in crate::blender_asset) fn outline(mask: Mask, params: &CausalDeformParams) -> [f32; 4] {
    let [inner, outer, low, high] = rim(mask, params).map(|q| mask.paint(q));
    let (middle, half) = (0.5 * (inner.x + outer.x), 0.5 * (outer.x - inner.x));
    [middle, low.y, high.y, half]
}

/// Farthest look aside and up, degrees.
const MOST_YAW: f32 = 26.0;
const MOST_PITCH: f32 = 18.0;

/// Way of the iris over the sheet, millimetres.
fn travel(cut: &Cut, side: f32, yaw_deg: f32, pitch_deg: f32) -> Vec2 {
    let gaze = Vec2::new(
        side * yaw_deg.to_radians().sin() * 17.0,
        pitch_deg.to_radians().sin() * 14.0,
    );
    gaze * (cut.iris.x / DOLL.iris.x)
}

fn iris_size(cut: &Cut, params: &CausalDeformParams, lids: &Lids) -> Vec2 {
    cut.iris * (lids.scale.x * (1.0 + 0.30 * (params.face.iris_size - cut.rest.iris)))
}

pub(in crate::blender_asset) fn draw(
    socket: &Socket,
    params: &CausalDeformParams,
    e: &ExpressionBlendParams,
    blinks: [f32; 2],
) -> Vec<EvaluatedSculptedSubmesh> {
    let mut skin = Sheet::new(socket, "Eyelids", 7);
    skin.color = params.skin_color_linear;
    let mut eyes = Sheet::new(socket, "Eyes", 22);
    let mut layers = params.design.layers.then(|| Layers::new(socket));
    let mut ink = Sheet::new(socket, "Lashes and brows", 23);
    let cut = socket.mask.cut();
    let hair = match socket.mask {
        Mask::Doll => params.design.hair.palette().hair_dark,
        Mask::Adult(_) => {
            let [r, g, b, _] = params.face_detail.brow_color_linear;
            shown([r, g, b])
        }
    };
    let dark = mix(hair, hex(0x1c0d10), 0.80);
    let warm = mix(hair, hex(0x7a2c26), 0.62);
    let skin_line = hex(0xb4756a);
    for (i, side) in [1.0f32, -1.0].into_iter().enumerate() {
        (skin.side, eyes.side, ink.side) = (side, side, side);
        let lids = Lids::new(cut, params, e, blinks[i]);

        let color = skin.color;
        skin.grid(20, 14, |u, v| {
            // Concentric rings that dive under the skin at the outer edge.
            // They run clockwise, so that their faces look at the viewer.
            let a = -u * std::f32::consts::TAU;
            let q = Vec2::from_angle(a) * v * cut.reach;
            Dot {
                at: q,
                lift: 0.10,
                uv: socket.skin_uv(side, q),
                color,
            }
        });

        let iris = iris_size(cut, params, &lids);
        let center = cut.center * lids.scale + travel(cut, side, e.eye_yaw_deg, e.eye_pitch_deg);
        let on_tile = |q: Vec2| {
            let d = (q - center) / iris * IRIS * 0.5;
            Vec2::new(0.5 + side * d.x, 0.5 - d.y)
        };
        if let Some(layers) = &mut layers {
            let open = ExpressionBlendParams {
                eye_wide: 1.0,
                eye_squint: 0.0,
                ..*e
            };
            let ends = [(&open, 0.0), (e, 1.0)].map(|(e, k)| Lids::new(cut, params, e, k));
            layers.add(&mut skin, cut, &lids, &ends, on_tile);
        } else {
            let tile = if i == 0 { Tile::IrisL } else { Tile::IrisR };
            eyes.grid(28, 16, |t, v| {
                // Rows gather under the upper lid, where the shadow falls.
                let q = lids.lower(t).lerp(lids.upper(t), 1.0 - (1.0 - v).powf(1.5));
                let [r, g, b] = tint(cut, &lids, t, q);
                let at = on_tile(q);
                Dot {
                    at: q,
                    lift: 0.34,
                    uv: tile.uv(at.x, at.y),
                    color: [r, g, b, 1.0],
                }
            });
        }

        // Upper lash: a heavy line that swells outwards and ends in a wing.
        let wing = (cut.wing - Vec2::Y * 3.0 * lids.blink) * lids.scale;
        let lash = |t: f32| {
            let u = (t / 0.88).min(1.0);
            let w = ((t - 0.88) / 0.12).max(0.0);
            lids.upper(u) + wing * w * (0.6 + 0.4 * w)
        };
        let weight = |t: f32| {
            let body = smoothstep01((t + 0.05) / 0.34) * (1.0 - smoothstep01((t - 0.80) / 0.20));
            [
                (0.45 + 1.05 * body) * cut.lash,
                0.15 + (3.0 + 2.3 * smoothstep01((t - 0.35) / 0.4)) * body * cut.lash,
            ]
        };
        ink.stroke(
            40,
            lash,
            weight,
            |t, k| 1.05 + (0.5 + 1.2 * t) * (0.5 + 0.5 * k),
            |t| mix(dark, warm, smoothstep01((t - 0.62) / 0.34) * 0.75),
        );
        // Separate points above the wing and one near the inner third.
        for &(t, dx, dy, w) in cut.points {
            let root = lids.upper(t);
            let reach = Vec2::new(dx, dy * (1.0 - 1.7 * lids.blink)) * lids.scale;
            let bow = reach.perp() * -0.16;
            ink.stroke(
                8,
                |s| root + reach * s + bow * (4.0 * s * (1.0 - s)),
                |s| [w * (1.0 - s).powf(0.8); 2],
                |s, _| 0.9 + 1.1 * s,
                |s| mix(dark, warm, 0.35 + 0.4 * s),
            );
        }
        // Edge of the lower lid, its lash on the outer half, and the fold
        // above the upper one.
        ink.stroke(
            24,
            |t| lids.lower(0.04 + 0.60 * t) - Vec2::new(0.0, 0.12),
            |t| [0.05 + 0.20 * smoothstep01(t * 3.0); 2],
            |_, _| 0.50,
            |_| skin_line,
        );
        ink.stroke(
            18,
            |t| lids.lower(0.40 + 0.60 * t) - Vec2::new(0.0, 0.2),
            |t| [0.12 + 0.75 * cut.lash * smoothstep01(t * 1.3); 2],
            |_, _| 0.55,
            |t| mix(skin_line, warm, smoothstep01(t * 1.5) * 0.9),
        );
        ink.stroke(
            8,
            |t| lids.lower(0.80) + Vec2::new(2.6, -2.4) * cut.lash * lids.scale * t,
            |t| [0.75 * cut.lash * (1.0 - t); 2],
            |_, _| 0.6,
            |_| warm,
        );
        ink.stroke(
            22,
            |t| {
                let u = 0.20 + 0.74 * t;
                // A hooded lid hides under its fold.
                let hood = 1.0 - 0.60 * params.face.eyelid_hood.clamp(-0.5, 1.0);
                let fold = (cut.fold[0] + (cut.fold[1] - cut.fold[0]) * t) * hood;
                lids.open_upper(u) + Vec2::new(0.7 * t, fold * (1.0 - 0.35 * lids.blink))
            },
            |t| [0.50 * (std::f32::consts::PI * t).sin().max(0.0).powf(0.6); 2],
            |_, _| 0.45,
            |_| skin_line,
        );

        // Brow: full towards the nose, thin at the temple.
        let (f, rest) = (&params.face, &cut.rest);
        let asym = e.brow_asym_y * if side > 0.0 { 1.0 } else { -0.25 };
        let base = cut.brow.height + 9.0 * (f.brow_height - rest.brow_height);
        let tilt = 9.0 * (f.brow_tilt - rest.brow_tilt);
        let inner = base + 1000.0 * (e.brow_inner_y + asym) - tilt;
        let outer = base - 1.2 + 1000.0 * (e.brow_outer_y + asym) + tilt;
        // Spacing moves the whole brow, its inner end twice as far. Length
        // moves the end at the temple.
        let (start, end) = (cut.brow.from, cut.brow.to);
        let ends = [
            start - 5.0 * f.brow_spacing,
            end - 2.5 * f.brow_spacing + 9.0 * f.brow_length,
        ];
        let across = |x: f32| ends[0] + (x - start) / (end - start) * (ends[1] - ends[0]);
        let arch = cut.brow.arch + 6.0 * f.brow_arch;
        let brow = [
            Vec2::new(ends[0] - 1000.0 * e.brow_furrow_x, inner),
            Vec2::new(across(-5.0), inner + 0.5 * arch),
            Vec2::new(across(9.0), outer + arch),
            Vec2::new(ends[1], outer - 1.6),
        ];
        let thick = cut.brow.thick * (1.0 + 0.8 * (f.brow_thickness - rest.brow_thick)).max(0.3);
        let line = |t: f32| cubic(brow[0], brow[1], brow[2], brow[3], t);
        ink.stroke(
            28,
            line,
            |t| {
                let root = 0.12 + 0.88 * smoothstep01(t * 4.0 + 0.12);
                let tail = (1.0 - t.powf(2.2)).max(0.04);
                [0.92 * thick * root * tail, 1.08 * thick * root * tail]
            },
            |_, _| 0.7,
            |t| mix(hair, hex(0x2a1418), 0.18 + 0.30 * smoothstep01(t * 2.5)),
        );
    }
    let mut out = vec![skin.out];
    match layers {
        Some(layers) => out.extend(layers.pieces()),
        None => out.push(eyes.out),
    }
    out.push(ink.out);
    out
}
