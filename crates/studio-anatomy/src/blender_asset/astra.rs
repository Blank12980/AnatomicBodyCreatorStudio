//! Astra, an optional Anime look. Independent L3 tailoring built in
//! posed space from the skin control cage and the same skeleton as the character.
use super::{
    couture::tailor::over_sleeve, share_out, smoothstep01, BoneRole, CausalDeformParams,
    EvaluatedSculptedSubmesh, EvaluatedVertex, LimbState, Mat4, SculptedCharacterAsset,
    SculptedSubmesh, SubmeshLayer, Vec2, Vec3,
};
use std::f32::consts::{PI, TAU};
pub(super) mod hands;
mod mesh;
mod ornaments;
use mesh::{Dye, Finish, Piece, GOLD, INK, JADE, PLUM, ROSE, SILK};

impl CausalDeformParams {
    pub const ASTRA: u8 = 4;

    #[must_use]
    pub fn astra() -> Self {
        let mut p = Self {
            outfit_style: Self::ASTRA,
            hair_style: 3,
            height_delta: 0.005,
            head_size: 0.16,
            head_width: 0.015,
            neck_length: 0.05,
            shoulder_abduction_deg: -12.0,
            elbow_flex_deg: 7.0,
            shoulder_width: -0.095,
            leg_length: 0.095,
            torso_length: -0.053,
            waist_width: -0.12,
            pelvis_width: -0.01,
            thigh_fat: 0.01,
            glute_volume: 0.18,
            glute_width: 0.035,
            bust_size: -0.12,
            bust_ptosis: 0.045,
            bust_base_width: -0.04,
            hand_size: -0.31,
            arm_length: -0.087,
            hair_color_linear: [0.058, 0.023, 0.016, 1.0],
            outfit_color_linear: [0.027, 0.034, 0.055, 1.0],
            portrait: super::PortraitStyle {
                compact: 1.,
                profile: 0.,
                oval: 0.,
                taper: 0.87,
                round_eyes: 0.93,
                relief: 0.93,
                petals: 1.,
                motion: 1.,
            },
            eye_hue_deg: 6.0,
            // The features are drawn on a head with her own proportions.
            motif: super::atelier::Motif::default(),
            ..Self::mira()
        };
        p.face.eye_size = 0.25;
        p.face.eye_openness = 0.205;
        p.face.eye_slant = 0.25;
        p.face.brow_thickness = -0.11;
        p.face.brow_height = -0.44;
        p.face.brow_arch = -0.06;
        p.face.brow_tilt = 0.15;
        p.face.iris_size = 0.32;
        p.face.pupil_size = -0.14;
        p.face.nose_projection = -0.12;
        p.face.chin_width = 0.02;
        p.face.mouth_width = -0.64;
        p.face.mouth_corners = 0.24;
        p.face.mouth_height = 0.22;
        p.face.lower_lip_fullness = 0.04;
        p.face.upper_lip_fullness = 0.015;
        p.face_detail.nose_definition = 0.09;
        p.face_detail.nose_blush = 0.02;
        p.face_detail.lip_gloss = 0.035;
        p.face_detail.face_realism_shading = 0.02;
        p.face_detail.lip_tint_strength = 0.055;
        p.face_detail.blush_intensity = 0.13;
        p.face_detail.eye_saturation = 1.39;
        p
    }
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub origin: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Frame {
    pub fn new(origin: Vec3, up: Vec3, front: Vec3) -> Self {
        let y = up.normalize_or(Vec3::Y);
        let x = y.cross(front).normalize_or(y.any_orthonormal_vector());
        Self {
            origin,
            x,
            y,
            z: x.cross(y),
        }
    }
    pub fn at(self, x: f32, y: f32, z: f32) -> Vec3 {
        self.origin + self.x * x + self.y * y + self.z * z
    }
    pub fn local(self, p: Vec3) -> Vec3 {
        let v = p - self.origin;
        Vec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
    }
    pub fn radial(self, a: f32) -> Vec3 {
        self.x * a.sin() + self.z * a.cos()
    }
    pub fn axes(self, x: f32, y: f32, z: f32) -> [Vec3; 3] {
        [self.x * x, self.y * y, self.z * z]
    }

    /// Bends the front of a shoe with the toes. `self` is the foot the shoe
    /// was cut around.
    pub fn flex(self, toes: Self, size: f32, p: Vec3) -> Vec3 {
        let v = p - toes.origin;
        let ahead = v.dot(self.z);
        let share = smoothstep01((ahead / size + 12.) / 26.);
        if share <= 0. {
            return p;
        }
        let bent = toes.at(v.dot(self.x), v.dot(self.y), ahead);
        p.lerp(bent, share)
    }
}

pub(super) struct Fitting<'a> {
    pub asset: &'a SculptedCharacterAsset,
    pub skin: &'a SculptedSubmesh,
    pub posed: &'a [EvaluatedVertex],
    pub mats: &'a [Mat4],
    pub scale: f32,
}

impl Fitting<'_> {
    pub fn anchor(&self, role: BoneRole) -> Option<Frame> {
        let i = self.asset.bones.iter().position(|b| b.role == role)?;
        let m = self.mats[i];
        let origin = m.transform_point3(self.asset.bones[i].head_rest) / self.scale;
        Some(Frame::new(
            origin,
            m.transform_vector3(Vec3::Y),
            m.transform_vector3(Vec3::Z),
        ))
    }
}

// Support planes of a horizontal slice bridge small concavities of the skin.
// Sample at the original control vertices so topology is invariant across LOD.
const DIRS: usize = 32;
const ROWS: usize = 80;
pub(super) struct Dress {
    pub frame: Frame,
    pub length: f32,
    radii: Vec<[f32; DIRS]>,
}
impl Dress {
    pub fn fit(model: &Fitting, hip: Frame, neck: Frame) -> Self {
        let line = neck.origin - hip.origin;
        let frame = Frame::new(hip.origin, line, hip.z + neck.z);
        let length = line.length() / 494.0;
        let dirs: [Vec2; DIRS] = std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f32 / DIRS as f32).sin_cos();
            Vec2::new(s, c)
        });
        let mut support = vec![[35.0f32; DIRS]; ROWS];
        for (v, posed) in model.skin.vertices.iter().zip(model.posed) {
            let rest = v.pos * 1000.0;
            if rest.y < 360.0 || rest.y > 1440.0 || rest.x.abs() > 205.0 {
                continue;
            }
            let slot = model.asset.bones[v.joints[0] as usize].limb_slot;
            if (slot == 1 || slot == 2) && rest.x.abs() > 154.0 {
                continue;
            }
            let local = frame.local(posed.pos / model.scale);
            let y = 907.0 + local.y / length;
            let k = ((y - 650.0) / 10.0).round() as i32;
            let coord = Vec2::new(local.x, local.z);
            for row in (k - 2).max(0)..=(k + 2).min(ROWS as i32 - 1) {
                let penalty = 2.2 * ((row - k) as f32).powi(2);
                for (r, &axis) in support[row as usize].iter_mut().zip(&dirs) {
                    *r = r.max(coord.dot(axis) - penalty);
                }
            }
        }
        let radii = support
            .iter()
            .map(|ring| {
                std::array::from_fn(|i| {
                    let mut radius = f32::INFINITY;
                    for (&d, &r) in dirs.iter().zip(ring) {
                        let dot = d.dot(dirs[i]);
                        if dot > 0.12 {
                            radius = radius.min((r + 8.0) / dot);
                        }
                    }
                    radius
                })
            })
            .collect();
        Self {
            frame,
            length,
            radii,
        }
    }
    pub fn surface(&self, a: f32, y: f32, extra: f32) -> Vec3 {
        let u = a.rem_euclid(TAU) * DIRS as f32 / TAU;
        let i = u as usize % DIRS;
        let v = ((y - 650.0) / 10.0).clamp(1.0, ROWS as f32 - 2.01);
        let j = v as usize;
        let r = |k: usize| {
            let ring = &self.radii[k];
            let at = |idx: usize| {
                (ring[(idx + DIRS - 1) % DIRS] + 4.0 * ring[idx] + ring[(idx + 1) % DIRS]) / 6.0
            };
            at(i) + (at((i + 1) % DIRS) - at(i)) * u.fract()
        };
        let smooth = |k| (r(k - 1) + 2.0 * r(k) + r(k + 1)) * 0.25;
        let radius = smooth(j) + (smooth(j + 1) - smooth(j)) * v.fract();
        self.frame.at(0., (y - 907.) * self.length, 0.) + self.frame.radial(a) * (radius + extra)
    }
}

fn brooch(m: &mut Piece, f: Frame, size: f32) {
    for k in 0..6 {
        let a = k as f32 * PI / 3.;
        let (s, c) = a.sin_cos();
        let tip = f.x * s + f.y * c;
        let edge = f.x * c - f.y * s;
        m.cord(22, f.z, size * 0.053, GOLD, |t| {
            let u = (t * PI).sin();
            f.origin
                + tip * (size * (0.18 + 0.8 * u.powi(2)))
                + edge * (size * 0.26 * (t * TAU).sin() * u)
                + f.z * size * 0.1 * u
        });
    }
    m.bead(
        f.origin + f.z * 1.0,
        f.axes(size * 0.37, size * 0.37, 4.0),
        Finish::Metal,
        GOLD,
    );
    m.bead(
        f.origin + f.z * 4.0,
        f.axes(size * 0.27, size * 0.27, 5.0),
        Finish::Stone,
        JADE,
    );
}

/// Width of a sleeve against the one of the canon.
fn puff(p: &CausalDeformParams) -> f32 {
    (1. + p.body_fat * 0.34 + p.arm_muscle * 0.19).clamp(0.85, 1.55)
        * (1. - 0.17 * p.limb_taper.clamp(0., 1.))
}

/// `arms` are the shoulder and the elbow of every sleeve that is worn.
fn jacket(d: &Dress, arms: &[[Vec3; 2]], dye: Dye, p: &CausalDeformParams) -> Piece {
    let mut m = Piece::default();
    let f = d.frame;
    m.loft(96, 55, Finish::Cloth, dye, |a, t| {
        d.surface(a, 985. + t * 433., 0.)
    });
    // Velvet yoke and standing collar. It hangs over the heads of the sleeves,
    // which would otherwise come through it in a ragged line.
    let head = HEAD * puff(p) + 5.;
    let collar = |a: f32, t: f32| {
        let low = 1365. - 48. * a.cos().max(0.).powi(6) - 40. * a.sin().abs().powi(3);
        let at = d.surface(a, low + (1423. - low) * t, 4.);
        let over = |at, &arm| over_sleeve(at, arm, head, f.radial(a));
        at.lerp(arms.iter().fold(at, over), smoothstep01((1. - t) / 0.2))
    };
    m.loft(96, 14, Finish::Cloth, ROSE, collar);
    m.cord(96, f.y, 1.9, GOLD, |u| collar(TAU * u, 1.));
    m.cord(96, f.y, 1.5, GOLD, |u| collar(TAU * u, 0.));
    // Two folded silk tabs cross under the clasp at the throat.
    for side in [-1., 1.] {
        let tab = |u: f32, t: f32| {
            let a = side * (0.65 * t - 0.14 + (u - 0.5) * (0.29 + 0.21 * t));
            let y = 1334. + 83. * t + (u - 0.5) * (18. - 27. * t);
            d.surface(a, y, 10. + side * 2.8 + 3.2 * (PI * u).sin())
        };
        m.grid(12, 24, false, Finish::Cloth, |u, t| {
            let point = tab(if side > 0. { u } else { 1. - u }, t);
            (point, ROSE.map(|c| c * (0.53 + 0.51 * (u * PI).sin())))
        });
        for u in [0., 1.] {
            m.cord(28, f.z, 1.1, GOLD, |t| tab(u, t) + f.z * 0.45);
        }
        m.cord(32, f.z, 1.15, GOLD, |t| {
            d.surface(
                side * (0.09 + 0.43 * t),
                1354. + 20. * (PI * t).sin() - 9. * t,
                17.,
            )
        });
    }
    let clasp = d.surface(0., 1351., 20.);
    m.bead(clasp, f.axes(10., 13., 5.), Finish::Metal, GOLD);
    m.bead(clasp + f.z * 4., f.axes(7., 10., 5.), Finish::Stone, JADE);
    let belt = |a: f32, t: f32| d.surface(a, 1007. + t * 70. - 19. * a.cos().powi(8), 16.);
    m.loft(96, 10, Finish::Leather, PLUM, belt);
    for t in [0., 0.14, 1.] {
        m.cord(96, f.y, if t == 0.14 { 0.9 } else { 1.9 }, GOLD, |u| {
            belt(TAU * u, t)
        });
    }
    for side in [-1., 1.] {
        // Front lapels have individual edges and a raised gold cord.
        let lapel = |u: f32, t: f32| {
            let a = side * (0.05 + 0.62 * t + u * (0.016 + 0.424 * t.sqrt()));
            d.surface(a, 1230. + 155. * t - 36. * u * t, 8. + 3. * t)
        };
        m.grid(10, 30, false, Finish::Cloth, |u, t| {
            (lapel(if side > 0. { u } else { 1. - u }, t), INK)
        });
        m.cord(36, f.z, 1.65, GOLD, |t| lapel(0., t));
        m.cord(36, f.z, 1.05, GOLD, |t| lapel(1., t));
        m.cord(40, f.z, 1.25, GOLD, |t| {
            d.surface(side * (0.69 + 0.24 * t), 1074. + t * 230., 2.)
        });
        let root = d.surface(0., 1043., 18.);
        for i in 0..3 {
            let at = root + f.x * (side * 12.) - f.y * (12. + i as f32 * 31.);
            let end = d.surface(side * (0.23 + 0.085 * i as f32), 874. - i as f32 * 24., 35.);
            m.cord(20, f.z, 1.35, GOLD, |t| {
                at.lerp(end, t) + f.z * (17. * (t * PI).sin())
            });
            m.bead(end, f.axes(4., 8., 4.), Finish::Stone, JADE);
        }
    }
    if p.wardrobe.ceremonial {
        ornaments::scrolls(&mut m, f.y, |a, y| d.surface(a, y, 8.));
    }
    for y in [1126., 1182.] {
        m.cord(22, f.y, 2.3, GOLD, |t| {
            d.surface(0.42 * (t - 0.5), y - 4. * (PI * t).sin(), 4.)
        });
        for a in [-0.21, 0.21] {
            m.bead(d.surface(a, y, 5.), f.axes(4., 4., 4.), Finish::Metal, GOLD);
        }
    }
    for (y, size) in [(1265., 33.), (1033., 27.)] {
        let at = d.surface(0., y, if y > 1100. { 24. } else { 20. });
        brooch(&mut m, Frame { origin: at, ..f }, size);
        m.bead(
            at - f.y * (size + 10.),
            f.axes(5., 10., 5.),
            Finish::Stone,
            JADE,
        );
    }
    m
}

fn skirt(d: &Dress, dye: Dye, p: &CausalDeformParams) -> Piece {
    let mut m = Piece::default();
    let f = d.frame;
    // Bias-cut lining. The hem follows the volume swept by both thighs.
    let hem = |a: f32| 744. + p.wardrobe.hem * 64. + 26. * a.cos() + 4. * (12. * a).cos();
    let cloth = |a: f32, y: f32, extra: f32| {
        let k = ((1026. - y) / 310.).clamp(0., 1.2);
        let wave = (16. * a + 0.35 * k).cos();
        let point = d.surface(a, y, 4. + k * k * (55. + 11. * wave) + extra);
        let level = d.surface(a, 865., 11. + extra);
        // Preserve a flared silhouette below the widest part of the hips.
        let r = f.radial(a);
        point + r * ((level - point).dot(r) + k * k * 32.).max(0.) * smoothstep01((954. - y) / 100.)
    };
    m.grid(144, 32, true, Finish::Cloth, |u, t| {
        let a = TAU * u;
        let y = hem(a) + (1020. - hem(a)) * t;
        let tone = 0.78 + 0.20 * (16. * a).cos();
        (cloth(a, y, 0.), PLUM.map(|v| v * tone))
    });
    for (offset, width, finish, color) in [
        (0., 12., Finish::Cloth, ROSE),
        (12., 3., Finish::Metal, GOLD),
        (21., 1.8, Finish::Metal, GOLD),
    ] {
        m.loft(144, 2, finish, color, |a, t| {
            cloth(a, hem(a) + offset + width * t, 1.7)
        });
    }
    // Two split, scalloped coat tails with lining visible from the inside.
    for side in [-1., 1.] {
        let panel = |u: f32, t: f32, offset: f32| {
            let a = side * (0.32 + (PI - 0.34) * u - 0.23 * t);
            let base = 847.
                - p.wardrobe.tails * (18. + 157. * (PI * u * 0.76).sin())
                - 109. * (PI * u).sin()
                - 94. * u
                + 18. * (6. * PI * u).cos();
            let y = base + (1020. - base) * t;
            let k = 1. - t;
            cloth(a, y, offset + 4. + k * (11. + 6. * (u * 6. * PI).sin()))
        };
        for (offset, color, inner) in [(0., ROSE, true), (3.2, dye, false)] {
            m.grid(80, 36, false, Finish::Cloth, |u, t| {
                let u = if (side > 0.) == inner { 1. - u } else { u };
                (panel(u, t, offset), color)
            });
        }
        for t in [0., 0.052] {
            m.cord(100, f.y, 1.9, GOLD, |u| panel(u, t, 4.));
        }
        for u in [0., 1.] {
            m.cord(46, f.radial(side * PI * u), 1.8, GOLD, |t| panel(u, t, 4.));
        }
        for i in 0..5 {
            let u = (i as f32 + 0.5) / 5.;
            let at = panel(u, 0.23, 6.);
            let a = side * (0.32 + (PI - 0.34) * u);
            let normal = f.radial(a);
            let tangent = f.y.cross(normal);
            m.bead(
                at,
                [tangent * 4., f.y * 9., normal * 3.],
                Finish::Metal,
                GOLD,
            );
            for hand in [-1., 1.] {
                m.cord(24, normal, 1.25, GOLD, |t| {
                    let x = 0.067 * (PI * t).sin() * (1.0 - 0.48 * t);
                    panel(u + hand * x, 0.13 + 0.36 * t, 5.)
                });
            }
        }
    }
    m
}

fn profile(x: f32, points: &[(f32, f32)]) -> f32 {
    for pair in points.windows(2) {
        let [(a, lo), (b, hi)] = [pair[0], pair[1]];
        if x <= b {
            return lo + (hi - lo) * ((x - a) / (b - a)).clamp(0., 1.);
        }
    }
    points[points.len() - 1].1
}

/// Radius of a sleeve at the shoulder.
const HEAD: f32 = 73.;
/// How far its top leans to the neck.
const LEAN: f32 = 14.;

fn sleeve([hand, elbow, arm]: [Frame; 3], side: usize, dye: Dye, p: &CausalDeformParams) -> Piece {
    let mut m = Piece::default();
    let lower = elbow.origin - hand.origin;
    let upper = arm.origin - elbow.origin;
    let axis = |t: f32| {
        let w = smoothstep01((t - 0.32) / 0.27);
        let origin = if t < 0.46 {
            hand.origin + lower * (t / 0.46)
        } else {
            elbow.origin + upper * ((t - 0.46) / 0.54)
        };
        Frame::new(origin, lower.lerp(upper, w), elbow.z.lerp(arm.z, w))
    };
    let puff = puff(p);
    let shape = |a: f32, t: f32, offset: f32| {
        let f = axis(t);
        let cuff = (1. - smoothstep01(t / 0.48)).powi(2);
        let r = profile(
            t,
            &[
                (-0.05, 101.),
                (0., 94.),
                (0.25, 68.),
                (0.44, 51.),
                (0.58, 54.),
                (0.81, 65.),
                (0.96, HEAD),
                (1.02, 70.),
                (1.08, 55.),
                (1.12, 32.),
                (1.14, 1.),
            ],
        );
        let fold = 3. * (7. * a + t * 3.).sin() + 1.4 * (11. * a - 4. * t).sin();
        f.origin
            + f.radial(a)
                * (r * puff + p.wardrobe.flare * 27. * cuff + fold * (cuff + 0.34) + offset)
            - f.x
                * (if side == 0 { 1. } else { -1. })
                * (18. * cuff + LEAN * smoothstep01((t - 0.85) / 0.22))
    };
    m.loft(64, 54, Finish::Cloth, dye, |a, t| shape(a, 1.14 * t, 0.));
    m.loft(64, 11, Finish::Cloth, INK, |a, t| shape(a, 0.19 * t, 3.));
    m.loft(64, 4, Finish::Cloth, ROSE, |a, t| shape(a, 0.036 * t, 4.));
    m.loft(64, 6, Finish::Cloth, ROSE, |a, t| shape(-a, 0.17 * t, -3.));
    m.loft(64, 2, Finish::Leather, ROSE, |a, t| {
        shape(-a, 0., -3. + 7. * t)
    });
    m.loft(64, 7, Finish::Leather, PLUM, |a, t| {
        shape(a, 0.78 + 0.105 * t, 3.)
    });
    for t in [0.036, 0.19, 0.22, 0.78, 0.885] {
        m.cord(64, axis(t).y, 1.7, GOLD, |u| shape(TAU * u, t, 4.));
    }
    for k in 0..8 {
        let a = TAU * k as f32 / 8.;
        m.cord(24, axis(0.).radial(a), 1.65, GOLD, |u| {
            shape(
                a + 0.21 * (TAU * u).sin(),
                0.185 + 0.175 * (u * PI).sin(),
                4.,
            )
        });
        m.bead(
            shape(a, 0.125, 5.),
            axis(0.).axes(3.5, 8., 3.5),
            Finish::Metal,
            GOLD,
        );
    }
    m
}

fn boots(
    model: &Fitting,
    [foot, knee, toe]: [Frame; 3],
    side: usize,
    p: &CausalDeformParams,
) -> Piece {
    let shin = knee.origin - foot.origin;
    let axis = Frame::new(foot.origin, shin, knee.z);
    let mut m = Piece::default();
    let factor = (1. + p.body_fat * 0.28 + p.leg_muscle * 0.18).clamp(0.90, 1.55)
        * (1. - 0.125 * p.limb_taper.clamp(0., 1.));
    // Fit the calf and the ankle in shin space, including the rear of the
    // leg between the knee and Achilles tendon.
    let mut calf = [0.0f32; 45];
    let mut back = [0.0f32; 45];
    let mut front = [0.0f32; 45];
    for (v, pt) in model.skin.vertices.iter().zip(model.posed) {
        if (v.pos.x > 0.) != (side == 0) || !(0.083..0.53).contains(&v.pos.y) {
            continue;
        }
        let local = axis.local(pt.pos / model.scale);
        let row = (local.y / shin.length() * 48.).round() as i32;
        for k in (row - 2).max(0)..=(row + 2).min(44) {
            let ease = (k - row).abs() as f32;
            let j = k as usize;
            calf[j] = calf[j].max(local.x.abs() - ease);
            back[j] = back[j].max(-local.z - ease);
            front[j] = front[j].max(local.z - ease);
        }
    }
    let stocking = |a: f32, t: f32, extra: f32| {
        let (s, c) = a.sin_cos();
        let r = profile(
            t,
            &[
                (0., 39.),
                (0.10, 33.),
                (0.21, 34.),
                (0.43, 46.),
                (0.62, 54.),
                (0.79, 51.),
                (0.92, 48.),
            ],
        ) * factor;
        let u = t * 48.0;
        let j = u as usize;
        let sample = |pts: &[f32; 45]| pts[j] + u.fract() * (pts[j + 1] - pts[j]);
        let width = (sample(&calf) + 4.).max(r);
        let rear = (sample(&back) + 5.).max(r * 1.07 + 22. * (PI * t).sin() - 4.);
        let nose = (sample(&front) + 5.).max(r * 1.07 - 22. * (PI * t).sin() + 4.);
        let contour = |x: f32| x.signum() * x.abs().powf(0.84);
        axis.at(
            contour(s) * (width + extra),
            t * shin.length(),
            (nose - rear) * 0.5 + contour(c) * ((nose + rear) * 0.5 + extra),
        )
    };
    m.loft(56, 40, Finish::Cloth, SILK, |a, t| {
        stocking(a, t * 0.87, 0.)
    });
    m.loft(56, 6, Finish::Cloth, ROSE, |a, t| {
        stocking(a, 0.762 + t * 0.087, 1.8)
    });
    for t in [0.76, 0.85] {
        m.cord(56, axis.y, 1.6, GOLD, |u| stocking(TAU * u, t, 2.5));
    }
    let a = if side == 0 { 0.78 } else { -0.78 };
    let tag = Frame::new(stocking(a, 0.80, 6.), axis.y, axis.radial(a));
    if p.wardrobe.ceremonial {
        ornaments::flower(&mut m, tag, 23.);
    } else {
        brooch(&mut m, tag, 19.);
    }
    let size = (1. + p.foot_size * 0.38).clamp(0.70, 1.48);
    let shoe = Frame::new(foot.origin, foot.y, toe.origin - foot.origin);
    let shoe_at = |a: f32, y: f32, w: f32, l: f32, z: f32| {
        let (s, c) = a.sin_cos();
        // A rounded toe box has a broad, nearly flat front and heel.
        let oval = |v: f32| v.signum() * v.abs().powf(0.57);
        let splay = if side == 0 { 1.0 } else { -1.0 };
        let at = shoe.at(
            size * (w * oval(s) - splay * (5.0 + 4.0 * c)),
            size * y,
            size * (z + l * oval(c)),
        );
        foot.flex(toe, size, at)
    };
    // Adjacent bands share the same section on both sides of the
    // change of material. Do not leave a slit at the edge of the welt.
    let welt = |a: f32, t: f32| shoe_at(a, -71. + 30. * t, 55., 125., 67.);
    m.loft(64, 4, Finish::Leather, INK, |a, t| welt(a, t * 0.5));
    m.loft(64, 4, Finish::Leather, PLUM, |a, t| welt(a, 0.5 + t * 0.5));
    m.cord(64, shoe.y, 1.9, GOLD, |u| welt(TAU * u, 0.5));
    m.sole(64, INK, |a| welt(a, 0.));
    let upper = |a: f32, t: f32| {
        let w = profile(t, &[(0., 55.), (0.21, 53.), (0.55, 47.), (1., 42.)]);
        let l = profile(
            t,
            &[
                (0., 125.),
                (0.12, 124.),
                (0.21, 110.),
                (0.38, 82.),
                (0.56, 60.),
                (0.76, 50.),
                (1., 48.),
            ],
        );
        // The toe follows the foot. Above the instep the leather folds
        // around the shin, with enough clearance for the stocking beneath.
        let y = -41. + 111. * t;
        let toe_box = shoe_at(a, y, w, l, l - 58. + 10. * t);
        let bend = smoothstep01((t - 0.42) / 0.39);
        let shaft = stocking(
            a,
            (y * size / shin.length()).clamp(0., 0.86),
            9. + 4. * (1. - t),
        );
        toe_box.lerp(shaft, bend)
    };
    m.loft(64, 32, Finish::Leather, INK, upper);
    m.loft(64, 3, Finish::Leather, INK, |a, t| {
        upper(a, 1.).lerp(stocking(a, (70. * size / shin.length()).min(0.86), -1.), t)
    });
    for t in [0.73, 0.98] {
        m.cord(64, axis.y, 1.65, GOLD, |u| {
            upper(TAU * u, t) + axis.radial(TAU * u) * 0.9
        });
    }
    for side in [-1., 1.] {
        m.cord(28, shoe.z, 1.25, GOLD, |t| {
            let a = side * (0.83 - 0.69 * t);
            upper(a, 0.16 + 0.49 * t) + shoe.radial(a) * 1.5
        });
    }
    for t in [0.28, 0.40, 0.52] {
        m.cord(20, shoe.z, 2.0, PLUM, |u| {
            upper((u - 0.5) * 1.6, t) + shoe.y * 2.
        });
    }
    m.bead(
        upper(0., 0.86),
        axis.axes(10., 12., 5.),
        Finish::Metal,
        GOLD,
    );
    m
}

fn headdress(head: Frame, p: &CausalDeformParams, dye: Dye) -> Piece {
    let k = (1. + p.head_size * 0.28).clamp(0.72, 1.38);
    let width = k * (1. + p.head_width * 0.24);
    let height = k * (1. + p.head_elongation * 0.22);
    let f = Frame::new(
        head.at(0., height * 135., 3. * k),
        head.y + head.x * 0.105 - head.z * 0.028,
        head.z,
    );
    let mut m = Piece::default();
    let cap = |a: f32, t: f32| {
        let r = if p.wardrobe.ceremonial {
            profile(
                t,
                &[
                    (0., 116.),
                    (0.18, 120.),
                    (0.81, 124.),
                    (0.91, 121.),
                    (0.95, 96.),
                    (1., 0.6),
                ],
            )
        } else {
            profile(
                t,
                &[
                    (0., 116.),
                    (0.28, 120.),
                    (0.50, 126.),
                    (0.69, 115.),
                    (0.85, 86.),
                    (0.98, 33.),
                    (1., 0.6),
                ],
            )
        };
        f.at(
            (a.sin() * r - if p.wardrobe.ceremonial { 0. } else { 18. * t }) * width,
            t * 98. * height,
            (a.cos() * r * 1.11 - 6. * t) * k,
        )
    };
    m.loft(96, 32, Finish::Cloth, dye, cap);
    m.loft(96, 7, Finish::Leather, INK, |a, t| {
        cap(a, 0.30 * t) + f.radial(a) * 2.
    });
    m.loft(96, 5, Finish::Cloth, ROSE, |a, t| {
        cap(a, 0.19 + 0.09 * t) + f.radial(a) * 3.
    });
    for t in [0., 0.18, 0.29] {
        m.cord(96, f.y, 1.55, GOLD, |u| {
            cap(TAU * u, t) + f.radial(TAU * u) * 3.
        });
    }
    let brim = |a: f32, u: f32| {
        let (s, c) = a.sin_cos();
        f.at(
            s * (92. + 38. * u) * width,
            (1. - u * (6. + 4. * c)) * height,
            c * (103. + u * (39. + 10. * c)) * k,
        )
    };
    m.loft(112, 8, Finish::Leather, INK, |a, t| brim(a, 1. - t));
    m.loft(112, 8, Finish::Cloth, PLUM, |a, t| brim(a, t) - f.y * 4.);
    m.loft(112, 2, Finish::Leather, INK, |a, t| {
        brim(a, 1.) - f.y * (4. * (1. - t))
    });
    m.cord(112, f.y, 1.4, GOLD, |u| brim(TAU * u, 1.));
    if p.wardrobe.ceremonial {
        ornaments::crown(&mut m, f, k, dye);
        return m;
    }
    // Wing-shaped gold pin and a pair of suspended drop earrings.
    for side in [-1., 1.] {
        let a = side * 1.37;
        let start = brim(a, 0.93) - f.y * 3.;
        let end = start - head.y * (108. * height) + head.x * (side * 7.);
        m.cord(20, head.z, 1.2, GOLD, |t| start.lerp(end, t));
        for y in [0.06, 0.36, 0.77, 1.] {
            m.bead(
                start.lerp(end, y),
                head.axes(3.2, 4.6, 3.2),
                Finish::Metal,
                GOLD,
            );
        }
        m.bead(
            end - head.y * 13.,
            head.axes(4.6, 11., 4.6),
            Finish::Stone,
            JADE,
        );
        for offset in [0., 1.] {
            m.cord(32, f.y, 1.2, GOLD, |t| {
                cap(
                    side * (0.14 + 0.47 * t),
                    0.33 + t * 0.17 + offset * 0.07 * (t * PI).sin(),
                ) + f.radial(side * (0.14 + 0.47 * t)) * 3.5
            });
        }
    }
    let pin = cap(0., 0.32) + f.z * 8.;
    brooch(&mut m, Frame { origin: pin, ..f }, 25.);
    for (a, t, r) in [(-0.82, 0.40, 27.), (-1.16, 0.31, 17.), (-1.08, 0.63, 14.)] {
        let flower = Frame::new(cap(a, t) + f.radial(a) * 7., f.y, f.radial(a));
        for j in 0..10 {
            let b = j as f32 * PI * 0.4 + if j >= 5 { 0.63 } else { 0. };
            let dir = flower.x * b.sin() + flower.y * b.cos();
            let tangent = flower.x * b.cos() - flower.y * b.sin();
            let len = if j >= 5 { 0.73 * r } else { r };
            m.bead(
                flower.origin + dir * len * 0.55 + flower.z * if j >= 5 { 5. } else { 0. },
                [
                    tangent * len * 0.37,
                    dir * len * 0.58,
                    flower.z * len * 0.21,
                ],
                Finish::Cloth,
                if j >= 5 { [0.78, 0.085, 0.064] } else { ROSE },
            );
        }
        m.bead(
            flower.origin + flower.z * 10.,
            flower.axes(r * 0.19, r * 0.19, 4.),
            Finish::Metal,
            GOLD,
        );
    }
    m
}

pub(super) fn build(
    asset: &SculptedCharacterAsset,
    skin: &SculptedSubmesh,
    posed: &[EvaluatedVertex],
    mats: &[Mat4],
    p: &CausalDeformParams,
    height: f32,
) -> Vec<EvaluatedSculptedSubmesh> {
    let scale = 0.001 * height;
    let model = Fitting {
        asset,
        skin,
        posed,
        mats,
        scale,
    };
    let dye = [
        p.outfit_color_linear[0],
        p.outfit_color_linear[1],
        p.outfit_color_linear[2],
    ];
    use super::atelier::Garment::*;
    use BoneRole::*;
    let female = asset.gender == studio_schema::CharacterGender::Female;
    let wears = |g| female && !p.painted_cut() && p.wears(g);
    // Custom imports may omit joints. Fit only the supported pieces.
    let dress = if wears(Jacket) || wears(Skirt) {
        let ends = model.anchor(Hips).zip(model.anchor(Neck));
        ends.map(|(hip, neck)| Dress::fit(&model, hip, neck))
    } else {
        None
    };
    let model = &model;
    let chain = |roles: [BoneRole; 3]| {
        let [a, b, c] = roles.map(|r| model.anchor(r));
        Some([a?, b?, c?])
    };
    let sleeves = [0, 1].map(|side| {
        let bones = [[HandL, LowerArmL, UpperArmL], [HandR, LowerArmR, UpperArmR]][side];
        let worn = wears([SleeveLeft, SleeveRight][side]);
        let whole = p.limb_presence[side] == LimbState::Full;
        chain(bones).filter(|_| worn && whole)
    });
    let heads = sleeves.iter().zip([-1., 1.]).filter_map(|(arm, inward)| {
        let [_, elbow, arm] = (*arm)?;
        Some([arm.origin + arm.x * (inward * LEAN), elbow.origin])
    });
    let heads: Vec<_> = heads.collect();
    let mut cuts: Vec<Cut> = Vec::new();
    if let Some(d) = &dress {
        if wears(Jacket) {
            let heads = &heads;
            cuts.push(Box::new(move || {
                Some((Jacket.id(), jacket(d, heads, dye, p)))
            }));
        }
        if wears(Skirt) {
            cuts.push(Box::new(move || Some((Skirt.id(), skirt(d, dye, p)))));
        }
    }
    if wears(Hat) {
        if let Some(head) = model.anchor(Head) {
            cuts.push(Box::new(move || Some((Hat.id(), headdress(head, p, dye)))));
        }
    }
    for side in 0..2 {
        let sleeve_slot = [SleeveLeft, SleeveRight][side];
        let boot_slot = [BootLeft, BootRight][side];
        if p.limb_presence[side] == LimbState::Full {
            if let Some(arm) = sleeves[side] {
                cuts.push(Box::new(move || {
                    Some((sleeve_slot.id(), sleeve(arm, side, dye, p)))
                }));
            }
            let hand = p.wardrobe.hands[side];
            if hand.active() {
                let mounts = asset.hand_mounts.iter();
                cuts.extend(mounts.map(|m| -> Cut { Box::new(move || m.make(model, side, hand)) }));
            }
        }
        if p.limb_presence[side + 2] == LimbState::Full {
            let leg = [[FootL, LowerLegL, ToesL], [FootR, LowerLegR, ToesR]][side];
            if let Some(leg) = chain(leg).filter(|_| wears(boot_slot)) {
                cuts.push(Box::new(move || {
                    Some((boot_slot.id(), boots(model, leg, side, p)))
                }));
            }
        }
    }
    let made = share_out(&cuts, 6, |cut| {
        let (id, piece) = cut()?;
        let mut sm = piece.finish(scale, id);
        for v in &mut sm.vertices {
            v.part_id = id;
            if id < 210 {
                let rgb = &mut v.color[..3];
                if rgb == JADE {
                    rgb.copy_from_slice(&p.wardrobe.trim.color());
                } else if rgb == GOLD && p.wardrobe.silver {
                    rgb.copy_from_slice(&hands::SILVER);
                }
            }
        }
        Some(sm)
    });
    made.into_iter().flatten().collect()
}

/// Makes a piece of the costume with the id of its slot.
type Cut<'a> = Box<dyn Fn() -> Option<(u32, Piece)> + Send + Sync + 'a>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blender_asset::{couture::tests::asset, EvaluatedSculptedCharacter};
    use crate::deform_sculpted_character;
    use studio_schema::MeshDetailLevel;

    fn model() -> &'static SculptedCharacterAsset {
        asset("female")
    }

    /// The heads of the sleeves used to come through the yoke in a ragged line.
    #[test]
    fn the_yoke_hangs_over_the_sleeves() {
        let asset = model();
        let bone = |role| asset.bones.iter().position(|b| b.role == role).unwrap();
        for (raised, fat) in [(0.0, 0.0), (30.0, 0.0), (60.0, 0.0), (0.0, 0.8)] {
            let mut p = CausalDeformParams::astra();
            p.shoulder_abduction_deg = raised;
            p.body_fat = fat;
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
            for (role, side, sleeve) in [
                (BoneRole::UpperArmL, 1., 203),
                (BoneRole::UpperArmR, -1., 205),
            ] {
                let joint =
                    ch.pose.mats[bone(role)].transform_point3(asset.bones[bone(role)].head_rest);
                // Height of the cloth over a place, seen from above.
                let top = |id: u32, at: Vec2| {
                    let piece = ch
                        .submeshes
                        .iter()
                        .find(|m| m.vertices[0].part_id == id)
                        .unwrap();
                    let mut top = f32::MIN;
                    for t in piece.indices.chunks_exact(3) {
                        let [a, b, c] = [0, 1, 2].map(|k| piece.vertices[t[k] as usize].pos);
                        let flat = |v: Vec3| Vec2::new(v.x, v.z);
                        let (u, v, w) = (flat(b - a), flat(c - a), at - flat(a));
                        let det = u.perp_dot(v);
                        let (s, t) = (w.perp_dot(v) / det, u.perp_dot(w) / det);
                        if det.abs() > 1e-12 && s >= 0. && t >= 0. && s + t <= 1. {
                            top = top.max(a.y + s * (b.y - a.y) + t * (c.y - a.y));
                        }
                    }
                    top
                };
                for (x, z) in [-0.03, -0.01, 0.01]
                    .into_iter()
                    .flat_map(|x| [-0.03, 0., 0.03].map(|z| (x, z)))
                {
                    let at = Vec2::new(joint.x + side * x, joint.z + z);
                    let over = top(200, at) - top(sleeve, at);
                    assert!(over > 0.001, "{sleeve} at {raised} {fat} {x} {z}: {over}");
                }
            }
        }
    }

    // Orthographic depth test in a small region. Compare both faces of
    // the opaque garment with the same posed skin at each sampling point.
    fn coverage(ch: &EvaluatedSculptedCharacter, center: Vec2, extent: Vec2, label: &str) {
        let mut rays = vec![[f32::NEG_INFINITY; 4]; 64 * 64];
        for m in &ch.submeshes {
            let layer = match m.material_id {
                7 | 18 => 0,
                19 => 2,
                _ => continue,
            };
            let to_pixel = |v: Vec3| (v.truncate() - center) / extent * 32.0 + Vec2::splat(32.);
            for tri in m.indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| m.vertices[i as usize].pos);
                let [p, q, r] = [a, b, c].map(to_pixel);
                let lo = p.min(q).min(r).ceil().max(Vec2::ZERO);
                let hi = p.max(q).max(r).floor().min(Vec2::splat(63.));
                if lo.x > hi.x || lo.y > hi.y {
                    continue;
                }
                let u = q - p;
                let v = r - p;
                let det = u.perp_dot(v);
                if det.abs() < 1e-8 {
                    continue;
                }
                for y in lo.y as usize..=hi.y as usize {
                    for x in lo.x as usize..=hi.x as usize {
                        let d = Vec2::new(x as f32, y as f32) - p;
                        let s = d.perp_dot(v) / det;
                        let t = u.perp_dot(d) / det;
                        if s >= 0. && t >= 0. && s + t <= 1. {
                            let z = a.z + s * (b.z - a.z) + t * (c.z - a.z);
                            let ray = &mut rays[y * 64 + x];
                            ray[layer] = ray[layer].max(z);
                            ray[layer + 1] = ray[layer + 1].max(-z);
                        }
                    }
                }
            }
        }
        let mut count = 0;
        let mut exposed = 0;
        for [front, back, coat_front, coat_back] in rays {
            if front.is_finite() {
                count += 1;
                if front > coat_front || back > coat_back {
                    exposed += 1;
                }
            }
        }
        assert!(count > 300, "{label}: insufficient probes {count}");
        assert_eq!(
            exposed, 0,
            "{label}: skin or hair outside cloth, {exposed} of {count}"
        );
    }

    fn pieces(ch: &EvaluatedSculptedCharacter) -> Vec<&EvaluatedSculptedSubmesh> {
        ch.submeshes
            .iter()
            .filter(|m| m.material_id == 19)
            .collect()
    }

    #[test]
    fn atelier_independent_slots_follow_both_skeletons_and_hide_with_limbs() {
        use crate::blender_asset::atelier::{slot, Digit, Garment, Hand};
        for sex in ["female", "male"] {
            let asset = asset(sex);
            let mut p = CausalDeformParams::default();
            let eval = |p: &CausalDeformParams| {
                deform_sculpted_character(asset, p, MeshDetailLevel::Draft)
            };
            let default = eval(&p);
            p.wardrobe.hands = [Hand {
                bracelet: true,
                rings: [true; 5],
                ..Hand::default()
            }; 2];
            if sex == "female" {
                p.toggle_piece(Garment::SleeveLeft);
                p.toggle_piece(Garment::Hat);
            }
            let count = if sex == "female" { 14 } else { 12 };
            let rest = eval(&p);
            assert_eq!(pieces(&rest).len(), count);
            assert_eq!(default.causal_hashes.l1, rest.causal_hashes.l1);
            // Clothing leaves L2 alone, apart from the fixed chest that every
            // youthful costume part brings along.
            let mut same_chest = CausalDeformParams::default();
            if sex == "female" {
                assert!(p.youthful());
                same_chest.toggle_piece(Garment::BootRight);
            }
            assert_eq!(eval(&same_chest).causal_hashes.l2, rest.causal_hashes.l2);
            assert_ne!(default.causal_hashes.l3, rest.causal_hashes.l3);
            p.action.shoulder = [23., -17.];
            p.action.elbow = [33., 62.];
            p.hand_size = 0.45;
            let posed = eval(&p);
            let mut ids = std::collections::HashSet::new();
            for (a, b) in pieces(&rest).iter().zip(pieces(&posed)) {
                let id = b.vertices[0].part_id;
                let (name, joint) = slot(id).unwrap();
                assert!(ids.insert(id));
                assert_eq!(b.name, name);
                assert!(asset.bones.iter().any(|b| b.name == joint), "{joint}");
                assert!(b
                    .vertices
                    .iter()
                    .all(|v| v.part_id == id && v.pos.is_finite() && v.normal.is_normalized()));
                assert_eq!(a.indices, b.indices);
                if id >= 210 {
                    assert!(a.vertices[0].pos.distance(b.vertices[0].pos) > 0.03);
                    let grip = posed.hand_focus[usize::from(id >= 220)].unwrap();
                    assert!(b.vertices[0].pos.distance(grip) < 0.17);
                }
            }
            for d in Digit::ALL {
                assert!(ids.contains(&d.id(false)) && ids.contains(&d.id(true)));
            }
            p.limb_presence[0] = LimbState::Stump;
            let missing = eval(&p);
            assert!(missing.hand_focus[0].is_none());
            assert!(pieces(&missing)
                .iter()
                .all(|m| matches!(m.vertices[0].part_id, 202 | 220..=225)));
            assert_eq!(
                pieces(&missing)
                    .iter()
                    .filter(|m| m.vertices[0].part_id >= 220)
                    .count(),
                6
            );
        }
    }

    #[test]
    fn atelier_phalanges_and_nails_follow_curl_without_moving_the_other_hand() {
        let asset = model();
        let mut p = CausalDeformParams::camellia();
        let eval =
            |p: &CausalDeformParams| deform_sculpted_character(asset, p, MeshDetailLevel::Draft);
        let straight = eval(&p);
        p.finger_curl[0] = 0.81;
        let curled = eval(&p);
        let part = |ch: &EvaluatedSculptedCharacter, id| {
            ch.submeshes
                .iter()
                .find(|m| m.vertices.first().is_some_and(|v| v.part_id == id))
                .unwrap()
                .vertices[0]
                .pos
        };
        for id in 230..=234 {
            assert!(part(&straight, id).distance(part(&curled, id)) > 0.001);
            assert_eq!(part(&straight, id + 10), part(&curled, id + 10));
        }
        assert_ne!(straight.causal_hashes.l1, curled.causal_hashes.l1);
        p.wardrobe.hands[0].second = true;
        let distal = eval(&p);
        assert_eq!(distal.causal_hashes.l1, curled.causal_hashes.l1);
        assert_ne!(distal.causal_hashes.l3, curled.causal_hashes.l3);
        assert!(part(&distal, 251).distance(part(&curled, 211)) > 0.009);
        assert_eq!(part(&curled, 231), part(&distal, 231));
        assert_eq!(part(&straight, 221), part(&distal, 221));
        p.wardrobe.hands[1].polish = false;
        assert!(pieces(&eval(&p))
            .iter()
            .all(|m| !(240..=244).contains(&m.vertices[0].part_id)));
    }

    #[test]
    fn atelier_eye_patterns_are_distinct_on_both_eyes_without_moving_geometry() {
        use crate::blender_asset::atelier::Motif;
        let asset = model();
        let mut p = CausalDeformParams::camellia();
        p.toggle_drawing(true);
        let mut samples = vec![];
        for motif in Motif::ALL {
            p.motif = motif;
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
            let eyes: Vec<_> = ch
                .submeshes
                .iter()
                .filter(|m| m.material_id == 10 && m.layer == SubmeshLayer::L3Eyes)
                .collect();
            assert_eq!(eyes.len(), 2);
            for eye in eyes {
                let colors: Vec<_> = eye.vertices.iter().map(|v| v.color).collect();
                assert!(colors.iter().any(|v| v[0] > 0.99));
                assert!(colors.iter().any(|v| v[0] < 0.1));
                for (old, hash, prev) in &samples {
                    if *prev != motif {
                        assert_ne!(*old, colors);
                        assert_ne!(*hash, ch.causal_hashes.l3);
                    }
                }
                samples.push((colors, ch.causal_hashes.l3, motif));
            }
        }
    }
    #[test]
    fn outfit_is_removable_without_repainting_or_reshaping_the_body() {
        let asset = model();
        let mut p = CausalDeformParams::astra();
        // Hanging arms give way to the coat, raised ones never touch it.
        p.shoulder_abduction_deg = 20.0;
        let dressed = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        p.outfit_style = 0;
        let bare = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        assert!(pieces(&bare).is_empty());
        assert_eq!(pieces(&dressed).len(), 7);
        assert_eq!(dressed.causal_hashes.l1, bare.causal_hashes.l1);
        assert_eq!(dressed.causal_hashes.l2, bare.causal_hashes.l2);
        assert_ne!(dressed.causal_hashes.l3, bare.causal_hashes.l3);
        let [a, b] =
            [&dressed, &bare].map(|ch| ch.submeshes.iter().find(|m| m.material_id == 7).unwrap());
        assert_eq!(a.indices, b.indices);
        assert_eq!(a.vertices.len(), b.vertices.len());
        for (x, y) in a.vertices.iter().zip(&b.vertices) {
            assert_eq!(x.pos, y.pos);
            assert_eq!(x.color, y.color);
            assert_eq!(x.normal, y.normal);
        }
        assert_eq!(
            dressed.total_verts - bare.total_verts,
            pieces(&dressed)
                .iter()
                .map(|m| m.vertices.len())
                .sum::<usize>()
        );
        assert_eq!(
            dressed.total_tris - bare.total_tris,
            pieces(&dressed)
                .iter()
                .map(|m| m.indices.len() / 3)
                .sum::<usize>()
        );
    }

    #[test]
    fn fitting_tracks_edited_waist_and_moving_limbs_without_changing_topology() {
        let asset = model();
        let mut p = CausalDeformParams::astra();
        let before = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
        p.head_yaw_deg = 23.;
        p.action.shoulder = [32., -22.];
        p.action.knee = [25., 18.];
        p.waist_width = 0.47;
        let after = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
        assert_eq!(pieces(&after).len(), 7);
        for (j, (a, b)) in pieces(&before).iter().zip(pieces(&after)).enumerate() {
            assert_eq!(a.indices, b.indices);
            assert_eq!(a.vertices.len(), b.vertices.len());
            assert!(
                a.vertices
                    .iter()
                    .zip(&b.vertices)
                    .any(|(v, w)| v.pos.distance(w.pos) > 0.005),
                "static piece {j}"
            );
            assert!(b.vertices.iter().all(|v| v.pos.is_finite()
                && v.normal.is_normalized()
                && v.material_id == 19
                && v.layer_id == 4.0));
            assert!(b
                .indices
                .iter()
                .all(|&idx| (idx as usize) < b.vertices.len()));
        }
        p.limb_presence[0] = LimbState::Stump;
        p.limb_presence[3] = LimbState::Absent;
        let partial = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
        assert_eq!(pieces(&partial).len(), 5);
    }

    #[test]
    fn boot_collar_stays_on_the_shin_while_the_foot_flexes() {
        let asset = model();
        let mut p = CausalDeformParams::astra();
        let straight = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        p.action.ankle = [31., -30.];
        let flexed = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        for i in [4, 6] {
            let a = pieces(&straight)[i];
            let b = pieces(&flexed)[i];
            // Work relative to the stocking cuff to remove floor correction.
            let high = |m: &EvaluatedSculptedSubmesh| {
                m.vertices
                    .iter()
                    .map(|v| v.pos.y)
                    .fold(f32::NEG_INFINITY, f32::max)
            };
            let dy = high(b) - high(a);
            let mut count = 0;
            let mut drift = 0f32;
            let rim = a
                .vertices
                .iter()
                .filter(|v| v.color[..3] == INK)
                .map(|v| v.pos.y)
                .fold(f32::NEG_INFINITY, f32::max);
            for (v, w) in a.vertices.iter().zip(&b.vertices) {
                if v.color[..3] == INK && v.pos.y > rim - 0.003 {
                    count += 1;
                    drift = drift.max((v.pos.y + dy - w.pos.y).abs());
                }
            }
            assert!(count >= 32);
            assert!(
                drift < 0.002,
                "cuff moved along shin by {} mm",
                drift * 1000.
            );
        }
    }

    #[test]
    fn solid_shoes_cuffs_and_hat_cover_the_underlying_surfaces() {
        let asset = model();
        let ch =
            deform_sculpted_character(asset, &CausalDeformParams::astra(), MeshDetailLevel::Ultra);
        for x in [-0.11, 0.11] {
            coverage(&ch, Vec2::new(x, 0.044), Vec2::new(0.074, 0.038), "boot");
            coverage(&ch, Vec2::new(x, 0.35), Vec2::new(0.08, 0.065), "sock");
        }
        coverage(
            &ch,
            Vec2::new(0., ch.eye_world_y + 0.103),
            Vec2::new(0.085, 0.011),
            "hat",
        );
    }
}
