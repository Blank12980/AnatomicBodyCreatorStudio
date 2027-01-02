use studio_anatomy::{
    muscle_limb_slot, AttributeMesh, CanonicalSkinMesh, EvaluatedMuscle,
    EvaluatedSculptedCharacter, EvaluatedSculptedSubmesh, EvaluatedSoftTissue, SubmeshLayer,
};
use studio_math::{
    GpuVertex, Vec3, LAYER_CLOTH, LAYER_HAIR, LAYER_MUSCLE, LAYER_ROM_CONE, LAYER_SKELETON,
    LAYER_SKIN,
};
use studio_rhi::{IndexRange, SceneLayerRanges};
use studio_rig::{EvaluatedSkeleton, HumanoidJoint};
use studio_schema::{LimbState, MeshDetailLevel, ViewStageMode};

/// Packed CPU mesh sent to `studio-rhi-dx12` for rendering & `R32Uint` GPU Picking.
#[derive(Clone, Debug, Default)]
pub struct StudioSceneMesh {
    pub vertices: Vec<GpuVertex>,
    pub indices: Vec<u32>,
    pub layer_ranges: Option<SceneLayerRanges>,
}

impl StudioSceneMesh {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.layer_ranges = None;
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// Human-readable picking label corresponding to `part_id` stored in `GpuVertex::position.w`.
#[must_use]
pub fn picking_part_name(part_id: u32) -> &'static str {
    match part_id {
        0 => "Фон / сетка",
        1 => "Торс (Body)",
        2 => "Голова / лицо (Head)",
        3 => "Левая рука (LeftArm)",
        4 => "Правая рука (RightArm)",
        5 => "Левая нога (LeftLeg)",
        6 => "Правая нога (RightLeg)",
        10 => "Волосы (Hair)",
        20 => "Одежда (Outfit)",
        30..=70 => "Скелет / кость",
        80 => "ROM-конус",
        100..=140 => "Мышечная группа",
        // Garments, jewellery and hair ties answer to their export names.
        _ => studio_anatomy::blender_asset::atelier::slot(part_id)
            .map_or("Неизвестный узел", |s| s.0),
    }
}

struct EllipsoidSpec {
    center: Vec3,
    axis_y: Vec3,
    radii: Vec3,
    rings: usize,
    segs: usize,
    layer_id: f32,
    part_id: u32,
    tension: f32,
    color: [f32; 4],
}

fn push_ellipsoid(out: &mut StudioSceneMesh, spec: &EllipsoidSpec) {
    let EllipsoidSpec {
        center,
        axis_y,
        radii,
        rings,
        segs,
        layer_id,
        part_id,
        tension,
        color,
    } = *spec;
    let (rx, ry, rz) = (radii.x, radii.y, radii.z);
    let up = axis_y.normalize_or_zero();
    let ref_v = if up.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = up.cross(ref_v).normalize_or_zero();
    let w = up.cross(u).normalize_or_zero();
    let base = out.vertices.len() as u32;

    for ri in 0..=rings {
        let phi = ((ri as f32 / rings as f32) - 0.5) * std::f32::consts::PI * 0.96;
        let cp = phi.cos();
        let sp = phi.sin();
        for si in 0..segs {
            let th = (si as f32 / segs as f32) * std::f32::consts::TAU;
            let local = u * (th.cos() * rx * cp) + up * (sp * ry) + w * (th.sin() * rz * cp);
            let n = (u * (th.cos() * cp / rx.max(1e-4))
                + up * (sp / ry.max(1e-4))
                + w * (th.sin() * cp / rz.max(1e-4)))
            .normalize_or_zero();
            let p = center + local;
            out.vertices.push(GpuVertex {
                position: [p.x, p.y, p.z, part_id as f32],
                normal: [n.x, n.y, n.z, tension],
                uv_layer: [
                    si as f32 / segs as f32,
                    ri as f32 / rings as f32,
                    layer_id,
                    0.0,
                ],
                color,
            });
        }
    }
    for ri in 0..rings {
        for si in 0..segs {
            let sn = (si + 1) % segs;
            let a = base + (ri * segs + si) as u32;
            let b = base + (ri * segs + sn) as u32;
            let c = base + ((ri + 1) * segs + sn) as u32;
            let d = base + ((ri + 1) * segs + si) as u32;
            out.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
}

fn push_bone_segment(
    out: &mut StudioSceneMesh,
    a: Vec3,
    b: Vec3,
    radius: f32,
    part_id: u32,
    color: [f32; 4],
) {
    let dir = b - a;
    let len = dir.length();
    if len < 0.008 {
        return;
    }
    push_ellipsoid(
        out,
        &EllipsoidSpec {
            center: (a + b) * 0.5,
            axis_y: dir / len,
            radii: Vec3::new(radius, len * 0.52, radius),
            rings: 4,
            segs: 6,
            layer_id: LAYER_SKELETON,
            part_id,
            tension: 0.0,
            color,
        },
    );
}

fn push_rom_fan(
    out: &mut StudioSceneMesh,
    elbow: Vec3,
    radius: f32,
    max_deg: f32,
    side: f32,
    color: [f32; 4],
) {
    let steps = 10usize;
    let base = out.vertices.len() as u32;
    let n = Vec3::new(side, 0.0, 0.0);
    out.vertices.push(GpuVertex {
        position: [elbow.x, elbow.y, elbow.z, 80.0],
        normal: [n.x, n.y, n.z, 0.0],
        uv_layer: [0.5, 0.5, LAYER_ROM_CONE, 0.0],
        color,
    });
    for i in 0..=steps {
        let ang = (i as f32 / steps as f32) * max_deg.to_radians();
        let pt = elbow + Vec3::new(side * 0.01, -ang.cos() * radius, ang.sin() * radius);
        out.vertices.push(GpuVertex {
            position: [pt.x, pt.y, pt.z, 80.0],
            normal: [n.x, n.y, n.z, 0.0],
            uv_layer: [i as f32 / steps as f32, 1.0, LAYER_ROM_CONE, 0.0],
            color,
        });
    }
    for i in 0..steps {
        let a = base;
        let b = base + 1 + i as u32;
        let c = base + 2 + i as u32;
        out.indices.extend_from_slice(&[a, b, c, a, c, b]);
    }
}

fn append_attr_mesh(out: &mut StudioSceneMesh, attr: &AttributeMesh, layer_id: f32) {
    let base = out.vertices.len() as u32;
    for i in 0..attr.positions.len() {
        let p = attr.positions[i];
        let n = attr.normals[i];
        let uv = attr.uvs[i];
        out.vertices.push(GpuVertex {
            position: [p.x, p.y, p.z, attr.part_id as f32],
            normal: [n.x, n.y, n.z, 0.0],
            uv_layer: [uv.x, uv.y, layer_id, 0.0],
            color: attr.color,
        });
    }
    for &idx in &attr.indices {
        out.indices.push(base + idx);
    }
}

/// Assembles the unified multi-layer GPU vertex/index buffer covering Skeleton, ROM cones,
/// 26 Muscle groups, Canonical Quad Skin, Hair, and Outfit.
#[must_use]
pub fn build_studio_scene_mesh(
    skel: &EvaluatedSkeleton,
    muscles: &[EvaluatedMuscle],
    skin: &CanonicalSkinMesh,
    hair: Option<&AttributeMesh>,
    outfit: Option<&AttributeMesh>,
    accent_linear: [f32; 4],
) -> StudioSceneMesh {
    let mut out = StudioSceneMesh::default();
    let bone_col = [0.78, 0.82, 0.80, 1.0];
    let rom_col = if skel.rom_violations.is_empty() {
        accent_linear
    } else {
        [0.78, 0.20, 0.16, 1.0]
    };

    // 1. Skeleton bone segments + joint markers + ROM cone at elbows.
    for j in HumanoidJoint::ALL {
        let p = skel.posed_pos(j);
        if let Some(parent) = j.parent() {
            push_bone_segment(
                &mut out,
                skel.posed_pos(parent),
                p,
                0.014,
                30 + j.index().min(40) as u32,
                bone_col,
            );
        }
        push_ellipsoid(
            &mut out,
            &EllipsoidSpec {
                center: p,
                axis_y: Vec3::Y,
                radii: Vec3::splat(0.018),
                rings: 4,
                segs: 6,
                layer_id: LAYER_SKELETON,
                part_id: 30,
                tension: 0.0,
                color: accent_linear,
            },
        );
    }
    push_rom_fan(
        &mut out,
        skel.posed_pos(HumanoidJoint::RightLowerArm),
        0.16,
        142.0,
        -1.0,
        rom_col,
    );
    push_rom_fan(
        &mut out,
        skel.posed_pos(HumanoidJoint::LeftLowerArm),
        0.16,
        142.0,
        1.0,
        rom_col,
    );

    // 2. Analytical volume-preserving muscles (26 groups).
    for (i, m) in muscles.iter().enumerate() {
        let tint = if m.deep_layer {
            [
                accent_linear[0] * 0.65,
                accent_linear[1] * 0.65,
                accent_linear[2] * 0.65,
                1.0,
            ]
        } else {
            accent_linear
        };
        push_ellipsoid(
            &mut out,
            &EllipsoidSpec {
                center: m.center_world,
                axis_y: m.axis,
                radii: Vec3::new(m.posed_rx_m, m.posed_length_m * 0.5, m.posed_rz_m),
                rings: 6,
                segs: 10,
                layer_id: LAYER_MUSCLE,
                part_id: 100 + i.min(40) as u32,
                tension: m.tension,
                color: tint,
            },
        );
    }

    // 3. Canonical quad skin (triangulated deterministically).
    let skin_base = out.vertices.len() as u32;
    for i in 0..skin.positions.len() {
        let p = skin.positions[i];
        let n = skin.normals[i];
        let uv = skin.uvs[i];
        out.vertices.push(GpuVertex {
            position: [p.x, p.y, p.z, skin.part_ids[i] as f32],
            normal: [n.x, n.y, n.z, skin.tension[i]],
            uv_layer: [uv.x, uv.y, LAYER_SKIN, skin.face_mask[i]],
            color: [0.85, 0.74, 0.66, 1.0],
        });
    }
    for idx in skin.triangulated_indices() {
        out.indices.push(skin_base + idx);
    }

    // 4. Attributes: hair & auto-fitted outfit.
    if let Some(h) = hair {
        append_attr_mesh(&mut out, h, LAYER_HAIR);
    }
    if let Some(o) = outfit {
        append_attr_mesh(&mut out, o, LAYER_CLOTH);
    }

    out
}

// On the swept hair mesh, constant-U edges follow each lock. Average their
// directions *after* skinning so the specular band is continuous over each
// quad diagonal, including during changes in bend at the shoulder.
fn hair_tangents(sm: &EvaluatedSculptedSubmesh) -> Vec<Vec3> {
    let mut tangent = vec![Vec3::ZERO; sm.vertices.len()];
    for tri in sm.indices.chunks_exact(3) {
        for k in 0..3 {
            let i = tri[k] as usize;
            let j = tri[(k + 1) % 3] as usize;
            let a = &sm.vertices[i];
            let b = &sm.vertices[j];
            if a.uv.x == b.uv.x && a.uv.y != b.uv.y {
                let along = (b.pos - a.pos).normalize_or_zero() * (b.uv.y - a.uv.y).signum();
                tangent[i] += along;
                tangent[j] += along;
                break;
            }
        }
    }
    for t in &mut tangent {
        *t = t.normalize_or(Vec3::NEG_Y);
    }
    tangent
}

fn append_sculpted_vertices(out: &mut StudioSceneMesh, sm: &EvaluatedSculptedSubmesh, off: Vec3) {
    let tangents = (sm.material_id == 18).then(|| hair_tangents(sm));
    out.vertices.reserve(sm.vertices.len());
    for (i, v) in sm.vertices.iter().enumerate() {
        let p = v.pos + off;
        let encoded_layer = v.layer_id + f32::from(v.material_id) * 0.01;
        let mut vertex = GpuVertex {
            position: [p.x, p.y, p.z, v.part_id as f32],
            normal: [v.normal.x, v.normal.y, v.normal.z, v.tension],
            uv_layer: [v.uv.x, v.uv.y, encoded_layer, v.face_mask],
            color: v.color,
        };
        if let Some(t) = &tangents {
            // Length carries the tip mask to the outline pass. The lit
            // pass recovers the unit tangent before interpolation.
            let fibre = t[i] * (1.0 + v.face_mask);
            vertex.normal[3] = fibre.x;
            vertex.uv_layer[3] = fibre.y;
            vertex.color[3] = fibre.z;
        }
        out.vertices.push(vertex);
    }
}

/// Appends a real sculpted Blender character (`L1/L2/L3`) into a GPU [`StudioSceneMesh`] at `x_offset`.
/// Encodes `material_id` into the fractional part of `uv_layer.z` (`layer_id + material_id * 0.01`).
pub fn append_sculpted_character(
    out: &mut StudioSceneMesh,
    ch: &EvaluatedSculptedCharacter,
    x_offset: f32,
    include_l1: bool,
    include_l2: bool,
    include_l3: bool,
) {
    let off = Vec3::new(x_offset, 0.0, 0.0);
    for sm in &ch.submeshes {
        let keep = match sm.layer {
            SubmeshLayer::L1Skeleton => include_l1,
            SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => include_l2,
            _ => include_l3,
        };
        if !keep || sm.vertices.is_empty() || sm.indices.is_empty() {
            continue;
        }
        let base = out.vertices.len() as u32;
        append_sculpted_vertices(out, sm, off);
        for &idx in &sm.indices {
            out.indices.push(base + idx);
        }
    }
}

/// Eyes, mouth and drawn ink sit on the face and carry their own contour.
fn without_outline(sm: &EvaluatedSculptedSubmesh) -> bool {
    sm.layer == SubmeshLayer::L3FaceDetail || matches!(sm.material_id, 9..=17)
}

#[derive(Default)]
struct SculptedIndexBuckets {
    skeleton: Vec<u32>,
    muscles: Vec<u32>,
    skin_outlined: Vec<u32>,
    skin_detail: Vec<u32>,
    hair_outfit: Vec<u32>,
}

impl SculptedIndexBuckets {
    fn reserve_for(
        &mut self,
        ch: &EvaluatedSculptedCharacter,
        include_l1: bool,
        include_l2: bool,
        include_l3: bool,
    ) {
        for sm in &ch.submeshes {
            let n = sm.indices.len();
            match sm.layer {
                SubmeshLayer::L1Skeleton if include_l1 => self.skeleton.reserve(n),
                SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose if include_l2 => {
                    self.muscles.reserve(n);
                }
                SubmeshLayer::L3HairShort
                | SubmeshLayer::L3HairBob
                | SubmeshLayer::L3HairLong
                | SubmeshLayer::L3HairSculpted
                | SubmeshLayer::L3OutfitAthletic
                | SubmeshLayer::L3OutfitTunic
                    if include_l3 =>
                {
                    self.hair_outfit.reserve(n);
                }
                SubmeshLayer::L3Body | SubmeshLayer::L3Eyes | SubmeshLayer::L3FaceDetail
                    if include_l3 =>
                {
                    if without_outline(sm) {
                        self.skin_detail.reserve(n);
                    } else {
                        self.skin_outlined.reserve(n);
                    }
                }
                _ => {}
            }
        }
    }

    fn finish_into(self, out: &mut StudioSceneMesh) {
        let total = self.skeleton.len()
            + self.muscles.len()
            + self.skin_outlined.len()
            + self.skin_detail.len()
            + self.hair_outfit.len();
        out.indices.reserve(total);
        let mut push_bucket = |b: &[u32]| {
            let start = out.indices.len() as u32;
            out.indices.extend_from_slice(b);
            IndexRange {
                start,
                count: b.len() as u32,
            }
        };
        let skeleton = push_bucket(&self.skeleton);
        let muscles = push_bucket(&self.muscles);
        let skin_outlined = push_bucket(&self.skin_outlined);
        let skin_detail = push_bucket(&self.skin_detail);
        let hair_outfit = push_bucket(&self.hair_outfit);
        out.layer_ranges = Some(SceneLayerRanges {
            skeleton,
            muscles,
            skin_outlined,
            skin_detail,
            hair_outfit,
        });
    }
}

fn append_sculpted_character_bucketed(
    out: &mut StudioSceneMesh,
    buckets: &mut SculptedIndexBuckets,
    ch: &EvaluatedSculptedCharacter,
    x_offset: f32,
    include_l1: bool,
    include_l2: bool,
    include_l3: bool,
) {
    let off = Vec3::new(x_offset, 0.0, 0.0);
    for sm in &ch.submeshes {
        let keep = match sm.layer {
            SubmeshLayer::L1Skeleton => include_l1,
            SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => include_l2,
            _ => include_l3,
        };
        if !keep || sm.vertices.is_empty() || sm.indices.is_empty() {
            continue;
        }
        let base = out.vertices.len() as u32;
        append_sculpted_vertices(out, sm, off);
        let dst = match sm.layer {
            SubmeshLayer::L1Skeleton => &mut buckets.skeleton,
            SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => &mut buckets.muscles,
            SubmeshLayer::L3HairShort
            | SubmeshLayer::L3HairBob
            | SubmeshLayer::L3HairLong
            | SubmeshLayer::L3HairSculpted
            | SubmeshLayer::L3OutfitAthletic
            | SubmeshLayer::L3OutfitTunic => &mut buckets.hair_outfit,
            _ if without_outline(sm) => &mut buckets.skin_detail,
            _ => &mut buckets.skin_outlined,
        };
        dst.reserve(sm.indices.len());
        for &idx in &sm.indices {
            dst.push(base + idx);
        }
    }
}

/// Builds a complete sculpted stage mesh for Single (`x=0`), Twin `F/M` (`±0.66`), or Triad `L1|L2|L3` (`-1.14, 0, +1.14`).
/// Packs indices into contiguous `SceneLayerRanges` buckets so passes cull invisible layers on CPU
/// and preserve hardware Early-Z (Hi-Z) on GPU.
#[must_use]
pub fn build_sculpted_stage_mesh(
    mode: ViewStageMode,
    is_new_character: bool,
    hero: &EvaluatedSculptedCharacter,
    twin_male: Option<&EvaluatedSculptedCharacter>,
) -> StudioSceneMesh {
    let mut out = StudioSceneMesh::default();
    let mut buckets = SculptedIndexBuckets::default();
    if is_new_character {
        out.vertices
            .reserve(hero.total_verts + twin_male.map_or(0, |m| m.total_verts));
        buckets.reserve_for(hero, false, false, true);
        if let Some(male) = twin_male {
            buckets.reserve_for(male, false, false, true);
        }
        append_sculpted_character_bucketed(&mut out, &mut buckets, hero, -0.66, false, false, true);
        if let Some(male) = twin_male {
            append_sculpted_character_bucketed(
                &mut out,
                &mut buckets,
                male,
                0.66,
                false,
                false,
                true,
            );
        }
    } else if mode == ViewStageMode::Triad {
        out.vertices.reserve(hero.total_verts * 2);
        buckets.reserve_for(hero, true, false, false);
        buckets.reserve_for(hero, true, true, false);
        buckets.reserve_for(hero, false, false, true);
        append_sculpted_character_bucketed(&mut out, &mut buckets, hero, -1.14, true, false, false);
        append_sculpted_character_bucketed(&mut out, &mut buckets, hero, 0.0, true, true, false);
        append_sculpted_character_bucketed(&mut out, &mut buckets, hero, 1.14, false, false, true);
    } else {
        out.vertices.reserve(hero.total_verts);
        buckets.reserve_for(hero, true, true, true);
        append_sculpted_character_bucketed(&mut out, &mut buckets, hero, 0.0, true, true, true);
    }
    buckets.finish_into(&mut out);
    out
}

/// Configuration for building the full spatial stage mesh (Single, Twin F/M, or Triad L1|L2|L3).
pub struct StageBuildConfig {
    pub mode: ViewStageMode,
    pub is_new_character: bool,
    pub detail: MeshDetailLevel,
    pub accent_linear: [f32; 4],
    pub skin_color_linear: [f32; 4],
}

/// Character layer bundle passed to [`append_character_layers`] and [`build_studio_stage_mesh`].
pub struct CharacterLayerSet<'a> {
    pub skel: &'a EvaluatedSkeleton,
    pub muscles: &'a [EvaluatedMuscle],
    pub soft_tissues: &'a [EvaluatedSoftTissue],
    pub skin: &'a CanonicalSkinMesh,
    pub eyes: Option<(&'a AttributeMesh, &'a [[f32; 4]])>,
    pub hair: Option<&'a AttributeMesh>,
    pub outfit: Option<&'a AttributeMesh>,
}

fn append_attr_mesh_offset(
    out: &mut StudioSceneMesh,
    attr: &AttributeMesh,
    layer_id: f32,
    offset: Vec3,
    per_vert_colors: Option<&[[f32; 4]]>,
) {
    let base = out.vertices.len() as u32;
    for i in 0..attr.positions.len() {
        let p = attr.positions[i] + offset;
        let n = attr.normals[i];
        let uv = attr.uvs[i];
        let col = per_vert_colors
            .and_then(|c| c.get(i).copied())
            .unwrap_or(attr.color);
        out.vertices.push(GpuVertex {
            position: [p.x, p.y, p.z, attr.part_id as f32],
            normal: [n.x, n.y, n.z, 0.0],
            uv_layer: [uv.x, uv.y, layer_id, 0.0],
            color: col,
        });
    }
    for &idx in &attr.indices {
        out.indices.push(base + idx);
    }
}

/// Appends selected causal layers (`L1`, `L2`, `L3`) for one character positioned at `x_offset`.
/// Respects L1 `limb_presence` for both skeleton bones and dependent L2 muscles.
#[allow(clippy::too_many_arguments)]
pub fn append_character_layers(
    out: &mut StudioSceneMesh,
    x_offset: f32,
    include_l1: bool,
    include_l2: bool,
    include_l3: bool,
    set: &CharacterLayerSet<'_>,
    detail: MeshDetailLevel,
    accent_linear: [f32; 4],
    skin_color_linear: [f32; 4],
) {
    let off = Vec3::new(x_offset, 0.0, 0.0);
    let (rings, segs) = detail.ellipsoid_rings_segs();
    let bone_col = [0.78, 0.82, 0.80, 1.0];
    let adipose_col = [0.74, 0.52, 0.34, 1.0];
    let muscle_col = [0.68, 0.24, 0.20, 1.0];
    let rom_col = if set.skel.rom_violations.is_empty() {
        accent_linear
    } else {
        [0.78, 0.20, 0.16, 1.0]
    };

    if include_l1 {
        for j in HumanoidJoint::ALL {
            if !set.skel.is_joint_present(j) {
                continue;
            }
            let p = set.skel.posed_pos(j) + off;
            if let Some(parent) = j.parent() {
                if set.skel.is_joint_present(parent) {
                    push_bone_segment(
                        out,
                        set.skel.posed_pos(parent) + off,
                        p,
                        0.014,
                        30 + j.index().min(40) as u32,
                        bone_col,
                    );
                }
            }
            push_ellipsoid(
                out,
                &EllipsoidSpec {
                    center: p,
                    axis_y: Vec3::Y,
                    radii: Vec3::splat(0.018),
                    rings: 4,
                    segs: 6,
                    layer_id: LAYER_SKELETON,
                    part_id: 30,
                    tension: 0.0,
                    color: [0.44, 0.63, 0.79, 1.0],
                },
            );
        }
        if set.skel.limb_presence[1] == LimbState::Full {
            push_rom_fan(
                out,
                set.skel.posed_pos(HumanoidJoint::RightLowerArm) + off,
                0.15,
                142.0,
                -1.0,
                rom_col,
            );
        }
        if set.skel.limb_presence[0] == LimbState::Full {
            push_rom_fan(
                out,
                set.skel.posed_pos(HumanoidJoint::LeftLowerArm) + off,
                0.15,
                142.0,
                1.0,
                rom_col,
            );
        }
    }

    if include_l2 {
        for (i, m) in set.muscles.iter().enumerate() {
            if let Some((slot, distal)) = muscle_limb_slot(&m.id) {
                let st = set.skel.limb_presence[slot];
                if st == LimbState::Absent || (st == LimbState::Stump && distal) {
                    continue;
                }
            }
            let tint = if m.deep_layer {
                [
                    muscle_col[0] * 0.72,
                    muscle_col[1] * 0.72,
                    muscle_col[2] * 0.72,
                    1.0,
                ]
            } else {
                muscle_col
            };
            push_ellipsoid(
                out,
                &EllipsoidSpec {
                    center: m.center_world + off,
                    axis_y: m.axis,
                    radii: Vec3::new(m.posed_rx_m, m.posed_length_m * 0.5, m.posed_rz_m),
                    rings,
                    segs,
                    layer_id: LAYER_MUSCLE,
                    part_id: 100 + i.min(40) as u32,
                    tension: m.tension,
                    color: tint,
                },
            );
        }
        for pad in set.soft_tissues {
            push_ellipsoid(
                out,
                &EllipsoidSpec {
                    center: pad.center_world + off,
                    axis_y: pad.axis,
                    radii: pad.radii,
                    rings,
                    segs,
                    layer_id: LAYER_MUSCLE,
                    part_id: pad.part_id,
                    tension: 0.0,
                    color: adipose_col,
                },
            );
        }
    }

    if include_l3 {
        let skin_base = out.vertices.len() as u32;
        for i in 0..set.skin.positions.len() {
            let p = set.skin.positions[i] + off;
            let n = set.skin.normals[i];
            let uv = set.skin.uvs[i];
            out.vertices.push(GpuVertex {
                position: [p.x, p.y, p.z, set.skin.part_ids[i] as f32],
                normal: [n.x, n.y, n.z, set.skin.tension[i]],
                uv_layer: [uv.x, uv.y, LAYER_SKIN, set.skin.face_mask[i]],
                color: skin_color_linear,
            });
        }
        for idx in set.skin.triangulated_indices() {
            out.indices.push(skin_base + idx);
        }
        if let Some((eye_mesh, eye_cols)) = set.eyes {
            append_attr_mesh_offset(out, eye_mesh, LAYER_SKIN, off, Some(eye_cols));
        }
        if let Some(h) = set.hair {
            append_attr_mesh_offset(out, h, LAYER_HAIR, off, None);
        }
        if let Some(o) = set.outfit {
            append_attr_mesh_offset(out, o, LAYER_CLOTH, off, None);
        }
    }
}

/// Builds the full stage mesh for Single (`x = 0`), Triad (`L1 | L2 | L3`), or Twin `F / M`.
#[must_use]
pub fn build_studio_stage_mesh(
    cfg: &StageBuildConfig,
    hero: &CharacterLayerSet<'_>,
    twin_male: Option<&CharacterLayerSet<'_>>,
) -> StudioSceneMesh {
    let mut out = StudioSceneMesh::default();
    if cfg.is_new_character {
        append_character_layers(
            &mut out,
            -0.62,
            false,
            false,
            true,
            hero,
            cfg.detail,
            cfg.accent_linear,
            cfg.skin_color_linear,
        );
        if let Some(male) = twin_male {
            append_character_layers(
                &mut out,
                0.62,
                false,
                false,
                true,
                male,
                cfg.detail,
                cfg.accent_linear,
                [0.80, 0.66, 0.58, 1.0],
            );
        }
    } else if cfg.mode == ViewStageMode::Triad {
        append_character_layers(
            &mut out,
            -1.10,
            true,
            false,
            false,
            hero,
            cfg.detail,
            cfg.accent_linear,
            cfg.skin_color_linear,
        );
        append_character_layers(
            &mut out,
            0.0,
            true,
            true,
            false,
            hero,
            cfg.detail,
            cfg.accent_linear,
            cfg.skin_color_linear,
        );
        append_character_layers(
            &mut out,
            1.10,
            false,
            false,
            true,
            hero,
            cfg.detail,
            cfg.accent_linear,
            cfg.skin_color_linear,
        );
    } else {
        append_character_layers(
            &mut out,
            0.0,
            true,
            true,
            true,
            hero,
            cfg.detail,
            cfg.accent_linear,
            cfg.skin_color_linear,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_math::Vec2;

    #[test]
    fn every_worn_thing_has_a_name_when_picked() {
        let known = |id: u32| picking_part_name(id) != picking_part_name(9999);
        let (garments, closet) = (200..=206, 270..=284);
        let nails = (230..=234).chain(240..=244);
        assert!(garments.chain(closet).chain(nails).all(known));
        assert_eq!(picking_part_name(279), "Headwear");
        assert_eq!(picking_part_name(207), "Hair.Ties");
        assert!(!known(299));
    }

    fn dummy_submesh(layer: SubmeshLayer, material_id: u8) -> EvaluatedSculptedSubmesh {
        EvaluatedSculptedSubmesh {
            name: "Test".into(),
            layer,
            material_id,
            vertices: vec![
                studio_anatomy::EvaluatedVertex {
                    pos: Vec3::ZERO,
                    normal: Vec3::Z,
                    uv: Vec2::ZERO,
                    color: [1.0; 4],
                    layer_id: 0.0,
                    material_id,
                    face_mask: 0.0,
                    tension: 0.0,
                    part_id: 1,
                };
                3
            ],
            indices: vec![0, 1, 2],
        }
    }

    #[test]
    fn hair_highlight_follows_the_bisector_of_a_bent_lock() {
        let mut lock = dummy_submesh(SubmeshLayer::L3HairLong, 18);
        lock.vertices.resize(6, lock.vertices[0]);
        for (row, center) in [Vec3::Y, Vec3::ZERO, Vec3::NEG_Z].into_iter().enumerate() {
            for side in 0..2 {
                let vertex = &mut lock.vertices[2 * row + side];
                vertex.pos = center + Vec3::X * side as f32;
                vertex.uv = Vec2::new(side as f32, row as f32 * 0.5);
            }
        }
        let mut mesh = StudioSceneMesh::default();
        for triangles in [
            [0, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4],
            [0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4],
        ] {
            lock.indices = triangles.to_vec();
            mesh.vertices.clear();
            append_sculpted_vertices(&mut mesh, &lock, Vec3::X);
            for v in &mesh.vertices[2..4] {
                let tangent = Vec3::new(v.normal[3], v.uv_layer[3], v.color[3]);
                assert!(tangent.distance((Vec3::NEG_Y + Vec3::NEG_Z).normalize()) < 1e-5);
            }
        }
    }

    #[test]
    fn hair_tip_packing_keeps_direction_and_skips_the_ink_material() {
        for (layer, mat) in [
            (SubmeshLayer::L3HairBob, 18),
            (SubmeshLayer::L3FaceDetail, 10),
        ] {
            let mut piece = dummy_submesh(layer, mat);
            let expected = Vec3::new(0.4, -0.7, 0.5).normalize();
            piece.vertices.resize(6, piece.vertices[0]);
            for (i, v) in piece.vertices.iter_mut().enumerate() {
                let row = (i / 2) as f32;
                let column = (i % 2) as f32;
                v.uv = Vec2::new(column, row * 0.5);
                v.pos = expected * row + Vec3::X * column;
                v.face_mask = row * 0.5;
            }
            piece.indices = vec![0, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4];
            let mut mesh = StudioSceneMesh::default();
            append_sculpted_vertices(&mut mesh, &piece, Vec3::ZERO);
            for (i, v) in mesh.vertices.iter().enumerate() {
                let mask = (i / 2) as f32 * 0.5;
                if mat == 18 {
                    let fibre = Vec3::new(v.normal[3], v.uv_layer[3], v.color[3]);
                    assert!((fibre.length() - 1.0 - mask).abs() < 1e-5);
                    assert!(fibre.normalize().distance(expected) < 1e-5);
                } else {
                    assert_eq!(v.uv_layer[3], mask);
                    assert_eq!(v.color, piece.vertices[i].color);
                }
            }
        }
    }

    #[test]
    fn sculpted_stage_mesh_buckets_cover_all_indices_contiguously() {
        let hero = EvaluatedSculptedCharacter {
            submeshes: vec![
                dummy_submesh(SubmeshLayer::L1Skeleton, 0),
                dummy_submesh(SubmeshLayer::L2Muscle, 3),
                dummy_submesh(SubmeshLayer::L3Body, 7),
                dummy_submesh(SubmeshLayer::L3Eyes, 11),
                dummy_submesh(SubmeshLayer::L3HairBob, 18),
                dummy_submesh(SubmeshLayer::L3OutfitTunic, 19),
            ],
            causal_hashes: Default::default(),
            total_height_m: 1.68,
            min_sole_y: 0.0,
            hand_focus: [None, None],
            eye_world_y: 1.545,
            total_tris: 6,
            total_verts: 18,
            pose: Default::default(),
        };
        let mesh = build_sculpted_stage_mesh(ViewStageMode::Single, false, &hero, None);
        let r = mesh.layer_ranges.expect("layer_ranges populated");
        assert_eq!(r.skeleton, IndexRange { start: 0, count: 3 });
        assert_eq!(r.muscles, IndexRange { start: 3, count: 3 });
        assert_eq!(r.skin_outlined, IndexRange { start: 6, count: 3 });
        assert_eq!(r.skin_detail, IndexRange { start: 9, count: 3 });
        assert_eq!(
            r.hair_outfit,
            IndexRange {
                start: 12,
                count: 6
            }
        );
        assert_eq!(
            r.skeleton.count
                + r.muscles.count
                + r.skin_outlined.count
                + r.skin_detail.count
                + r.hair_outfit.count,
            mesh.indices.len() as u32
        );
    }
}
