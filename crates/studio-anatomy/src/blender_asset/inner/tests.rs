//! Bones, muscles and fat of both mannequins, one inside the other.
use super::*;
use crate::blender_asset::{
    couture::{tests::asset, Scheme},
    deform_sculpted_character, EvaluatedSculptedCharacter, FaceAnatomyParams, MeshDetailLevel,
};

use std::collections::{BTreeMap, HashMap};

type Look = (&'static str, fn(&mut CausalDeformParams));

fn figure() -> CausalDeformParams {
    CausalDeformParams {
        hair_style: 0,
        outfit_style: 0,
        ..Default::default()
    }
}

fn draft(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> EvaluatedSculptedCharacter {
    deform_sculpted_character(asset, p, MeshDetailLevel::Draft)
}

fn is_inner(sm: &EvaluatedSculptedSubmesh) -> bool {
    matches!(
        sm.layer,
        SubmeshLayer::L1Skeleton | SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose
    )
}

/// Name of a mesh without the letter of the mannequin and the material.
fn plain(name: &str) -> &str {
    let name = name.split(" | ").nth(1).unwrap_or(name);
    name.split(':').next().unwrap_or(name)
}

/// The outside of the skin as it is posed.
struct Outside {
    faces: Vec<[Vec3; 3]>,
    /// Faces that cover a square of the view from behind.
    columns: HashMap<[i32; 2], Vec<u32>>,
}

impl Outside {
    const SIZE: f32 = 0.012;

    fn of(asset: &SculptedCharacterAsset, ch: &EvaluatedSculptedCharacter) -> Self {
        let faces = hide(asset, ch);
        let mut columns: HashMap<[i32; 2], Vec<u32>> = HashMap::new();
        for (i, face) in (0u32..).zip(&faces) {
            let [a, b, c] = face.map(|p| p.truncate() / Self::SIZE);
            let lo = a.min(b).min(c).floor().as_ivec2();
            let hi = a.max(b).max(c).floor().as_ivec2();
            for y in lo.y..=hi.y {
                (lo.x..=hi.x).for_each(|x| columns.entry([x, y]).or_default().push(i));
            }
        }
        Self { faces, columns }
    }

    /// Whether the skin lies around a point. Seen from behind it has no
    /// openings, and one that is inside looks out through it once more often
    /// than in. A view along an edge may err, so the outside is made sure of.
    fn holds(&self, p: Vec3) -> bool {
        let at = (p.truncate() / Self::SIZE).floor().as_ivec2();
        let column = self
            .columns
            .get(&at.to_array())
            .map_or(&[][..], Vec::as_slice);
        let crossed = column.iter().map(|&i| {
            let [a, b, c] = self.faces[i as usize].map(|q| q - p);
            let turn = |u: Vec3, v: Vec3| u.x * v.y - u.y * v.x;
            let [u, v, w] = [turn(b, c), turn(c, a), turn(a, b)];
            let all = u + v + w;
            let is_over = (u >= 0.0) == (v >= 0.0) && (v >= 0.0) == (w >= 0.0) && all != 0.0;
            if !is_over || (a.z * u + b.z * v + c.z * w) / all > 0.0 {
                return 0;
            }
            // The back of the body faces away from the ray.
            if all < 0.0 {
                1
            } else {
                -1
            }
        });
        crossed.sum::<i32>() == 1 || winding(&self.faces, p) > 0.5
    }
}

fn hide(asset: &SculptedCharacterAsset, ch: &EvaluatedSculptedCharacter) -> Vec<[Vec3; 3]> {
    let is_skin = |layer, material| layer == SubmeshLayer::L3Body && material == 7;
    let rest = asset
        .submeshes
        .iter()
        .find(|sm| is_skin(sm.layer, sm.material_id))
        .unwrap();
    let skin = ch
        .submeshes
        .iter()
        .find(|sm| is_skin(sm.layer, sm.material_id))
        .unwrap();
    let faces = skin.indices.chunks_exact(3);
    let outside = faces.filter(|t| !t.iter().all(|&i| is_lining(&rest.vertices[i as usize])));
    outside
        .map(|t| [0, 1, 2].map(|k| skin.vertices[t[k] as usize].pos))
        .collect()
}

/// How often the faces wind around a point: one inside, nothing outside.
fn winding(faces: &[[Vec3; 3]], p: Vec3) -> f32 {
    let solid = faces.iter().map(|face| {
        let [a, b, c] = face.map(|q| q - p);
        let (x, y, z) = (a.length(), b.length(), c.length());
        let below = x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y;
        2.0 * a.dot(b.cross(c)).atan2(below)
    });
    solid.sum::<f32>() / (4.0 * std::f32::consts::PI)
}

/// How far the inner layers stand out of the skin, millimetres, for the worst
/// place of every mesh that does.
fn strays(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> Vec<(String, f32, Vec3)> {
    let ch = draft(asset, p);
    let skin = Outside::of(asset, &ch);
    let head = asset
        .bones
        .iter()
        .position(|b| b.role == BoneRole::Head)
        .unwrap();
    let eyes = asset
        .bones
        .iter()
        .find(|b| b.role == BoneRole::EyeL)
        .unwrap()
        .head_rest;
    // The skin is open at the eyes and the nostrils, the rims of the skull
    // look out there.
    let is_open = |v: Vec3| {
        let q = ch.pose.mats[head].inverse().transform_point3(v) - Vec3::Y * eyes.y;
        q.z > 0.03 && q.y.abs() < 0.050 && q.x.abs() < 0.066
    };
    let inner: Vec<_> = ch.submeshes.iter().filter(|sm| is_inner(sm)).collect();
    let found = share_out(&inner, HANDS, |sm| {
        let step = (sm.vertices.len() / 24).max(1);
        let is_skull =
            plain(&sm.name).starts_with("Cranium") || plain(&sm.name).starts_with("Skull");
        let points = sm.vertices.iter().step_by(step).map(|v| v.pos);
        let out = points.filter(|&q| !(skin.holds(q) || is_skull && is_open(q)));
        let far = |q: Vec3| {
            let ways = skin.faces.iter().map(|face| {
                let share = shell::nearest(*face, q);
                let at: Vec3 = face.iter().zip(share).map(|(p, s)| *p * s).sum();
                at.distance(q)
            });
            1000.0 * ways.fold(f32::MAX, f32::min)
        };
        let worst = out
            .map(|q| (far(q), q))
            .max_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((plain(&sm.name).to_owned(), worst.0, worst.1))
    });
    found.into_iter().flatten().collect()
}

fn both(base: &CausalDeformParams, looks: &[Look], limit: f32) {
    std::thread::scope(|scope| {
        for sex in ["female", "male"] {
            scope.spawn(move || check(sex, base, looks, limit));
        }
    });
}

/// `limit` is what may stand out in millimetres.
fn check(sex: &str, base: &CausalDeformParams, looks: &[Look], limit: f32) {
    let asset = asset(sex);
    let mut found = Vec::new();
    for (name, look) in looks {
        let mut p = base.clone();
        look(&mut p);
        for (mesh, out, at) in strays(asset, &p) {
            if out >= limit {
                found.push(format!(
                    "{sex}, {name}: {mesh} is {out:.1} mm outside at {at:.3}"
                ));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn layers_lie_inside_each_other_whatever_the_bones_are_like() {
    let looks: [Look; 13] = [
        ("plain", |_| {}),
        ("wide shoulders", |p| p.shoulder_width = 1.0),
        ("narrow shoulders", |p| p.shoulder_width = -1.0),
        ("wide trunk", |p| {
            (p.ribcage_width, p.waist_width, p.pelvis_width) = (1.0, 1.0, 1.0)
        }),
        ("narrow trunk", |p| {
            (p.ribcage_width, p.waist_width, p.pelvis_width) = (-1.0, -1.0, -1.0)
        }),
        ("tall", |p| {
            (p.height_delta, p.torso_length, p.neck_length) = (0.2, 1.0, 1.0)
        }),
        ("short", |p| {
            (p.height_delta, p.torso_length, p.neck_length) = (-0.2, -1.0, -1.0)
        }),
        ("long limbs", |p| (p.arm_length, p.leg_length) = (1.0, 1.0)),
        ("short limbs", |p| {
            (p.arm_length, p.leg_length) = (-1.0, -1.0)
        }),
        ("thin limbs", |p| p.limb_taper = 1.0),
        ("large ends", |p| {
            (p.hand_size, p.foot_size, p.head_size) = (1.0, 1.0, 1.0)
        }),
        ("small ends", |p| {
            (p.hand_size, p.foot_size, p.head_size) = (-1.0, -1.0, -1.0)
        }),
        ("other jaw", |p| {
            (p.jaw_width, p.chin_length, p.head_width) = (-1.0, 1.0, -1.0)
        }),
    ];
    both(&figure(), &looks, 1.5);
}

#[test]
fn layers_lie_inside_each_other_whatever_the_body_is_like() {
    let looks: [Look; 11] = [
        ("strong", |p| {
            (p.muscle_mass, p.arm_muscle, p.leg_muscle) = (1.0, 1.0, 1.0)
        }),
        ("strong and even", |p| {
            (p.muscle_mass, p.arm_muscle, p.skin_smoothness) = (1.0, 1.0, 1.0)
        }),
        ("strong trunk", |p| {
            (p.chest_muscle, p.back_muscle, p.core_muscle, p.glute_muscle) = (1.0, 1.0, 1.0, 1.0)
        }),
        ("weak", |p| {
            (p.muscle_mass, p.arm_muscle, p.leg_muscle) = (-1.0, -1.0, -1.0)
        }),
        ("lean and strong", |p| {
            (p.muscle_mass, p.body_fat, p.skin_smoothness) = (1.0, -1.0, 1.0)
        }),
        ("lean and weak", |p| {
            (p.muscle_mass, p.body_fat, p.skin_thickness_mm) = (-1.0, -1.0, 0.0)
        }),
        ("fat", |p| {
            (p.body_fat, p.belly_size, p.waist_fat) = (1.0, 1.4, 1.0)
        }),
        ("fat limbs", |p| {
            (p.arm_fat, p.thigh_fat, p.muscle_mass) = (1.0, 1.0, 1.0)
        }),
        ("thin limbs", |p| {
            (p.arm_fat, p.thigh_fat, p.waist_fat, p.belly_size) = (-1.0, -1.0, -1.0, -1.0)
        }),
        ("full", |p| {
            (p.bust_size, p.glute_volume, p.hip_roundness) = (1.3, 1.0, 1.0)
        }),
        ("flat", |p| {
            (p.bust_size, p.glute_volume, p.hip_roundness) = (-1.0, -1.0, -1.0)
        }),
    ];
    both(&figure(), &looks, 1.5);
}

#[test]
fn layers_lie_inside_each_other_in_every_pose() {
    let looks: [Look; 11] = [
        ("arms ahead", |p| {
            (p.action.shoulder, p.action.elbow) = ([85.0, 60.0], [20.0, 95.0])
        }),
        ("arms behind", |p| {
            (p.action.shoulder, p.action.elbow) = ([-45.0, -30.0], [5.0, 40.0])
        }),
        ("arms aside", |p| {
            (p.shoulder_abduction_deg, p.elbow_flex_deg) = (88.0, 0.0)
        }),
        ("arms up", |p| {
            (p.shoulder_abduction_deg, p.elbow_flex_deg) = (110.0, 30.0)
        }),
        ("arms bent", |p| {
            (p.shoulder_abduction_deg, p.elbow_flex_deg) = (30.0, 140.0)
        }),
        ("fists", |p| p.finger_curl = [1.0, 1.0]),
        ("a wide step", |p| {
            (p.action.thigh, p.action.knee, p.action.ankle) =
                ([48.0, -24.0], [70.0, 20.0], [12.0, -28.0])
        }),
        ("a deep knee", |p| {
            (p.action.thigh, p.action.knee) = ([70.0, 10.0], [110.0, 90.0])
        }),
        ("bent over", |p| {
            (p.torso_lean_deg, p.spine_arch_deg, p.hip_tilt_deg) = (40.0, -12.0, 10.0)
        }),
        ("arched", |p| {
            (p.spine_arch_deg, p.hip_tilt_deg, p.motion_twist_deg) = (14.0, -10.0, 20.0)
        }),
        ("a turned head", |p| {
            (
                p.head_yaw_deg,
                p.head_pitch_deg,
                p.head_roll_deg,
                p.jaw_open,
            ) = (50.0, 20.0, 15.0, 1.0)
        }),
    ];
    both(&figure(), &looks, 2.0);
}

#[test]
fn layers_lie_inside_each_other_under_every_head() {
    let looks: [Look; 8] = [
        ("Astra", |p| *p = CausalDeformParams::astra()),
        ("Camellia", |p| *p = CausalDeformParams::camellia()),
        ("Mira", |p| *p = CausalDeformParams::mira()),
        ("Peony", |p| {
            *p = CausalDeformParams::illustrated(Scheme::Peony)
        }),
        ("modelled", |p| p.toggle_drawing(true)),
        ("modelled Astra", |p| {
            *p = CausalDeformParams::astra();
            p.toggle_drawing(true);
        }),
        ("a deep profile", |p| {
            (p.portrait.profile, p.portrait.oval) = (1.0, 1.0)
        }),
        ("a small face", |p| {
            (p.portrait.compact, p.portrait.taper) = (1.0, 1.0)
        }),
    ];
    check("female", &figure(), &looks, 1.5);
}

#[test]
fn layers_lie_inside_each_other_whatever_the_face_is_like() {
    fn lean(f: &mut FaceAnatomyParams) {
        (f.cheekbone_prominence, f.cheek_fullness, f.jaw_angle) = (-1.0, -1.0, -1.0);
        (f.chin_width, f.chin_projection, f.brow_ridge) = (-1.0, -1.0, -1.0);
        (f.nose_projection, f.nose_bridge_height, f.nose_width) = (-1.0, -1.0, -1.0);
        (f.eye_depth, f.eye_spacing, f.forehead_height) = (-1.0, 1.0, -1.0);
    }
    fn full(f: &mut FaceAnatomyParams) {
        (f.cheekbone_prominence, f.cheek_fullness, f.jaw_angle) = (1.0, 1.0, 1.0);
        (f.chin_width, f.chin_projection, f.brow_ridge) = (1.0, 1.0, 1.0);
        (f.nose_projection, f.nose_length, f.nose_tip_size) = (1.0, 1.0, 1.0);
        (f.eye_depth, f.eye_spacing, f.forehead_height) = (1.0, -1.0, 1.0);
    }
    let looks: [Look; 4] = [
        ("a lean face", |p| lean(&mut p.face)),
        ("a full face", |p| full(&mut p.face)),
        ("a lean drawn face", |p| {
            p.design.adult = true;
            lean(&mut p.face);
        }),
        ("a full drawn face", |p| {
            p.design.adult = true;
            full(&mut p.face);
        }),
    ];
    let dolls: [Look; 2] = [
        ("a lean doll", |p| {
            *p = CausalDeformParams::illustrated(Scheme::Peony);
            lean(&mut p.face);
        }),
        ("a full doll", |p| {
            *p = CausalDeformParams::illustrated(Scheme::Peony);
            full(&mut p.face);
        }),
    ];
    std::thread::scope(|scope| {
        scope.spawn(|| check("female", &figure(), &dolls, 1.5));
        both(&figure(), &looks, 1.5);
    });
}

#[test]
fn layers_lie_inside_of_stumps() {
    let looks: [Look; 4] = [
        ("stumps", |p| p.limb_presence = [LimbState::Stump; 4]),
        ("no limbs", |p| p.limb_presence = [LimbState::Absent; 4]),
        ("bent stumps", |p| {
            p.limb_presence = [LimbState::Stump; 4];
            (p.action.shoulder, p.action.thigh) = ([60.0, -30.0], [40.0, -20.0]);
        }),
        ("strong stumps", |p| {
            p.limb_presence = [
                LimbState::Stump,
                LimbState::Full,
                LimbState::Full,
                LimbState::Stump,
            ];
            (p.muscle_mass, p.body_fat) = (1.0, -1.0);
        }),
    ];
    both(&figure(), &looks, 1.5);
}

fn meshes(ch: &EvaluatedSculptedCharacter) -> BTreeMap<&str, &EvaluatedSculptedSubmesh> {
    let inner = ch.submeshes.iter().filter(|sm| is_inner(sm));
    inner.map(|sm| (plain(&sm.name), sm)).collect()
}

fn volume(sm: &EvaluatedSculptedSubmesh) -> f32 {
    let parts = sm.indices.chunks_exact(3).map(|t| {
        let [a, b, c] = [0, 1, 2].map(|k| sm.vertices[t[k] as usize].pos);
        a.dot(b.cross(c)) / 6.0
    });
    parts.sum()
}

fn middle(sm: &EvaluatedSculptedSubmesh) -> Vec3 {
    sm.vertices.iter().map(|v| v.pos).sum::<Vec3>() / sm.vertices.len() as f32
}

fn largest_way(a: &EvaluatedSculptedSubmesh, b: &EvaluatedSculptedSubmesh) -> f32 {
    assert_eq!(a.vertices.len(), b.vertices.len(), "{}", a.name);
    let ways = a
        .vertices
        .iter()
        .zip(&b.vertices)
        .map(|(v, w)| v.pos.distance(w.pos));
    ways.fold(0.0, f32::max)
}

#[test]
fn both_mannequins_have_the_whole_skeleton_and_every_muscle() {
    let mut known: Vec<Vec<String>> = Vec::new();
    for sex in ["female", "male"] {
        let asset = asset(sex);
        let ch = draft(asset, &figure());
        let all = meshes(&ch);
        let single = ["Cranium", "Mandible", "Sternum", "Pelvis", "PubicSymphysis"];
        let mut wanted: Vec<String> = single.map(str::to_owned).to_vec();
        wanted.extend((0..24).map(|i| format!("Vert_{i:02}")));
        wanted.extend((0..23).map(|i| format!("Disc_{i:02}")));
        wanted.extend((1..=12).map(|i| format!("RibPair_{i:02}")));
        wanted.extend((1..=10).map(|i| format!("Cartilage_{i:02}")));
        let mut pairs: Vec<String> = [
            "Clavicle",
            "Scapula",
            "Humerus",
            "Radius",
            "Ulna",
            "Metacarpals",
            "Femur",
            "Patella",
            "Tibia",
            "Fibula",
            "FootBones",
            "ToeBones",
        ]
        .map(str::to_owned)
        .to_vec();
        for finger in ["Thumb", "Index", "Middle", "Ring", "Little"] {
            pairs.extend((1..=3).map(|i| format!("{finger}_{i:02}")));
        }
        let middle = ["Fascia_LineaAlba", "Fascia_Thoracolumbar", "Fascia_Nuchae"];
        for strap in STRAPS {
            if middle.contains(&strap.name) {
                wanted.push(strap.name.to_owned());
            } else {
                pairs.push(strap.name.to_owned());
            }
        }
        wanted.extend(
            pairs
                .iter()
                .flat_map(|name| [".L", ".R"].map(|side| format!("{name}{side}"))),
        );
        for name in &wanted {
            let mesh = all
                .get(name.as_str())
                .unwrap_or_else(|| panic!("{sex} has no {name}"));
            assert!(mesh.indices.len() >= 36, "{sex} {name}");
        }
        let fat = |name: &str| FAT.contains(&name);
        known.push(
            all.into_keys()
                .filter(|name| !fat(name))
                .map(str::to_owned)
                .collect(),
        );
    }
    assert_eq!(known[0], known[1]);
}

#[test]
fn bones_are_closed_solids_and_alike_on_both_sides() {
    for sex in ["female", "male"] {
        let asset = asset(sex);
        let ch = draft(asset, &figure());
        let all = meshes(&ch);
        for (name, mesh) in &all {
            assert!(mesh
                .vertices
                .iter()
                .all(|v| v.pos.is_finite() && v.normal.is_normalized()));
            // Left and right have the same form.
            if let Some(right) = name
                .strip_suffix(".L")
                .map(|name| &all[format!("{name}.R").as_str()])
            {
                let mirrored = middle(right) * Vec3::new(-1.0, 1.0, 1.0);
                let far = 1000.0 * middle(mesh).distance(mirrored);
                assert!(far < 3.0, "{sex} {name}: {far} mm apart");
            }
            if mesh.layer != SubmeshLayer::L1Skeleton {
                continue;
            }
            // The tip of a tooth is many points in one place.
            let mut places: HashMap<[u32; 3], usize> = HashMap::new();
            let ids: Vec<_> = mesh
                .vertices
                .iter()
                .map(|v| {
                    let next = places.len();
                    *places
                        .entry(v.pos.to_array().map(f32::to_bits))
                        .or_insert(next)
                })
                .collect();
            let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
            for t in mesh.indices.chunks_exact(3) {
                for k in 0..3 {
                    let (a, b) = (ids[t[k] as usize], ids[t[(k + 1) % 3] as usize]);
                    if a != b {
                        let way = if a < b { 1 } else { -1 };
                        *edges.entry((a.min(b), a.max(b))).or_default() += way;
                    }
                }
            }
            let open = edges.values().filter(|n| **n != 0).count();
            assert_eq!(open, 0, "open edges of {sex} {name}");
            assert!(volume(mesh) > 1e-7, "{sex} {name} is inside out");
        }
    }
}

#[test]
fn long_bones_reach_from_joint_to_joint_in_every_pose() {
    let chains = [
        ("Humerus", ["UpperArm", "LowerArm"]),
        ("Ulna", ["LowerArm", "Hand"]),
        ("Femur", ["UpperLeg", "LowerLeg"]),
        ("Tibia", ["LowerLeg", "Foot"]),
        ("FootBones", ["Foot", "Toes"]),
    ];
    for sex in ["female", "male"] {
        let asset = asset(sex);
        for long in [-1.0, 0.0, 1.0] {
            let mut p = figure();
            (p.arm_length, p.leg_length) = (long, long);
            (p.action.shoulder, p.action.elbow) = ([60.0, -30.0], [70.0, 20.0]);
            (p.action.thigh, p.action.knee) = ([45.0, -15.0], [60.0, 30.0]);
            let ch = draft(asset, &p);
            let all = meshes(&ch);
            for (bone, ends) in chains {
                for side in ["L", "R"] {
                    let mesh = all[format!("{bone}.{side}").as_str()];
                    for end in ends {
                        let name = format!("{end}.{side}");
                        let joint = asset.bones.iter().position(|b| b.name == name).unwrap();
                        let at = ch.pose.mats[joint].transform_point3(asset.bones[joint].head_rest);
                        let far = mesh.vertices.iter().map(|v| v.pos.distance(at));
                        let far = 1000.0 * far.fold(f32::MAX, f32::min);
                        assert!(far < 24.0, "{sex} {long} {bone}: {far:.1} mm from {name}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_bent_arm_has_a_thicker_biceps_and_the_other_does_not() {
    let asset = asset("female");
    let mut p = figure();
    let still = draft(asset, &p);
    p.action.elbow = [115.0, 0.0];
    let bent = draft(asset, &p);
    // Farthest place of the muscle from the bone of the arm.
    let thick = |ch: &EvaluatedSculptedCharacter, side: &str| {
        let all = meshes(ch);
        let ends = ["UpperArm", "LowerArm"].map(|end| {
            let joint = asset
                .bones
                .iter()
                .position(|b| b.name == format!("{end}.{side}"))
                .unwrap();
            ch.pose.mats[joint].transform_point3(asset.bones[joint].head_rest)
        });
        let way = (ends[1] - ends[0]).normalize();
        let muscle = all[format!("Mus_Biceps_Long.{side}").as_str()];
        let ways = muscle.vertices.iter().map(|v| v.pos - ends[0]);
        let along = |v: &Vec3| (0.3..0.7).contains(&(v.dot(way) / ends[0].distance(ends[1])));
        1000.0
            * ways
                .filter(along)
                .map(|v| v.reject_from(way).length())
                .fold(0.0, f32::max)
    };
    let [left, right] = ["L", "R"].map(|side| thick(&bent, side) - thick(&still, side));
    assert!(left > 3.0, "{left} mm");
    assert!(right.abs() < 0.1, "{right} mm");
}

#[test]
fn looks_of_the_skin_never_reach_the_layers_under_it() {
    let asset = asset("female");
    let mut p = figure();
    (p.muscle_mass, p.body_fat, p.belly_size) = (0.8, 0.4, 0.9);
    let plain = draft(asset, &p);
    let looks: [Look; 5] = [
        ("even skin", |p| p.skin_smoothness = 1.0),
        ("thick skin", |p| p.skin_thickness_mm = 6.0),
        ("clothes", |p| p.outfit_style = 1),
        ("hair", |p| p.hair_style = 3),
        ("a smile", |p| {
            p.expression_preset = studio_schema::FacialExpressionPreset::Happy;
            p.expression_intensity = 1.0;
        }),
    ];
    for (name, look) in looks {
        let mut p = p.clone();
        look(&mut p);
        let other = draft(asset, &p);
        let [a, b] = [&plain, &other].map(meshes);
        assert!(a.keys().eq(b.keys()));
        for (mesh, sm) in &a {
            // The jaw takes part in a smile, and the throat under it.
            let high = sm.vertices.iter().map(|v| v.pos.y).fold(f32::MIN, f32::max);
            if name == "a smile" && high > 1.44 {
                continue;
            }
            let way = largest_way(sm, b[mesh]);
            // The breasts are drawn even together with their skin.
            let limit = if sm.layer == SubmeshLayer::L2Adipose {
                2e-5
            } else {
                1e-6
            };
            assert!(way < limit, "{name}: {mesh} moves by {way}");
        }
    }
}

#[test]
fn fat_shows_only_where_the_sliders_put_it() {
    let shown = |sex: &str, looks: &[Look]| -> Vec<(&'static str, Vec<String>)> {
        let asset = asset(sex);
        let shown = looks.iter().map(|(name, look)| {
            let mut p = figure();
            look(&mut p);
            let ch = draft(asset, &p);
            let all = meshes(&ch).into_iter();
            let fat = all.filter(|(_, sm)| sm.layer == SubmeshLayer::L2Adipose);
            (*name, fat.map(|(name, _)| name.to_owned()).collect())
        });
        shown.collect()
    };
    let breasts = ["Breast_Tissue.L", "Breast_Tissue.R"];
    let looks: [Look; 5] = [
        ("plain", |_| {}),
        ("belly", |p| p.belly_size = 1.2),
        ("seat", |p| p.glute_volume = 1.0),
        ("strong", |p| p.muscle_mass = 1.0),
        ("a walk", |p| {
            let lift = Vec3::new(0.0, 0.02, 0.01);
            p.soft_offsets.glute_l.disp_m = lift;
            p.soft_offsets.glute_r.disp_m = -lift;
            p.soft_offsets.breast_l.disp_m = lift;
            p.soft_offsets.breast_r.disp_m = lift;
        }),
    ];
    for (name, fat) in shown("female", &looks) {
        let mut wanted: Vec<&str> = breasts.to_vec();
        match name {
            "belly" => wanted.insert(0, "Belly_Adipose"),
            "seat" => wanted.extend(["Glute_Adipose.L", "Glute_Adipose.R"]),
            _ => {}
        }
        assert_eq!(fat, wanted, "{name}");
    }
    for (name, fat) in shown("male", &looks) {
        let wanted: &[&str] = match name {
            "belly" => &["Belly_Adipose"],
            "seat" => &["Glute_Adipose.L", "Glute_Adipose.R"],
            _ => &[],
        };
        assert_eq!(fat, wanted, "{name}");
    }
}

#[test]
fn more_fat_makes_the_pad_over_the_belly_thicker() {
    let asset = asset("male");
    let ahead = |belly: f32| {
        let p = CausalDeformParams {
            belly_size: belly,
            ..figure()
        };
        let ch = draft(asset, &p);
        let all = meshes(&ch);
        let wall = all["Mus_RectusAb_2.L"]
            .vertices
            .iter()
            .map(|v| v.pos.z)
            .fold(f32::MIN, f32::max);
        let pad = all["Belly_Adipose"]
            .vertices
            .iter()
            .map(|v| v.pos.z)
            .fold(f32::MIN, f32::max);
        [wall, pad]
    };
    let [some, much] = [0.7, 1.4].map(ahead);
    assert!(much[1] - some[1] > 0.012, "{some:?} {much:?}");
    // The muscles stay where they are.
    assert!((much[0] - some[0]).abs() < 1e-5);
}

#[test]
fn collar_bones_rise_with_raised_arms_and_stay_down_with_hanging_ones() {
    for sex in ["female", "male"] {
        let asset = asset(sex);
        let height = |raised: f32| {
            let p = CausalDeformParams {
                shoulder_abduction_deg: raised,
                ..figure()
            };
            let ch = draft(asset, &p);
            let all = meshes(&ch);
            let far = all["Clavicle.L"]
                .vertices
                .iter()
                .max_by(|a, b| a.pos.x.total_cmp(&b.pos.x));
            1000.0 * far.unwrap().pos.y
        };
        let down = height(0.0);
        assert!((height(25.0) - down).abs() < 0.01);
        let [half, up] = [height(70.0) - down, height(110.0) - down];
        assert!(
            half > 6.0 && up > half + 10.0 && up < 75.0,
            "{sex}: {half} {up}"
        );
    }
}

#[test]
fn lids_lips_brows_and_ears_are_skin_alone() {
    type Edit = fn(&mut FaceAnatomyParams);
    let skin: [(&str, Edit); 8] = [
        ("lids", |f| f.eye_openness = -0.8),
        ("slant", |f| f.eye_slant = 1.0),
        ("hood", |f| f.eyelid_hood = 1.0),
        ("iris", |f| f.iris_size = 0.6),
        ("brows", |f| f.brow_height = 1.0),
        ("mouth", |f| f.mouth_width = 1.0),
        ("lips", |f| f.lower_lip_fullness = 1.0),
        ("ears", |f| f.ear_pointed = 1.0),
    ];
    for sex in ["female", "male"] {
        let asset = asset(sex);
        let base = draft(asset, &figure());
        let inner = meshes(&base);
        for (what, edit) in skin {
            let mut p = figure();
            edit(&mut p.face);
            let other = draft(asset, &p);
            let [a, b] = [base.causal_hashes, other.causal_hashes];
            assert_eq!((a.l1, a.l2), (b.l1, b.l2), "{sex} {what}");
            assert_ne!(a.l3, b.l3, "{sex} {what}");
            for (name, sm) in meshes(&other) {
                let way = 1000.0 * largest_way(sm, inner[name]);
                assert!(way < 1e-3, "{sex} {what}: {name} moves {way} mm");
            }
        }
    }
}

#[test]
fn a_skull_takes_the_form_of_the_head_over_it() {
    let asset = asset("female");
    let base = draft(asset, &figure());
    let shape = |edit: fn(&mut CausalDeformParams)| {
        let mut p = figure();
        edit(&mut p);
        draft(asset, &p)
    };
    let drawn = shape(|p| p.portrait.compact = 1.0);
    let narrow = shape(|p| p.portrait.taper = 1.0);
    for other in [&drawn, &narrow] {
        assert_ne!(base.causal_hashes.l1, other.causal_hashes.l1);
    }
    // The same places of the chin: how low it is and how wide.
    let jaws = [&base, &drawn, &narrow].map(|ch| meshes(ch)["Mandible"]);
    let low = |sm: &EvaluatedSculptedSubmesh| {
        sm.vertices.iter().map(|v| v.pos.y).fold(f32::MAX, f32::min)
    };
    let floor = low(jaws[0]) + 0.014;
    let chin = |sm: &EvaluatedSculptedSubmesh| {
        let own = sm.vertices.iter().zip(&jaws[0].vertices);
        let own = own.filter(|(_, plain)| plain.pos.y < floor);
        [1000.0 * low(sm), own.map(|(v, _)| v.pos.x.abs()).sum()]
    };
    let [plain, short, slim] = jaws.map(chin);
    assert!(short[0] - plain[0] > 8.0, "{plain:?} {short:?}");
    assert!(slim[1] < 0.9 * plain[1], "{plain:?} {slim:?}");
    let [a, b] = [&base, &drawn].map(meshes);
    for (name, sm) in &a {
        let way = 1000.0 * largest_way(sm, b[name]);
        match *name {
            "Cranium" | "Mandible" => assert!(way > 2.0, "{name} {way}"),
            // Everything below the neck keeps its place.
            "Sternum" | "Femur.L" | "Clavicle.R" | "Mus_PecMajor_Clav.L" => {
                assert!(way < 1e-3, "{name} {way}");
            }
            _ => {}
        }
    }
}
