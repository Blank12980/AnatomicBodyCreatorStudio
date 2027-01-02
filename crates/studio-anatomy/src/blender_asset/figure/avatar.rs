//! The figure prepared for programs that drive it by the movements of a
//! person. It stands in the T-pose of VRM 1.0, its bones carry the names of a
//! human body, and loose parts know how they swing and what holds them back.
use super::super::couture::{eyes, visage::Mask};
use super::super::{BoneRole, CausalDeformParams, SculptedCharacterAsset};
use super::{Figure, Joint, Vec3};
use std::collections::HashMap;
use studio_math::{Mat3, Quat, Vec2};
use studio_schema::MeshDetailLevel;

mod swing;
#[cfg(test)]
mod tests;
pub use swing::{Collider, Link, Spring};

/// A figure in the T-pose. Every joint keeps the axes of the world.
#[derive(Clone, Debug)]
pub struct Avatar {
    pub figure: Figure,
    /// Bones of the human body by their names in VRM 1.0.
    pub bones: Vec<(String, usize)>,
    pub rolls: Vec<Roll>,
    pub springs: Vec<Spring>,
    pub colliders: Vec<Collider>,
    pub gaze: Gaze,
    /// Middle between the eyes, seen from the joint of the head.
    pub eyes: Vec3,
}

/// A joint inside a limb. It takes over a part of the roll of the next one,
/// so that a turned wrist does not wring the arm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    pub joint: usize,
    pub source: usize,
    pub share: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gaze {
    /// Shifts of the pictures of both eyes for the farthest look to the left
    /// and up.
    Picture { left: Vec2, up: Vec2 },
    /// The eyes turn on their joints.
    Joints,
}

/// Names in VRM 1.0 and in the asset. Limbs are added for both sides.
const TRUNK: [(&str, &str); 6] = [
    ("hips", "Hips"),
    ("spine", "Spine"),
    ("chest", "Chest"),
    ("upperChest", "UpperChest"),
    ("neck", "Neck"),
    ("head", "Head"),
];
const LIMBS: [(&str, &str); 8] = [
    ("Shoulder", "Clavicle"),
    ("UpperArm", "UpperArm"),
    ("LowerArm", "LowerArm"),
    ("Hand", "Hand"),
    ("UpperLeg", "UpperLeg"),
    ("LowerLeg", "LowerLeg"),
    ("Foot", "Foot"),
    ("Toes", "Toes"),
];
const DIGITS: [(&str, [&str; 3]); 5] = [
    ("Thumb", ["Metacarpal", "Proximal", "Distal"]),
    ("Index", ["Proximal", "Intermediate", "Distal"]),
    ("Middle", ["Proximal", "Intermediate", "Distal"]),
    ("Ring", ["Proximal", "Intermediate", "Distal"]),
    ("Little", ["Proximal", "Intermediate", "Distal"]),
];
const SIDES: [(&str, &str, f32); 2] = [("left", "L", 1.0), ("right", "R", -1.0)];

/// Joints of a figure by name.
struct Names(HashMap<String, usize>);

impl Names {
    fn new(joints: &[Joint]) -> Self {
        let all = joints.iter().enumerate();
        Self(all.map(|(i, j)| (j.name.clone(), i)).collect())
    }

    fn get(&self, name: &str) -> Option<usize> {
        self.0.get(name).copied()
    }

    /// The bones of the human body that this skeleton has.
    fn human(&self, eyes: bool) -> Vec<(String, usize)> {
        let trunk = TRUNK.map(|(vrm, own)| (vrm.to_owned(), own.to_owned()));
        let mut all: Vec<_> = trunk.into_iter().collect();
        for (side, own_side, _) in SIDES {
            if eyes {
                all.push((format!("{side}Eye"), format!("Eye.{own_side}")));
            }
            let limbs =
                LIMBS.map(|(vrm, own)| (format!("{side}{vrm}"), format!("{own}.{own_side}")));
            all.extend(limbs);
            for (digit, parts) in DIGITS {
                for (k, part) in parts.into_iter().enumerate() {
                    let own = format!("{digit}_0{}.{own_side}", k + 1);
                    all.push((format!("{side}{digit}{part}"), own));
                }
            }
        }
        all.into_iter()
            .filter_map(|(vrm, own)| Some((vrm, self.get(&own)?)))
            .collect()
    }
}

/// How every joint gets from the pose of the figure to the T-pose.
struct Stretch {
    turns: Vec<Quat>,
    heads: Vec<Vec3>,
}

impl Stretch {
    /// `tips` are the far ends of the bones.
    fn new(joints: &[Joint], tips: &[Vec3], names: &Names) -> Self {
        let wanted = Self::directions(joints, tips, names);
        let mut turns: Vec<Quat> = Vec::with_capacity(joints.len());
        let mut heads: Vec<Vec3> = Vec::with_capacity(joints.len());
        for (i, joint) in joints.iter().enumerate() {
            let (turn, head) = joint.parent.map_or((Quat::IDENTITY, joint.head), |p| {
                let way = turns[p] * (joint.head - joints[p].head);
                (turns[p], heads[p] + way)
            });
            turns.push(match wanted.get(&i) {
                Some(Aim::Along { is, to }) => {
                    Quat::from_rotation_arc((turn * *is).normalize_or(*to), *to) * turn
                }
                Some(Aim::Turn(own)) => *own,
                None => turn,
            });
            heads.push(head);
        }
        // The joint between the elbow and the wrist shares their roll.
        for (_, side, _) in SIDES {
            let [Some(elbow), Some(twist), Some(hand)] =
                ["LowerArm", "ForearmTwist", "Hand"].map(|n| names.get(&format!("{n}.{side}")))
            else {
                continue;
            };
            let roll = turns[hand] * turns[elbow].inverse();
            let angle = 2.0 * roll.x.atan2(roll.w);
            let angle = angle - std::f32::consts::TAU * (angle / std::f32::consts::TAU).round();
            turns[twist] = Quat::from_rotation_x(angle * WRIST_SHARE) * turns[elbow];
        }
        Self { turns, heads }
    }

    fn directions(joints: &[Joint], tips: &[Vec3], names: &Names) -> HashMap<usize, Aim> {
        let mut aims = HashMap::new();
        let head = |i: usize| joints[i].head;
        for (_, side, sign) in SIDES {
            let get = |name: &str| names.get(&format!("{name}.{side}"));
            let out = Vec3::X * sign;
            let along = |from: &str, to: &str, way: Vec3| {
                let from = get(from)?;
                let is = head(get(to)?) - head(from);
                Some((from, Aim::Along { is, to: way }))
            };
            aims.extend(along("UpperArm", "LowerArm", out));
            aims.extend(along("LowerArm", "Hand", out));
            for (digit, _) in DIGITS {
                let way = if digit == "Thumb" {
                    (out + Vec3::Z).normalize()
                } else {
                    out
                };
                let [first, second, third] = [1, 2, 3].map(|k| format!("{digit}_0{k}"));
                aims.extend(along(&first, &second, way));
                aims.extend(along(&second, &third, way));
                if let Some(last) = get(&third) {
                    let is = tips[last] - head(last);
                    aims.insert(last, Aim::Along { is, to: way });
                }
            }
            aims.extend(along("UpperLeg", "LowerLeg", Vec3::NEG_Y));
            aims.extend(along("LowerLeg", "Foot", Vec3::NEG_Y));
            // The palm faces the ground and the thumb is in front.
            if let [Some(wrist), Some(middle), Some(index), Some(little)] =
                ["Hand", "Middle_01", "Index_01", "Little_01"].map(get)
            {
                let long = (head(middle) - head(wrist)).normalize_or(out);
                let wide = (head(index) - head(little)).reject_from(long);
                let wide = wide.normalize_or(Vec3::Z);
                let own = Mat3::from_cols(long, wide, long.cross(wide));
                let level = Mat3::from_cols(out, Vec3::Z, out.cross(Vec3::Z));
                aims.insert(
                    wrist,
                    Aim::Turn(Quat::from_mat3(&(level * own.transpose()))),
                );
            }
            // The soles are level already and only turn straight ahead.
            if let [Some(ankle), Some(toes)] = ["Foot", "Toes"].map(get) {
                let way = head(toes) - head(ankle);
                let ahead = Quat::from_rotation_y(-way.x.atan2(way.z));
                aims.insert(ankle, Aim::Turn(ahead));
            }
        }
        aims
    }

    /// Brings the surfaces along. The way back is the plain blend of joints
    /// that every engine uses, so with lowered arms the model has exactly
    /// the shape that the studio shows.
    fn apply(&self, figure: &mut Figure) {
        let back: Vec<(Mat3, Vec3)> = figure
            .joints
            .iter()
            .zip(self.turns.iter().zip(&self.heads))
            .map(|(joint, (turn, head))| {
                let turn = Mat3::from_quat(turn.inverse());
                (turn, joint.head - turn * *head)
            })
            .collect();
        let mut sole = f32::INFINITY;
        for mesh in &mut figure.meshes {
            let binds = mesh.joints.iter().zip(&mesh.weights);
            for (v, (joints, weights)) in mesh.vertices.iter_mut().zip(binds) {
                let (mut turn, mut shift) = (Mat3::ZERO, Vec3::ZERO);
                for (&j, &w) in joints.iter().zip(weights) {
                    let (own, way) = back[usize::from(j)];
                    turn += own * w;
                    shift += way * w;
                }
                v.pos = turn.inverse() * (v.pos - shift);
                v.normal = (turn.transpose() * v.normal).normalize_or(v.normal);
                sole = sole.min(v.pos.y);
            }
        }
        for (joint, head) in figure.joints.iter_mut().zip(&self.heads) {
            joint.head = *head;
        }
        // Straight legs reach a little deeper.
        if sole.is_finite() {
            for joint in &mut figure.joints {
                joint.head.y -= sole;
            }
            for v in figure.meshes.iter_mut().flat_map(|m| &mut m.vertices) {
                v.pos.y -= sole;
            }
        }
    }
}

enum Aim {
    /// The way of a bone in the figure and in the T-pose.
    Along { is: Vec3, to: Vec3 },
    /// The whole turn, whatever the parent does.
    Turn(Quat),
}

/// Part of the roll of the hand that the joint in the forearm takes over.
const WRIST_SHARE: f32 = 0.5;

impl Avatar {
    /// The character of `params` without its pose, mood and motion.
    #[must_use]
    pub fn build(
        asset: &SculptedCharacterAsset,
        params: &CausalDeformParams,
        detail: MeshDetailLevel,
    ) -> Self {
        let mut calm = params.at_ease();
        calm.hip_tilt_deg = 0.0;
        let (mut figure, tips) = Figure::compose(asset, &calm, detail);
        let names = Names::new(&figure.joints);
        Stretch::new(&figure.joints, &tips, &names).apply(&mut figure);

        let gaze = if calm.design.is_drawn() {
            let [left, up] = eyes::gaze(&calm, Mask::of(&calm, asset.gender));
            Gaze::Picture { left, up }
        } else {
            Gaze::Joints
        };
        let rolls = SIDES
            .iter()
            .filter_map(|(_, side, _)| {
                Some(Roll {
                    joint: names.get(&format!("ForearmTwist.{side}"))?,
                    source: names.get(&format!("Hand.{side}"))?,
                    share: WRIST_SHARE,
                })
            })
            .collect();
        let role = |r| asset.bones.iter().position(|b| b.role == r).unwrap_or(0);
        let place = |r| figure.joints[role(r)].head;
        let middle = 0.5 * (place(BoneRole::EyeL) + place(BoneRole::EyeR));
        let eyes = middle - place(BoneRole::Head);
        let (colliders, springs) = swing::rig(&figure, |name| names.get(name), middle);
        Self {
            bones: names.human(gaze == Gaze::Joints),
            rolls,
            springs,
            colliders,
            gaze,
            eyes,
            figure,
        }
    }
}
