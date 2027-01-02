//! The two inner layers of the mannequins. The files bring a rough skeleton
//! and loose muscles that stick out of the skin. Both are built anew on load
//! from the skin itself, so they fill it and never leave it.
use super::{
    canon, couture, fascia, share_out, skeleton::is_finger, smoothstep01, stump, stylize, BoneRole,
    CausalDeformParams, CharacterGender, EvaluatedSculptedSubmesh, EvaluatedVertex, LimbState,
    Mat4, MuscleRegion, Quat, SculptedBone, SculptedCharacterAsset, SculptedSubmesh,
    SculptedVertex, SubmeshLayer, Vec2, Vec3,
};

mod bones;
pub(super) mod carry;
mod flesh;
mod muscles;
mod shell;
mod solid;
#[cfg(test)]
mod tests;
use flesh::{Flesh, Hide, Hold, Pad};
use muscles::{Ground, Strap, STRAPS};

/// Colour of sinew over the red of a muscle.
const SINEW: [f32; 3] = [0.70, 0.66, 0.58];

/// Threads that build the layers.
const HANDS: usize = 6;

/// How dark it is in the furrow between two muscles.
const FURROW: f32 = 0.42;

/// How dark the deepest hollow of a bone is.
const HOLLOW: f32 = 0.80;

#[derive(Clone, Debug, Default)]
pub(super) struct Inner {
    flesh: Flesh,
    pads: Vec<Pad>,
    /// How far every vertex of the skin may sink before it lies on a bone.
    room: Vec<f32>,
    pub carry: carry::Carry,
}

/// What the sliders did to every vertex of the skin before the pose.
#[derive(Default)]
pub(super) struct Ease {
    /// All that is not the work of the muscles.
    pub moved: Vec<Vec3>,
    /// How much of that is soft tissue in motion, nothing while it rests.
    pub swung: Vec<Vec3>,
    /// How far the muscles under it grew, and what shows of that through fat.
    pub growth: Vec<f32>,
    pub imprint: Vec<f32>,
}

/// The figure that the inner layers fill.
pub(super) struct Body<'a> {
    pub skin: usize,
    pub ease: Ease,
    pub form: carry::Form<'a>,
    /// How far the drawing of a face moved the vertices of the skin after the
    /// pose. Nothing on the head of the plain mannequin.
    pub drawn: Vec<Vec3>,
    pub loads: &'a [fascia::Response],
    pub mats: &'a [Mat4],
    pub turns: &'a [Quat],
    pub scale: f32,
}

/// Depth of the ground under the muscles of a region, millimetres.
fn core(ground: Ground) -> f32 {
    match ground {
        Ground::Trunk => 6.2,
        Ground::Neck => 4.0,
        Ground::Head => 5.6,
        Ground::Arm => 4.8,
        Ground::Fore => 3.8,
        Ground::Hand | Ground::Foot => 2.6,
        Ground::Thigh => 6.0,
        Ground::Shin => 4.6,
    }
}

/// Colour of a muscle where it turns to sinew and sinks into a furrow.
pub(super) fn tint(mut color: [f32; 4], [white, shade, ..]: [f32; 4]) -> [f32; 4] {
    for (c, sinew) in color.iter_mut().zip(SINEW) {
        *c = (*c + (sinew - *c) * white) * (1.0 - FURROW * shade);
    }
    color
}

/// The lining of the mouth hangs down into the neck. A finger has its place
/// beside it on the texture.
fn is_lining(v: &SculptedVertex) -> bool {
    v.uv.x > 0.755 && v.uv.y < 0.14 && v.pos.x.abs() < 0.08
}

/// The head under its skin, for the muscles that lie on the skull.
fn scalp(head: &solid::Sampled, eye: f32) -> shell::Shell {
    let field = |p: Vec3| head.at(p) + 3.0;
    let [lo, hi] = [
        Vec3::new(-96.0, -112.0, -118.0),
        Vec3::new(96.0, 142.0, 112.0),
    ];
    let mesh = solid::mesh(&field, lo, hi, 5.0);
    let eye = Vec3::Y * eye;
    shell::Shell::new(mesh.points.iter().map(|p| *p + eye).collect(), mesh.faces)
}

impl Inner {
    pub fn build(
        submeshes: &mut Vec<SculptedSubmesh>,
        bones: &[SculptedBone],
        gender: CharacterGender,
        shape: impl Fn(&mut Vec<Vec3>),
    ) -> Self {
        let is_skin =
            |sm: &SculptedSubmesh| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7;
        let Some(skin) = submeshes.iter().position(is_skin) else {
            return Self::default();
        };
        let Some(mut chart) = canon::Chart::draw(&submeshes[skin], bones) else {
            return Self::default();
        };
        // The thighs of a man reach higher into his hips than in the canon.
        let hip = bones.iter().find(|b| b.role == BoneRole::UpperLegL);
        let rise = hip.map_or(0.0, |b| b.head_rest.y * 1000.0 - chart.trunk.level(916.0));
        chart.thigh = chart.thigh.shortened(rise.max(0.0));
        let hide = Hide::new(&submeshes[skin], chart.head.1, gender, shape);
        let mut flesh = Flesh::under(&submeshes[skin], &hide, bones, &chart, gender);
        let shell = flesh.shell(&hide);
        let surface = surface(&submeshes[skin], &hide);
        let skull = couture::solid::Solid::new(gender);
        let [lo, hi] = [
            Vec3::new(-124.0, -130.0, -150.0),
            Vec3::new(124.0, 182.0, 144.0),
        ];
        let head = solid::Sampled::new(&|p| skull.skull(p), lo, hi, 7.0);
        let site = bones::Site {
            chart: &chart,
            bones,
            skin: &surface,
            flesh: &shell,
            head: &head,
            gender,
        };
        let skeleton = site.skeleton();
        let room = hide.room(&submeshes[skin], &surface, &skeleton);
        fasten(&mut submeshes[skin], &hide, &surface, bones, &skeleton);
        let scalp = scalp(&head, chart.head.1);
        let letter = if gender == CharacterGender::Female {
            'F'
        } else {
            'M'
        };
        let mut made = ground(&submeshes[skin], &hide, bones, chart.head.1, letter);
        let body = &submeshes[skin];
        let laid = share_out(STRAPS, HANDS, |strap| {
            let middle = matches!(
                strap.name,
                "Fascia_LineaAlba" | "Fascia_Thoracolumbar" | "Fascia_Nuchae"
            );
            let sides: &[(f32, &str, u8)] = if middle {
                &[(1.0, "", 0)]
            } else {
                &[(1.0, ".L", 0), (-1.0, ".R", 1)]
            };
            let lay = |&(side, tag, right): &(f32, &str, u8)| {
                let (mut mesh, holds) = if strap.ground() == Ground::Head {
                    strap.on_skull(&chart, &scalp, bones, side)?
                } else {
                    strap.piece(&chart, &shell, body, side)?
                };
                mesh.name = format!("{letter} | {}{tag}:{}", strap.name, mesh.material_id);
                if mesh.limb_slot > 0 {
                    mesh.limb_slot += right;
                }
                Some((mesh, holds))
            };
            sides.iter().filter_map(lay).collect::<Vec<_>>()
        });
        made.extend(laid.into_iter().flatten());
        for part in skeleton {
            let joint = bones.iter().position(|b| b.name == part.joint);
            let Some(joint) = joint else { continue };
            let mut mesh = blank(part.material);
            mesh.name = format!("{letter} | {}", part.name);
            mesh.layer = SubmeshLayer::L1Skeleton;
            mesh.limb_slot = bones[joint].limb_slot;
            // The knee cap goes with the knee.
            mesh.is_distal = bones[joint].is_distal || part.name.starts_with("Patella");
            let is_breastbone = part.name.starts_with("Sternum");
            let places = part.mesh.points.iter().zip(&part.mesh.normals);
            let vertices = places.zip(&part.mesh.shade).map(|((p, n), shade)| {
                let (joints, weights) = if is_breastbone {
                    over(body, &surface, *p)
                } else {
                    ([joint as u16, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
                };
                SculptedVertex {
                    pos: *p * 0.001,
                    normal: *n,
                    uv: Vec2::ZERO,
                    joints,
                    weights,
                    aux: [0.0, 0.0, HOLLOW * shade, 0.0],
                }
            });
            mesh.vertices = vertices.collect();
            mesh.indices = part.mesh.faces.into_iter().flatten().collect();
            finish(&mut mesh);
            made.push((mesh, Vec::new()));
        }
        let mut pads = Vec::new();
        for name in FAT {
            let over = flesh.fat(&submeshes[skin], &hide, &surface, bones, name);
            let mut mesh = cap(&submeshes[skin], &over);
            mesh.name = format!("{letter} | {name}:6");
            pads.push((mesh.name.clone(), over));
            made.push((mesh, Vec::new()));
        }
        // Whatever else is on the head and the neck follows their skin.
        let eye = chart.head.1;
        let is_near = |p: Vec3| p.y > eye - 190.0 && p.x.abs() < 110.0;
        let around = (0u32..).zip(&hide.points).zip(&hide.is_plain);
        let around = around.filter(|((_, p), &plain)| plain && is_near(**p));
        let is_headed = |mesh: &SculptedSubmesh| {
            let joint = mesh.vertices.first().map(|v| usize::from(v.joints[0]));
            let role = joint.and_then(|j| bones.get(j)).map(|b| b.role);
            matches!(role, Some(BoneRole::Head | BoneRole::Jaw | BoneRole::Neck))
        };
        let headed = made
            .iter()
            .filter(|(mesh, holds)| holds.is_empty() && is_headed(mesh));
        let headed = headed.map(|(mesh, _)| carry::Under {
            name: mesh.name.clone(),
            whole: ["| Vert_", "| Disc_"]
                .iter()
                .any(|bone| mesh.name.contains(bone))
                .then(|| usize::from(mesh.vertices[0].joints[0])),
            points: mesh.vertices.iter().map(|v| v.pos * 1000.0).collect(),
        });
        let carry = carry::Carry::new(
            around.map(|((i, p), _)| (i, *p)),
            &headed.collect::<Vec<_>>(),
            hide.head_way(&submeshes[skin]),
        );
        flesh.holds = vec![Vec::new(); submeshes.len()];
        // Muscles of the file keep their place, everything that is bound to
        // them finds the new ones there.
        for (mesh, holds) in made {
            let old = submeshes.iter().position(|sm| sm.name == mesh.name);
            if let Some(at) = old {
                let is_left_biceps = submeshes[at].is_left_biceps;
                submeshes[at] = SculptedSubmesh {
                    is_left_biceps,
                    ..mesh
                };
                flesh.holds[at] = holds;
            } else {
                submeshes.push(mesh);
                flesh.holds.push(holds);
            }
        }
        let is_woman = gender == CharacterGender::Female;
        let pads = pads.into_iter().filter_map(|(name, over)| {
            Some(Pad {
                mesh: submeshes.iter().position(|sm| sm.name == name)?,
                over,
                always: is_woman && name.contains("Breast"),
            })
        });
        let pads = pads.collect();
        Self {
            flesh,
            pads,
            room,
            carry,
        }
    }

    /// Skin that the sliders draw in comes to rest on the muscles and the
    /// bones under it. `points` are its places before the pose, `even` is the
    /// part of an imprint that it shows.
    pub fn support(&self, skin: &SculptedSubmesh, ease: &Ease, even: f32, points: &mut [Vec3]) {
        for (i, (p, v)) in points.iter_mut().zip(&skin.vertices).enumerate() {
            let (Some(room), Some(shift)) = (self.room.get(i), self.flesh.shift.get(i)) else {
                return;
            };
            let up = (ease.moved[i] - *shift).dot(v.normal) + ease.imprint[i] * even;
            let least = self.flesh.over(i, ease, v.normal).max(-room);
            *p += v.normal * (least - up).max(0.0);
        }
    }

    /// Whether a mesh lies on the flesh and is posed by [`fill`].
    ///
    /// [`fill`]: SculptedCharacterAsset::fill
    pub fn holds(&self, mesh: usize) -> bool {
        self.flesh.holds.get(mesh).is_some_and(|h| !h.is_empty())
            || self.pads.iter().any(|pad| pad.mesh == mesh)
    }
}

/// Weights of the skin over a place. The breastbone lies right under it and
/// bends with it, however little.
fn over(skin: &SculptedSubmesh, surface: &shell::Shell, p: Vec3) -> ([u16; 4], [f32; 4]) {
    let mut near: Vec<(f32, u32)> = Vec::new();
    surface.near(p, 44.0, |i, _, far| near.push((far, i)));
    let least = near.iter().map(|(far, _)| *far).fold(f32::MAX, f32::min);
    let mut sums: Vec<(u16, f32)> = Vec::new();
    for (far, i) in near {
        let share = ((least - far) / 200.0).exp();
        let v = &skin.vertices[i as usize];
        for (joint, w) in v
            .joints
            .into_iter()
            .zip(v.weights)
            .filter(|(_, w)| *w > 0.0)
        {
            match sums.iter_mut().find(|(j, _)| *j == joint) {
                Some((_, sum)) => *sum += w * share,
                None => sums.push((joint, w * share)),
            }
        }
    }
    sums.sort_by(|a, b| b.1.total_cmp(&a.1));
    sums.truncate(4);
    let total = sums.iter().map(|(_, w)| w).sum::<f32>().max(1e-6);
    let (mut joints, mut weights) = ([0; 4], [0.0; 4]);
    for (k, (joint, w)) in sums.into_iter().enumerate() {
        (joints[k], weights[k]) = (joint, w / total);
    }
    (joints, weights)
}

/// Skin over the collar bone and the ridge of the shoulder blade goes with
/// them. An arm that is raised would drag it off the bones.
fn fasten(
    skin: &mut SculptedSubmesh,
    hide: &Hide,
    surface: &shell::Shell,
    bones: &[SculptedBone],
    skeleton: &[bones::Part],
) {
    use BoneRole::*;
    let joint = |name: &str| bones.iter().position(|b| b.name == name);
    for (side, arms) in [
        (1.0, [UpperArmL, UpperArmTwistL]),
        (-1.0, [UpperArmR, UpperArmTwistR]),
    ] {
        let mut ridge: Vec<(Vec3, usize)> = Vec::new();
        for part in skeleton {
            let is_shoulder = part.name.starts_with("Clavicle") || part.name.starts_with("Scapula");
            let Some(joint) = joint(&part.joint).filter(|_| is_shoulder) else {
                continue;
            };
            let near = part.mesh.points.iter().filter(|p| p.x * side > 0.0);
            let near = near.filter(|p| {
                let depth = surface.depth_within(**p, 22.0);
                depth.is_some_and(|(depth, _)| depth < 14.0)
            });
            ridge.extend(near.map(|p| (*p, joint)));
        }
        let low = ridge.iter().map(|(p, _)| p.y).fold(f32::MAX, f32::min) - 50.0;
        for (v, p) in skin.vertices.iter_mut().zip(&hide.points) {
            if p.x * side < 20.0 || p.y < low {
                continue;
            }
            let far = ridge
                .iter()
                .map(|&(q, joint)| (q.distance_squared(*p), joint));
            let Some((far, joint)) = far.min_by(|a, b| a.0.total_cmp(&b.0)) else {
                continue;
            };
            let far = far.sqrt();
            // The arm lets go of it slowly, the chest close to the bones.
            let [arm, chest] = [34.0, 30.0].map(|soft| 1.0 - smoothstep01((far - 11.0) / soft));
            let mut all: Vec<(u16, f32)> = v.joints.into_iter().zip(v.weights).collect();
            let mut taken = 0.0;
            for (j, w) in &mut all {
                let share = match bones.get(usize::from(*j)).map(|b| b.role) {
                    Some(role) if arms.contains(&role) => arm,
                    Some(Chest | UpperChest) => chest,
                    _ => 0.0,
                };
                taken += *w * share;
                *w *= 1.0 - share;
            }
            if taken <= 0.0 {
                continue;
            }
            match all
                .iter_mut()
                .find(|(j, w)| usize::from(*j) == joint && *w > 0.0)
            {
                Some((_, w)) => *w += taken,
                None => all.push((joint as u16, taken)),
            }
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            let total: f32 = all.iter().take(4).map(|(_, w)| w).sum();
            for (k, &(j, w)) in all.iter().take(4).enumerate() {
                v.joints[k] = j;
                v.weights[k] = w / total;
            }
        }
    }
}

/// Fat that can gather over the muscles.
const FAT: [&str; 5] = [
    "Belly_Adipose",
    "Breast_Tissue.L",
    "Breast_Tissue.R",
    "Glute_Adipose.L",
    "Glute_Adipose.R",
];

/// A piece of the skin as a mesh of its own.
fn cap(skin: &SculptedSubmesh, over: &[(u32, f32, Vec3)]) -> SculptedSubmesh {
    let mut mesh = blank(6);
    mesh.layer = SubmeshLayer::L2Adipose;
    let mut index = std::collections::HashMap::new();
    for (k, &(i, ..)) in (0u32..).zip(over) {
        index.insert(i, k);
        mesh.vertices.push(SculptedVertex {
            aux: [0.0; 4],
            ..skin.vertices[i as usize]
        });
    }
    for t in skin.indices.chunks_exact(3) {
        if let [Some(a), Some(b), Some(c)] = [t[0], t[1], t[2]].map(|i| index.get(&i)) {
            mesh.indices.extend([*a, *b, *c]);
        }
    }
    finish(&mut mesh);
    // Vertices along the seams of the texture stand for one place.
    let mut groups = std::collections::HashMap::new();
    for (group, &(i, ..)) in mesh.seam_weld_groups.iter_mut().zip(over) {
        let next = groups.len() as u32;
        *group = *groups
            .entry(skin.seam_weld_groups[i as usize])
            .or_insert(next);
    }
    mesh.weld_group_count = groups.len() as u32;
    mesh
}

/// The outside of the skin in millimetres, without the lining of the mouth.
fn surface(skin: &SculptedSubmesh, hide: &Hide) -> shell::Shell {
    let is_outside = |f: &[u32; 3]| f.iter().any(|&i| !is_lining(&skin.vertices[i as usize]));
    let faces = hide.faces(skin).into_iter().filter(is_outside);
    shell::Shell::new(hide.points.clone(), faces.collect())
}

/// An empty mesh of the second layer.
fn blank(material_id: u8) -> SculptedSubmesh {
    SculptedSubmesh {
        name: String::new(),
        layer: SubmeshLayer::L2Muscle,
        material_id,
        limb_slot: 0,
        is_distal: false,
        muscle_region: MuscleRegion::Other,
        vertices: Vec::new(),
        indices: Vec::new(),
        quads: Vec::new(),
        stumps: Vec::new(),
        blink: Vec::new(),
        blink_l: Vec::new(),
        blink_r: Vec::new(),
        ink_parts: Vec::new(),
        brow_spine_dy: Vec::new(),
        ear_mask: Vec::new(),
        seam_weld_groups: Vec::new(),
        weld_group_count: 0,
        rest_centroid: Vec3::ZERO,
        is_left_biceps: false,
    }
}

/// Fills in what follows from the vertices and the faces of a mesh.
fn finish(mesh: &mut SculptedSubmesh) {
    let count = mesh.vertices.len();
    let mut normals = vec![Vec3::ZERO; count];
    for t in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].pos);
        let area = (b - a).cross(c - a);
        for &i in t {
            normals[i as usize] += area;
        }
    }
    for (v, n) in mesh.vertices.iter_mut().zip(normals) {
        v.normal = n.normalize_or(Vec3::Y);
    }
    mesh.rest_centroid = mesh.vertices.iter().map(|v| v.pos).sum::<Vec3>() / count.max(1) as f32;
    mesh.seam_weld_groups = (0..count as u32).collect();
    mesh.weld_group_count = count as u32;
}

/// The deep muscles that all others lie on, one closed surface under the skin
/// from the jaw to the wrists and ankles.
fn ground(
    skin: &SculptedSubmesh,
    hide: &Hide,
    bones: &[SculptedBone],
    eye: f32,
    letter: char,
) -> Vec<(SculptedSubmesh, Vec<Hold>)> {
    use BoneRole::*;
    let is_throat = |i: usize| {
        let (p, n) = (hide.points[i], hide.normals[i]);
        let y = p.y - eye;
        let under = n.y < -0.45 && p.z < 58.0;
        let fold = p.x.abs() < 50.0 && p.z < 48.0 && y < -84.0;
        (-130.0..-46.0).contains(&y) && (under || fold)
    };
    let heel = bones.iter().find(|b| b.role == FootL);
    let heel = heel.map_or(Vec3::ZERO, |b| b.head_rest * 1000.0);
    let region = |(i, v): (usize, &SculptedVertex)| {
        let k = (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]));
        let role = bones
            .get(usize::from(v.joints[k.unwrap_or(0)]))
            .map_or(Other, |b| b.role);
        match role {
            // The floor of the mouth closes the neck from above.
            Head | Jaw | Other if hide.is_plain[i] && is_throat(i) => Some(Ground::Neck),
            // The hollow over the heel is filled down to its bone.
            FootL | FootR
                if hide.points[i].y > heel.y - 24.0 && hide.points[i].z < heel.z + 18.0 =>
            {
                Some(Ground::Shin)
            }
            Head | Jaw | EyeL | EyeR | HandL | HandR | FootL | FootR | ToesL | ToesR | Other => {
                None
            }
            Neck => Some(Ground::Neck),
            UpperArmL | UpperArmR | UpperArmTwistL | UpperArmTwistR => Some(Ground::Arm),
            LowerArmL | LowerArmR | ForearmTwistL | ForearmTwistR => Some(Ground::Fore),
            UpperLegL | UpperLegR | UpperLegTwistL | UpperLegTwistR => Some(Ground::Thigh),
            LowerLegL | LowerLegR => Some(Ground::Shin),
            _ => Some(Ground::Trunk),
        }
    };
    let regions: Vec<_> = skin.vertices.iter().enumerate().map(region).collect();
    let net = &hide.net;
    let place = |i: u32| skin.seam_weld_groups[i as usize] as usize;
    // The ground changes its depth gradually.
    let mut depth = vec![6.5; net.first.len()];
    for (i, region) in (0u32..).zip(&regions) {
        if let Some(region) = *region {
            depth[place(i)] = core(region);
        }
    }
    net.blur(&mut depth, 5);
    // Its open ends close in around the bones.
    let mut ways = vec![f32::MAX; depth.len()];
    let mut open: Vec<usize> = Vec::new();
    for t in skin.indices.chunks_exact(3) {
        let bare = t.iter().filter(|&&i| regions[i as usize].is_none()).count();
        if bare > 0 && bare < 3 {
            for &i in t.iter().filter(|&&i| regions[i as usize].is_none()) {
                ways[place(i)] = 0.0;
                open.push(place(i));
            }
        }
    }
    const CLOSE: f32 = 22.0;
    let at = |p: usize| hide.points[net.first[p] as usize];
    while let Some(p) = open.pop() {
        for &q in &net.near[p] {
            let way = ways[p] + at(p).distance(at(q));
            if way < ways[q] && way < CLOSE {
                ways[q] = way;
                open.push(q);
            }
        }
    }
    for (depth, way) in depth.iter_mut().zip(&ways) {
        *depth += 11.0 * smoothstep01(1.0 - way / CLOSE);
    }
    let waist = bones
        .iter()
        .find(|b| b.role == Chest)
        .map_or(1.18, |b| b.head_rest.y);
    let mut parts = [("Core_ThoraxWall", true), ("Core_AbWall", false)].map(|(name, upper)| {
        let mut mesh = blank(4);
        mesh.name = format!("{letter} | {name}:4");
        (mesh, Vec::new(), upper, std::collections::HashMap::new())
    });
    for t in skin.indices.chunks_exact(3) {
        // Only the throat is closed by the row beyond it.
        let own = t.iter().filter_map(|&i| regions[i as usize]);
        let (count, is_throat) = own.fold((0, false), |(n, throat), ground| {
            (n + 1, throat || ground == Ground::Neck)
        });
        if count == 0 || (count < 3 && !is_throat) {
            continue;
        }
        let corners = [t[0], t[1], t[2]].map(|i| net.first[place(i)]);
        if corners[0] == corners[1] || corners[1] == corners[2] || corners[0] == corners[2] {
            continue;
        }
        let middle = corners
            .iter()
            .map(|&i| hide.points[i as usize].y)
            .sum::<f32>()
            / 3000.0;
        for (mesh, holds, upper, known) in &mut parts {
            if *upper != (middle > waist) {
                continue;
            }
            for i in corners {
                let next = mesh.vertices.len() as u32;
                let index = *known.entry(i).or_insert(next);
                if index == next {
                    mesh.vertices.push(SculptedVertex {
                        aux: [0.0; 4],
                        ..skin.vertices[i as usize]
                    });
                    holds.push(Hold {
                        corners: [i; 3],
                        share: [1.0, 0.0, 0.0],
                        sink: 0.001 * depth[place(i)],
                    });
                }
                mesh.indices.push(index);
            }
        }
    }
    parts
        .into_iter()
        .map(|(mut mesh, holds, ..)| {
            finish(&mut mesh);
            (mesh, holds)
        })
        .collect()
}

impl Strap {
    fn material(&self) -> u8 {
        if self.name.starts_with("Mus_") {
            3
        } else {
            5
        }
    }

    /// A muscle that lies on the skull and moves with it and the jaw.
    fn on_skull(
        &self,
        chart: &canon::Chart,
        scalp: &shell::Shell,
        bones: &[SculptedBone],
        side: f32,
    ) -> Option<(SculptedSubmesh, Vec<Hold>)> {
        let laid = self.lay(chart, scalp, side, core(Ground::Head))?;
        let joint = |role| bones.iter().position(|b| b.role == role);
        let [head, jaw] = [joint(BoneRole::Head)?, joint(BoneRole::Jaw)?];
        // The one ends on the jaw, the other runs along the whole of its branch.
        let from = if self.name == "Mus_Masseter" {
            0.2
        } else {
            0.7
        };
        let mut mesh = blank(self.material());
        let spots = laid.spots.iter().enumerate();
        let vertices = spots.map(|(i, spot)| {
            let share = smoothstep01((laid.gone[i] - from) / (1.0 - from));
            SculptedVertex {
                pos: (spot.at - spot.out * laid.sinks[i]) * 0.001,
                normal: spot.out,
                uv: laid.uvs[i],
                joints: [head as u16, jaw as u16, 0, 0],
                weights: [1.0 - share, share, 0.0, 0.0],
                aux: [laid.white[i], laid.shade[i], 0.0, 0.0],
            }
        });
        mesh.vertices = vertices.collect();
        mesh.indices = laid.faces.into_iter().flatten().collect();
        finish(&mut mesh);
        Some((mesh, Vec::new()))
    }

    /// The muscle as a mesh of the model, held by the flesh.
    fn piece(
        &self,
        chart: &canon::Chart,
        flesh: &shell::Shell,
        skin: &SculptedSubmesh,
        side: f32,
    ) -> Option<(SculptedSubmesh, Vec<Hold>)> {
        let ground = self.ground();
        let laid = self.lay(chart, flesh, side, core(ground))?;
        let mut mesh = blank(self.material());
        let mut holds = Vec::with_capacity(laid.spots.len());
        for (i, spot) in laid.spots.iter().enumerate() {
            let to = spot.at - spot.out * laid.sinks[i];
            let corners = spot.corners.iter().zip(spot.share);
            let flat: Vec3 = corners.map(|(&c, s)| flesh.points[c as usize] * s).sum();
            holds.push(Hold {
                corners: spot.corners,
                share: spot.share,
                sink: 0.001 * (flat - to).dot(spot.out),
            });
            let k = (0..3).max_by(|&a, &b| spot.share[a].total_cmp(&spot.share[b]))?;
            let near = &skin.vertices[spot.corners[k] as usize];
            mesh.vertices.push(SculptedVertex {
                pos: to * 0.001,
                normal: spot.out,
                uv: laid.uvs[i],
                joints: near.joints,
                weights: near.weights,
                aux: [laid.white[i], laid.shade[i], 0.0, 0.0],
            });
        }
        mesh.indices = laid.faces.into_iter().flatten().collect();
        finish(&mut mesh);
        (mesh.limb_slot, mesh.is_distal) = self.limb();
        mesh.muscle_region = match ground {
            _ if mesh.material_id != 3 => MuscleRegion::Other,
            Ground::Thigh | Ground::Shin | Ground::Foot if mesh.limb_slot > 0 => MuscleRegion::Leg,
            Ground::Arm | Ground::Fore | Ground::Hand if mesh.limb_slot > 0 => MuscleRegion::Arm,
            _ => MuscleRegion::from_name(self.name),
        };
        Some((mesh, holds))
    }
}

impl SculptedCharacterAsset {
    /// The bones, and the muscles that lie on the skull, in the pose.
    pub(super) fn bare(
        &self,
        mats: &[Mat4],
        params: &CausalDeformParams,
    ) -> Vec<EvaluatedSculptedSubmesh> {
        let is_inner = |layer| {
            matches!(
                layer,
                SubmeshLayer::L1Skeleton | SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose
            )
        };
        let meshes = self.submeshes.iter().enumerate();
        let firm = meshes.filter(|&(mesh, sm)| is_inner(sm.layer) && !self.inner.holds(mesh));
        let firm = firm.filter(|(_, sm)| sm.is_there(params));
        firm.map(|(_, sm)| sm.firm(mats, params)).collect()
    }

    /// The second layer in the pose of the skin over it.
    pub(super) fn fill(
        &self,
        body: &Body,
        params: &CausalDeformParams,
    ) -> Vec<EvaluatedSculptedSubmesh> {
        let skin = &self.submeshes[body.skin];
        let flesh = &self.inner.flesh;
        let (rest, mut at) = flesh.pose(skin, &body.ease, body.mats);
        let still = at.clone();
        let push = |i: usize, by: Vec3| at[i] += by;
        self.fascia
            .restore_joints(body.skin, &rest, &self.bones, body.turns, body.scale, push);
        let mut domes = Vec::new();
        for (_, end) in self.ends(params.limb_presence) {
            let (dome, bent) = end.close(body.turns[end.lead], |i| at[i as usize]);
            for (i, p) in bent {
                at[i as usize] = p;
            }
            domes.push(dome);
        }
        let bend: Vec<_> = at.iter().zip(&still).map(|(a, b)| *a - *b).collect();
        if body.form.map.is_some() {
            for ((p, v), plain) in at
                .iter_mut()
                .zip(&skin.vertices)
                .zip(&self.inner.carry.plain)
            {
                *p += body.form.way(*p, v.pos.y, *plain);
            }
        }
        for (p, way) in at.iter_mut().zip(&body.drawn) {
            *p += *way;
        }
        let posed = flesh.settle(skin, at, &domes);
        let meshes = self.submeshes.iter().zip(&flesh.holds).enumerate();
        let held = meshes.filter(|(_, (sm, holds))| !holds.is_empty() && sm.is_there(params));
        let held: Vec<_> = held.collect();
        let mut parts = share_out(&held, HANDS / 2, |&(mesh, (sm, holds))| {
            let load = body.loads.get(mesh).map_or(0.0, |r| r.tension);
            sm.dressed(holds.iter().map(|hold| posed.place(hold)), load, params)
        });
        let pads = self.inner.pads.iter().filter_map(|pad| {
            let at = flesh.swell(pad, skin, body, &rest, &bend)?;
            Some(self.submeshes[pad.mesh].dressed(at.into_iter(), 0.0, params))
        });
        parts.extend(pads);
        parts
    }
}

impl SculptedSubmesh {
    /// Whether the limb it belongs to is there.
    pub(super) fn is_there(&self, params: &CausalDeformParams) -> bool {
        match self.limb_slot {
            slot @ 1..=4 => match params.limb_presence[usize::from(slot) - 1] {
                LimbState::Full => true,
                LimbState::Stump => !self.is_distal,
                LimbState::Absent => false,
            },
            _ => true,
        }
    }

    /// A mesh that moves with its bones and nothing else.
    fn firm(&self, mats: &[Mat4], params: &CausalDeformParams) -> EvaluatedSculptedSubmesh {
        let color = super::material_base_color(self.material_id, params, false);
        let vertices = self.vertices.iter().map(|v| {
            let (pos, normal) = super::skin_pos_nor(v.pos, v.normal, v, mats);
            let mut color = color;
            if self.layer == SubmeshLayer::L2Muscle {
                color = tint(color, v.aux);
            } else {
                // It is darker in the hollows of a bone.
                color[..3].iter_mut().for_each(|c| *c *= 1.0 - v.aux[2]);
            }
            EvaluatedVertex {
                pos,
                normal: normal.normalize_or(Vec3::Y),
                uv: v.uv,
                color,
                layer_id: super::layer_to_shader_id(self.layer),
                material_id: self.material_id,
                face_mask: 0.0,
                tension: 0.0,
                part_id: super::part_id_for_layer(self.layer, self.limb_slot),
            }
        });
        EvaluatedSculptedSubmesh {
            name: self.name.clone(),
            layer: self.layer,
            material_id: self.material_id,
            vertices: vertices.collect(),
            indices: self.indices.clone(),
        }
    }

    /// A mesh of the second layer in its pose.
    fn dressed(
        &self,
        at: impl Iterator<Item = Vec3>,
        load: f32,
        params: &CausalDeformParams,
    ) -> EvaluatedSculptedSubmesh {
        let color = super::material_base_color(self.material_id, params, false);
        let vertices = at.zip(&self.vertices).map(|(pos, v)| EvaluatedVertex {
            pos,
            normal: v.normal,
            uv: v.uv,
            color: tint(color, v.aux),
            layer_id: super::layer_to_shader_id(self.layer),
            material_id: self.material_id,
            face_mask: 0.0,
            tension: load * (1.0 - v.aux[0]),
            part_id: super::part_id_for_layer(self.layer, self.limb_slot),
        });
        let mut vertices: Vec<_> = vertices.collect();
        super::recompute_welded_smooth_normals(
            &mut vertices,
            &self.indices,
            &self.seam_weld_groups,
            self.weld_group_count,
        );
        EvaluatedSculptedSubmesh {
            name: self.name.clone(),
            layer: self.layer,
            material_id: self.material_id,
            vertices,
            indices: self.indices.clone(),
        }
    }
}
