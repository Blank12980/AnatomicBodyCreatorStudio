//! Size a transverse band from the posed skin of its own phalanx. Nearby
//! fingers may touch when curled, so a spatial search alone isn't sufficient.
use super::{Dye, Finish, Fitting, Frame, Piece, Vec3, GOLD, PI};
use crate::blender_asset::{
    atelier::{bracelet_id, Digit, Hand},
    BoneRole, SculptedBone, SculptedSubmesh,
};

#[derive(Debug, Clone)]
pub(in crate::blender_asset) struct Mount {
    polish: bool,
    second: bool,
    joint: usize,
    skin: Vec<usize>,
    finger: Option<Digit>,
    right: bool,
}
pub(in crate::blender_asset) fn bind(bones: &[SculptedBone], skin: &SculptedSubmesh) -> Vec<Mount> {
    let mut out = Vec::new();
    let mut lookup = vec![None; bones.len()];
    for right in [false, true] {
        for (polish, second) in [(false, false), (false, true), (true, false)] {
            for finger in Digit::ALL.into_iter().map(Some).chain([None]) {
                if (second || polish) && finger.is_none() || second && finger == Some(Digit::Thumb)
                {
                    continue;
                }
                let Some(joint) = bones.iter().position(|b| match finger {
                    Some(f) => {
                        b.name
                            == if polish {
                                f.tip(right)
                            } else if second {
                                f.second(right)
                            } else {
                                f.bone(right)
                            }
                    }
                    None => {
                        b.role
                            == if right {
                                BoneRole::HandR
                            } else {
                                BoneRole::HandL
                            }
                    }
                }) else {
                    continue;
                };
                lookup[joint] = Some(out.len());
                out.push(Mount {
                    joint,
                    skin: Vec::new(),
                    finger,
                    right,
                    polish,
                    second,
                });
            }
        }
    }
    for (i, v) in skin.vertices.iter().enumerate() {
        let Some(&Some(j)) = lookup.get(v.joints[0] as usize) else {
            continue;
        };
        out[j].skin.push(i);
    }
    out
}
pub(super) const SILVER: Dye = [0.61, 0.66, 0.77];

impl Mount {
    fn polish(
        &self,
        model: &Fitting,
        finger: Digit,
        f: Frame,
        length: f32,
        tint: Dye,
    ) -> Option<(u32, Piece)> {
        // Locate the distal pad in local skin coordinates. The nail bed
        // follows the slight bend of the finger, not the straight bone axis.
        if length <= 0.01 {
            return None;
        }
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut ridge = [f32::NEG_INFINITY; 3];
        for &idx in &self.skin {
            let q = f.local(model.posed[idx].pos / model.scale);
            let t = q.y / length;
            if (0.46..0.94).contains(&t) {
                lo = lo.min(q.x);
                hi = hi.max(q.x);
            }
            for (peak, y) in ridge.iter_mut().zip([0.5, 0.72, 0.91]) {
                *peak = peak.max(q.z - (t - y).powi(2) * length * 1.45);
            }
        }
        if hi <= lo || !ridge.iter().all(|v| v.is_finite()) {
            return None;
        }
        let mut nail = Piece::default();
        let center = 0.5 * (lo + hi);
        let width = (hi - lo) * 0.33;
        let front = |t: f32| {
            let k = (t - 0.72) * 4.7;
            ridge[1]
                + if k > 0. {
                    (ridge[2] - ridge[1]) * k
                } else {
                    (ridge[1] - ridge[0]) * k
                }
        };
        nail.loft(32, 16, Finish::Lacquer, tint, |a, t| {
            let (sn, cs) = a.sin_cos();
            let (height, ring) = ((t - 0.5) * 3.135).sin_cos();
            let u = sn.signum() * sn.abs().powf(0.74) * ring;
            let v = cs.signum() * cs.abs().powf(0.74) * ring;
            let y = 0.704 + 0.221 * v;
            let z = front(y) + length * (height * 0.042 - 0.023 - 0.026 * u * u);
            f.at(center - width * u * (1. - 0.055 * v), y * length, z)
        });
        Some((finger.id(self.right) + 20, nail))
    }

    pub(super) fn make(&self, m: &Fitting, side: usize, design: Hand) -> Option<(u32, Piece)> {
        if self.right != (side == 1) {
            return None;
        }
        let enabled = match self.finger {
            Some(_) if self.polish => design.polish,
            Some(f) => {
                design.rings[f as usize] && (f == Digit::Thumb || self.second == design.second)
            }
            None => design.bracelet,
        };
        if !enabled {
            return None;
        }
        let bone = &m.asset.bones[self.joint];
        let mat = m.mats[self.joint];
        let root = mat.transform_point3(bone.head_rest) / m.scale;
        let shaft = mat.transform_vector3(bone.tail_rest - bone.head_rest) / m.scale;
        let scale = mat.transform_vector3(Vec3::X).length() * 0.001 / m.scale;
        let wrist = self.finger.is_none();
        let s = if self.right { -1. } else { 1. };
        let outward = if self.finger == Some(Digit::Thumb) {
            Vec3::Z
        } else {
            Vec3::X * s
        };
        if let Some(finger) = self.finger.filter(|_| self.polish) {
            let tint = design.inlay.color().map(|x| 0.012 + 0.043 * x);
            return self.polish(
                m,
                finger,
                Frame::new(root, shaft, mat.transform_vector3(outward)),
                shaft.length(),
                tint,
            );
        }
        let t = if wrist {
            0.215
        } else {
            0.34 + 0.42 * design.position
        };
        let mut f = Frame::new(root + shaft * t, shaft, mat.transform_vector3(outward));
        // Project the closest cross section into the knuckle frame. Squared
        // axial distance suppresses wider skin from the joint at either end.
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut lo = -hi;
        for &i in &self.skin {
            let q = f.local(m.posed[i].pos / m.scale);
            let penalty = q.y * q.y / (if wrist { 76. } else { 18. } * scale);
            hi = hi.max(q - Vec3::splat(penalty));
            lo = lo.min(q + Vec3::splat(penalty));
        }
        if !hi.is_finite() || !lo.is_finite() {
            return None;
        }
        let c = (hi + lo) * 0.5;
        f.origin = f.at(c.x, 0., c.z);
        let size = (hi - lo) * 0.5;
        let radius = if wrist { 15. } else { 4.6 } * scale;
        let clearance = if wrist { 1.8 } else { 0.68 } * scale;
        let rx = size.x.max(radius) * if wrist { 1. } else { 0.91 } + clearance;
        let rz = size.z.max(radius) * if wrist { 1. } else { 0.93 } + clearance;
        let metal = if design.silver { SILVER } else { GOLD };
        let accent = design.inlay.color();
        let mut part = Piece::default();
        let width = if wrist {
            5.0 + 3. * design.band
        } else {
            1.25 + 2.7 * design.band
        } * scale;
        let surface = |a: f32, y: f32, d: f32| {
            let (sin, cos) = a.sin_cos();
            f.at((rx + d) * sin, y, (rz + d) * cos)
        };
        // A rolled band with rounded lips and a narrower enamel channel.
        part.loft(40, 16, Finish::Metal, metal, |a, t| {
            let (sn, cs) = (t * 2. * PI).sin_cos();
            surface(a, width * sn, scale * cs * (if wrist { 1.7 } else { 0.86 }))
        });
        part.loft(40, 3, Finish::Stone, accent, |a, t| {
            surface(
                a,
                width * (t - 0.5) * 0.85,
                scale * if wrist { 1.84 } else { 0.96 },
            )
        });
        if wrist {
            for i in 0..16 {
                let a = PI * i as f32 / 8.;
                part.bead(
                    surface(a, 0., scale * 2.),
                    f.axes(scale * 2.1, scale * 2.1, scale * 2.1),
                    Finish::Metal,
                    metal,
                );
            }
        }
        if design.gem > 0. {
            let r = design.gem * scale * if wrist { 11. } else { 5.7 };
            let at = surface(0., 0., scale * if wrist { 2.1 } else { 1.1 });
            part.bead(
                at,
                f.axes(r * 1.24, r * 1.52, r * 0.57),
                Finish::Metal,
                metal,
            );
            part.bead(
                at + f.z * r * 0.31,
                f.axes(r, r * 1.28, r * 0.66),
                Finish::Stone,
                accent,
            );
            for i in [-1., 1.] {
                part.bead(
                    at + f.y * i * r * 1.38,
                    f.axes(r * 0.2, r * 0.28, r * 0.29),
                    Finish::Metal,
                    metal,
                );
            }
        }
        Some((
            self.finger.map_or(bracelet_id(self.right), |d| {
                d.id(self.right) + if self.second { 40 } else { 0 }
            }),
            part,
        ))
    }
}
