//! Bind the external surfaces to the individual muscle bellies once per ABCS
//! asset. All lengths are in unscaled bind metres. The same muscle response
//! drives the inner mesh, adipose, skin, clothing and the inspection overlay.
use super::{
    smoothstep01, BoneRole, CausalDeformParams, MuscleRegion, Quat, SculptedBone, SculptedSubmesh,
    SculptedVertex, SubmeshLayer, Vec3,
};

#[derive(Clone, Debug, Default)]
pub(super) struct Fascia {
    fibres: Vec<Fibre>,
    surfaces: Vec<Surface>,
}

#[derive(Clone, Debug, Default)]
struct Surface {
    ends: Vec<usize>,
    links: Vec<Link>,
    fat: Vec<Padding>,
    joints: Vec<JointBlend>,
}

// A sparse correction at elbow and knee seams and over the shoulder. Linear
// blending collapses the outside radius at large flexion. Restore the
// rotational arc there while allowing the soft inner fold to compress.
#[derive(Clone, Copy, Debug)]
struct JointBlend {
    vertex: usize,
    upper: usize,
    lower: usize,
    fraction: f32,
    strength: f32,
}

impl JointBlend {
    fn bind(vertex: usize, v: &SculptedVertex, bones: &[SculptedBone]) -> Option<Self> {
        use BoneRole::*;
        let weight = |of: &dyn Fn(usize, &SculptedBone) -> bool| -> f32 {
            let own = v.joints.iter().map(|&j| usize::from(j)).zip(v.weights);
            let own = own.filter(|&(j, _)| bones.get(j).is_some_and(|b| of(j, b)));
            own.map(|(_, w)| w).sum()
        };
        for (&j, w) in v.joints.iter().zip(v.weights) {
            if !(0.0001..0.9999).contains(&w) {
                continue;
            }
            let lower = usize::from(j);
            let b = bones.get(lower)?;
            // The side of the joint that has to stay round.
            let outside = match b.role {
                LowerArmL | LowerArmR => Vec3::NEG_Z,
                LowerLegL | LowerLegR => Vec3::Z,
                UpperArmL | UpperArmR => Vec3::Y,
                _ => continue,
            };
            let upper = usize::try_from(b.parent).ok()?;
            let is_left = b.head_rest.x > 0.0;
            let proximal = weight(&|k, bone| {
                k == upper
                    || match bone.role {
                        UpperArmTwistL | UpperArmTwistR | UpperLegTwistL | UpperLegTwistR => {
                            bone.parent == b.parent
                        }
                        // Skin over the shoulder lies on both of its bones.
                        ScapulaL => b.role == UpperArmL,
                        ScapulaR => b.role == UpperArmR,
                        _ => false,
                    }
            });
            if proximal < 0.0001 {
                continue;
            }
            let distal = match (b.role, is_left) {
                (UpperArmL | UpperArmR, true) => w + weight(&|_, bone| bone.role == UpperArmTwistL),
                (UpperArmL | UpperArmR, false) => {
                    w + weight(&|_, bone| bone.role == UpperArmTwistR)
                }
                _ => w,
            };
            let local = v.pos - b.head_rest;
            let strength = 0.82
                * (distal + proximal)
                * smoothstep01((outside.dot(local) + 0.016) / 0.048)
                * smoothstep01((0.125 - local.length()) / 0.048);
            if strength > 0.0 {
                return Some(Self {
                    vertex,
                    upper,
                    lower,
                    fraction: distal / (distal + proximal),
                    strength,
                });
            }
        }
        None
    }

    fn correction(&self, local: Vec3, rotations: &[Quat]) -> Vec3 {
        let a = rotations[self.upper];
        let b = rotations[self.lower];
        let arc = a.slerp(b, self.fraction) * local;
        let chord = (a * local).lerp(b * local, self.fraction);
        (arc - chord) * self.strength
    }
}

#[derive(Clone, Copy, Debug)]
struct Link {
    source: usize,
    weight: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Padding {
    along_arm: f32,
    along_leg: f32,
}

#[derive(Clone, Copy, Debug)]
struct Fibre {
    mesh: usize,
    start: Vec3,
    axis: Vec3,
    inv_len: f32,
    radius: f32,
    region: MuscleRegion,
    hinge: Option<(usize, usize, f32)>,
    ends: [usize; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Response {
    pub(super) expansion: f32,
    pub(super) tension: f32,
    /// What shows of the muscles through the fat, before the skin evens it.
    pub(super) imprint: f32,
}

/// How much of an imprint is left on skin of that smoothness.
pub(super) fn evened(smoothness: f32) -> f32 {
    1.0 - 0.28 * smoothness.clamp(0.0, 1.0)
}

fn side_role(left: bool, pair: [BoneRole; 2]) -> BoneRole {
    pair[usize::from(!left)]
}

// Several ABCS muscles span two joints but have only the end bones painted.
// Keep the long belly on the intervening segment. Blend the final fifth into
// the original insertion so a flexed forearm cannot drag the biceps off the arm.
fn attach_belly(sm: &mut SculptedSubmesh, bones: &[SculptedBone]) -> Option<(usize, usize, f32)> {
    use BoneRole::*;
    let left = sm.rest_centroid.x > 0.0;
    let id = |pair| bones.iter().position(|b| b.role == side_role(left, pair));
    let n = sm.name.as_str();
    let (main, joint, gain) = if n.contains("Biceps_") || n.contains("Triceps") {
        (
            id([UpperArmL, UpperArmR])?,
            id([LowerArmL, LowerArmR])?,
            if n.contains("Triceps") { -0.36 } else { 1.0 },
        )
    } else if [
        "Femor",
        "Vastus",
        "Semitend",
        "Gracilis",
        "Sartorius",
        "ITBand",
    ]
    .iter()
    .any(|s| n.contains(s))
    {
        (
            id([UpperLegL, UpperLegR])?,
            id([LowerLegL, LowerLegR])?,
            if n.contains("Biceps") || n.contains("Semitend") {
                0.86
            } else {
                -0.28
            },
        )
    } else if ["Gastroc", "Soleus", "Tibialis", "Peroneus", "Achilles"]
        .iter()
        .any(|s| n.contains(s))
    {
        (id([LowerLegL, LowerLegR])?, id([FootL, FootR])?, 0.38)
    } else if ["Flexor", "Extensor", "Brachioradialis"]
        .iter()
        .any(|s| n.contains(s))
    {
        (
            id([LowerArmL, LowerArmR])?,
            id([UpperArmL, UpperArmR])?,
            0.28,
        )
    } else {
        return None;
    };
    let bone = &bones[main];
    sm.limb_slot = bone.limb_slot;
    sm.is_distal = bone.is_distal;
    let segment = bone.tail_rest - bone.head_rest;
    let inv = 1.0 / segment.length_squared().max(1e-8);
    for v in &mut sm.vertices {
        let t = (v.pos - bone.head_rest).dot(segment) * inv;
        // ABCS muscle tubes have two end influences. Preserve both ends.
        let hold = smoothstep01(t / 0.22) * smoothstep01((1.0 - t) / 0.22);
        let original = v.weights;
        let Some(slot) = (0..4).find(|&k| original[k] == 0.0 || v.joints[k] as usize == main)
        else {
            continue;
        };
        v.weights = original.map(|w| w * (1.0 - hold));
        v.joints[slot] = main as u16;
        v.weights[slot] += hold;
    }
    Some((main, joint, gain))
}

impl Fibre {
    fn bind(mesh: usize, sm: &mut SculptedSubmesh, bones: &[SculptedBone]) -> Option<Self> {
        let hinge = attach_belly(sm, bones);
        if sm.material_id != 3 || sm.muscle_region == MuscleRegion::Other {
            return None;
        }
        let far = |from: Vec3| {
            sm.vertices.iter().max_by(|a, b| {
                a.pos
                    .distance_squared(from)
                    .total_cmp(&b.pos.distance_squared(from))
            })
        };
        let root = far(sm.rest_centroid)?;
        let tip = far(root.pos)?;
        let start = root.pos;
        let strand = tip.pos - start;
        let ends = [root, tip].map(|v| {
            let k = (0..4)
                .max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]))
                .unwrap_or(0);
            v.joints[k] as usize
        });
        if ends.iter().any(|&i| i >= bones.len()) {
            return None;
        }
        let len = strand.length();
        if len < 1e-4 {
            return None;
        }
        let axis = strand / len;
        let radius = sm
            .vertices
            .iter()
            .map(|v| (v.pos - start).cross(axis).length())
            .fold(0.0_f32, f32::max)
            .clamp(0.010, 0.058);
        Some(Self {
            mesh,
            start,
            axis,
            inv_len: 1.0 / len,
            radius,
            region: sm.muscle_region,
            hinge,
            ends,
        })
    }

    fn coordinates(&self, pos: Vec3) -> (f32, Vec3) {
        let v = pos - self.start;
        let d = v.dot(self.axis);
        (d * self.inv_len, v - self.axis * d)
    }

    fn envelope(t: f32) -> f32 {
        let x = (2.0 * t - 1.0).clamp(-1.0, 1.0);
        (1.0 - x * x).powi(2)
    }

    fn weight(&self, v: &SculptedVertex) -> f32 {
        let (t, radial) = self.coordinates(v.pos);
        let span = self.radius
            + match self.region {
                MuscleRegion::Glute | MuscleRegion::Chest => 0.074,
                MuscleRegion::Leg => 0.068,
                _ => 0.048,
            };
        let d2 = radial.length_squared();
        if t <= 0.0 || t >= 1.0 || d2 >= span * span {
            return 0.0;
        }
        // Fade towards the far side of the muscle and across the midline.
        let facing = smoothstep01((v.normal.dot(radial) + 0.006) / 0.024);
        let falloff =
            1.0 - smoothstep01((d2.sqrt() - self.radius * 0.60) / (span - self.radius * 0.60));
        let side = match self.region {
            MuscleRegion::Leg | MuscleRegion::Arm => {
                smoothstep01(v.pos.x * self.start.x.signum() / 0.034)
            }
            _ => 1.0,
        };
        Self::envelope(t) * facing * falloff * side
    }

    fn response(&self, p: &CausalDeformParams, rotation: &[Quat], offsets: &[Vec3]) -> Response {
        use MuscleRegion::*;
        let size = match self.region {
            Arm => p.arm_muscle,
            Leg => p.leg_muscle,
            Back => p.back_muscle,
            Chest => p.chest_muscle,
            Glute => p.glute_muscle,
            Core => p.core_muscle,
            Other => 0.0,
        };
        // Relative rotations include both editor FK and the live action. A
        // rigid turn of the entire character creates no extra contraction.
        let flex = if let Some((a, b, gain)) = self.hinge {
            let relative = rotation[a].conjugate() * rotation[b];
            smoothstep01(relative.xyz().length() / 0.91) * gain
        } else {
            // Across the shoulder girdle, trunk and hip, measure the distance
            // between the posed origin and insertion rather than a single angle.
            let [a, b] = self.ends;
            let origin = rotation[a] * self.start + offsets[a];
            let insertion = rotation[b] * (self.start + self.axis / self.inv_len) + offsets[b];
            let strain = 1.0 - origin.distance(insertion) * self.inv_len;
            if strain.abs() < 1e-5 {
                0.0
            } else {
                (strain * 2.0).clamp(-0.48, 0.85)
            }
        };
        let mass = (size * 0.85 + p.muscle_mass * 0.62).clamp(-0.58, 1.36);
        // Approximate a shortening fibre by holding length * radius² constant.
        // Negative flex represents the stretching antagonist.
        let stretch = 1.0 - 0.50 * flex;
        let growth = (self.radius * 0.50).clamp(0.006, 0.014) * mass;
        let expansion = growth + (self.radius + growth) * (1.0 / stretch.sqrt() - 1.0);
        Response {
            expansion: expansion.clamp(-0.42 * self.radius, 0.024),
            tension: flex.max(0.0),
            imprint: 0.0,
        }
    }
}

impl Padding {
    fn bind(v: &SculptedVertex, bones: &[&SculptedBone]) -> Self {
        let mut pad = Self::default();
        for b in bones {
            let axis = b.tail_rest - b.head_rest;
            let local = v.pos - b.head_rest;
            let t = local.dot(axis) / axis.length_squared().max(1e-8);
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            let radial = local - t * axis;
            let ease = smoothstep01(t / 0.36) * smoothstep01((1.0 - t) / 0.48);
            let w = ease * smoothstep01(radial.dot(v.normal) / 0.024);
            match b.role {
                BoneRole::UpperArmL | BoneRole::UpperArmR => {
                    pad.along_arm += w * 0.011 * smoothstep01((0.087 - radial.length()) / 0.032)
                }
                BoneRole::LowerArmL | BoneRole::LowerArmR => {
                    pad.along_arm += w * 0.006 * smoothstep01((0.075 - radial.length()) / 0.028)
                }
                _ => {
                    let inner = 0.4 + 0.6 * smoothstep01(v.pos.x.abs() / 0.075);
                    let scale = if b.is_distal { 0.008 } else { 0.018 };
                    pad.along_leg += w
                        * inner
                        * scale
                        * smoothstep01((0.136 - radial.length()) / 0.042)
                        * smoothstep01(v.pos.x * b.head_rest.x.signum() / 0.025);
                }
            }
        }
        pad
    }
}

impl Fascia {
    pub(super) fn bind(meshes: &mut [SculptedSubmesh], bones: &[SculptedBone]) -> Self {
        use BoneRole::*;
        let fibres: Vec<_> = meshes
            .iter_mut()
            .enumerate()
            .filter(|(_, sm)| sm.layer == SubmeshLayer::L2Muscle)
            .filter_map(|(i, sm)| Fibre::bind(i, sm, bones))
            .collect();
        let limbs: Vec<_> = bones
            .iter()
            .filter(|b| {
                matches!(
                    b.role,
                    UpperArmL
                        | UpperArmR
                        | LowerArmL
                        | LowerArmR
                        | UpperLegL
                        | UpperLegR
                        | LowerLegL
                        | LowerLegR
                )
            })
            .collect();
        // The last ring of the forearm blends into the hand after subdivision.
        // Terminate the muscle footprint before the wrist crease.
        let wrist = bones
            .iter()
            .find(|b| b.role == HandL)
            .map_or(f32::INFINITY, |b| b.head_rest.x.abs());
        let mut surfaces = vec![Surface::default(); meshes.len()];
        for (sm, surface) in meshes.iter().zip(&mut surfaces) {
            let outer = matches!(sm.material_id, 7 | 19);
            if !outer {
                continue;
            }
            let mut begin = 0;
            for v in &sm.vertices {
                let mut total = 0.0;
                for f in &fibres {
                    let weight = f.weight(v);
                    if weight > 0.0001 {
                        surface.links.push(Link {
                            source: f.mesh,
                            weight,
                        });
                        total += weight;
                    }
                }
                // Keep absolute falloff where there is only one weak source.
                // Normalise overlapping bundles so their volumes never stack.
                let taper = smoothstep01((wrist - v.pos.x.abs() - 0.006) / 0.036);
                let norm = taper / (0.50 + total * total).sqrt();
                for link in &mut surface.links[begin..] {
                    link.weight *= norm;
                }
                begin = surface.links.len();
                surface.ends.push(begin);
                if let Some(joint) = JointBlend::bind(surface.fat.len(), v, bones) {
                    surface.joints.push(joint);
                }
                surface.fat.push(Padding::bind(v, &limbs));
            }
        }
        Self { fibres, surfaces }
    }

    pub(super) fn pose(
        &self,
        p: &CausalDeformParams,
        rotations: &[Quat],
        bones: &[SculptedBone],
    ) -> Vec<Response> {
        // Evaluate FK in canonical metres. A length or height edit changes the
        // reference lengths too, so it must not be interpreted as contraction.
        let mut offsets = vec![Vec3::ZERO; rotations.len()];
        for (i, bone) in bones.iter().enumerate() {
            let origin = if bone.parent < 0 {
                bone.head_rest
            } else {
                let parent = bone.parent as usize;
                rotations[parent] * bone.head_rest + offsets[parent]
            };
            offsets[i] = origin - rotations[i] * bone.head_rest;
        }
        let mut poses = vec![Response::default(); self.surfaces.len()];
        for f in &self.fibres {
            poses[f.mesh] = f.response(p, rotations, &offsets);
        }
        poses
    }

    pub(super) fn transfer(
        &self,
        mesh: usize,
        poses: &[Response],
        p: &CausalDeformParams,
    ) -> Vec<Response> {
        let surface = &self.surfaces[mesh];
        if surface.ends.is_empty() {
            return Vec::new();
        }
        let mut begin = 0;
        let arm = (p.arm_fat + 0.28 * p.body_fat).clamp(-0.3, 1.2);
        let thigh = (p.thigh_fat + 0.32 * p.body_fat).clamp(-0.35, 1.3);
        surface
            .ends
            .iter()
            .enumerate()
            .map(|(i, &end)| {
                let mut out = Response::default();
                for link in &surface.links[begin..end] {
                    let r = poses[link.source];
                    out.expansion += link.weight * r.expansion;
                    out.tension += link.weight * r.tension;
                }
                begin = end;
                // Fat and smoothness filter the muscle imprint, not the bone or
                // the volume of the adipose itself. Never feed L3 back into L2.
                if let Some(pad) = surface.fat.get(i) {
                    let fat = pad.along_arm * arm + pad.along_leg * thigh;
                    let damping = (p.body_fat * 0.58 + fat * 30.0).clamp(0.0, 0.78);
                    let even = evened(p.skin_smoothness);
                    out.imprint = out.expansion * (1.0 - damping);
                    out.expansion = out.imprint * even + fat;
                    out.tension *= (1.0 - damping) * even;
                }
                out
            })
            .collect()
    }

    /// Meshes that were added since stand apart from the fibres.
    pub(super) fn cover(&mut self, meshes: usize) {
        self.surfaces.resize(meshes, Surface::default());
    }

    /// Growth of the muscles alone under every vertex of a surface, without
    /// the fat over them.
    pub(super) fn growth(&self, mesh: usize, poses: &[Response]) -> Vec<f32> {
        let surface = &self.surfaces[mesh];
        let mut begin = 0;
        let sum = surface.ends.iter().map(|&end| {
            let links = &surface.links[begin..end];
            begin = end;
            let grown = links.iter().map(|l| l.weight * poses[l.source].expansion);
            grown.sum()
        });
        sum.collect()
    }

    /// Tells how far each vertex has to move for elbows and knees to stay
    /// round.
    pub(super) fn restore_joints(
        &self,
        mesh: usize,
        rest: &[Vec3],
        bones: &[SculptedBone],
        rotations: &[Quat],
        height: f32,
        mut push: impl FnMut(usize, Vec3),
    ) {
        for joint in &self.surfaces[mesh].joints {
            // Inverse rotations are not needed. Use the current rest-space
            // surface offset, including the editor's fat and skin settings.
            let local = (rest[joint.vertex] - bones[joint.lower].head_rest) * height;
            push(joint.vertex, joint.correction(local, rotations));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{deform_sculpted_character, MeshDetailLevel};
    use super::*;
    use crate::blender_asset::couture::tests::asset;

    #[test]
    fn outside_joint_arc_retains_radius_at_deep_flexion() {
        let joint = JointBlend {
            vertex: 0,
            upper: 0,
            lower: 1,
            fraction: 0.5,
            strength: 0.82,
        };
        let rotations = [
            Quat::IDENTITY,
            Quat::from_rotation_x(120.0_f32.to_radians()),
        ];
        let radius = Vec3::Z * 0.05;
        let linear = (radius + rotations[1] * radius) * 0.5;
        let corrected = linear + joint.correction(radius, &rotations);
        assert!(corrected.length() > 0.045 && corrected.length() <= radius.length());
        assert!(joint.correction(radius, &[rotations[1]; 2]).length() < 1e-6);
    }

    #[test]
    fn a_shoulder_stays_round_when_the_arm_goes_up() {
        for sex in ["female", "male"] {
            let asset = asset(sex);
            let role = |role| asset.bones.iter().position(|b| b.role == role).unwrap();
            let arm = role(BoneRole::UpperArmL);
            let shoulder = asset.bones[arm].head_rest;
            let skin = |p: &CausalDeformParams| {
                let ch = deform_sculpted_character(asset, p, MeshDetailLevel::Draft);
                let sm = ch
                    .submeshes
                    .iter()
                    .position(|m| m.material_id == 7)
                    .unwrap();
                let points: Vec<Vec3> = ch.submeshes[sm].vertices.iter().map(|v| v.pos).collect();
                (ch.pose.mats[arm].transform_point3(shoulder), points)
            };
            let mut p = CausalDeformParams {
                hair_style: 0,
                outfit_style: 0,
                ..Default::default()
            };
            let (at_rest, rest) = skin(&p);
            // The cap of the shoulder over the joint, seen from above.
            let cap: Vec<usize> = (0..rest.len())
                .filter(|&i| {
                    let way = rest[i] - at_rest;
                    way.y > 0.018 && way.with_y(0.0).length() < 0.03
                })
                .collect();
            assert!(cap.len() > 6, "{sex}: {}", cap.len());
            for raised in [45.0, 80.0, 105.0] {
                p.shoulder_abduction_deg = raised;
                let (joint, posed) = skin(&p);
                for &i in &cap {
                    let share = posed[i].distance(joint) / rest[i].distance(at_rest);
                    assert!((0.93..1.16).contains(&share), "{sex} {raised} {i}: {share}");
                }
            }
        }
    }

    #[test]
    fn unposed_lengths_and_whole_body_rotation_do_not_create_tension() {
        let asset = asset("female");
        let p = CausalDeformParams {
            arm_length: 0.80,
            leg_length: -0.75,
            height_delta: 0.2,
            ..Default::default()
        };
        let rigid = vec![Quat::from_rotation_y(1.07); asset.bones.len()];
        let loads = asset.fascia.pose(&p, &rigid, &asset.bones);
        assert!(loads
            .iter()
            .all(|x| x.tension < 1e-4 && x.expansion.abs() < 1e-5));
        let mut flex = rigid;
        let arm = asset
            .bones
            .iter()
            .position(|b| b.role == BoneRole::UpperArmL)
            .unwrap();
        flex[arm] *= Quat::from_rotation_z(0.70);
        let moved = asset.fascia.pose(&p, &flex, &asset.bones);
        assert!(asset
            .fascia
            .fibres
            .iter()
            .filter(|f| f.hinge.is_none())
            .any(|f| moved[f.mesh].expansion.abs() > 0.0005));
        let joint_count = asset
            .fascia
            .surfaces
            .iter()
            .map(|s| s.joints.len())
            .sum::<usize>();
        assert!(joint_count > 10);
    }
}
