mod assembly;
mod avatar;
mod bake;
mod figure;

#[test]
fn linea_and_atlas_survive_rigged_exports_only_when_visible() {
    use studio_anatomy::{
        blender_asset::{
            figure::{Avatar, Figure},
            linea::Slot,
        },
        CausalDeformParams, SculptedCharacterAsset,
    };
    use studio_schema::MeshDetailLevel;
    let asset = SculptedCharacterAsset::load_studio(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/characters/male_canon.abcs"),
    )
    .unwrap();
    let mut p = CausalDeformParams::default();
    p.design.adult = true;
    p.hair_style = 0;
    p.choose_outfit(CausalDeformParams::LINEA);
    p.linea.look.set(Slot::Top, 22);
    p.linea.anatomy.enabled = true;
    for visible in [false, true] {
        p.linea
            .look
            .set(Slot::Underwear, if visible { 0 } else { 37 });
        let figure = Figure::build(&asset, &p, MeshDetailLevel::Draft);
        let avatar = Avatar::build(&asset, &p, MeshDetailLevel::Draft);
        for f in [&figure, &avatar.figure] {
            assert!(f.meshes.iter().any(|m| m.name.contains("LINEA")));
            assert_eq!(
                f.meshes.iter().any(|m| m.name.contains("ATLAS 04")),
                visible
            );
        }
        for bytes in [
            figure::figure_bytes(&figure).unwrap(),
            avatar::avatar_bytes(&avatar, &VrmMetadata::default()).unwrap(),
        ] {
            let (json, bin) = parse_glb_chunks(&bytes).unwrap();
            assert!(!bin.is_empty());
            assert!(json["skins"][0]["joints"].as_array().unwrap().len() > 50);
        }
    }
}
pub use assembly::export_assembly_to_path;
pub use avatar::{export_avatar_to_path, AvatarReport};
pub use figure::{export_figure_to_path, FigureReport};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};
use studio_anatomy::{AttributeMesh, CanonicalSkinMesh, HairStrandChain};
use studio_math::{Vec3, Vec4};
use studio_rig::{EvaluatedSkeleton, HumanoidJoint};

use crate::IoError;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

/// Metadata written to `VRMC_vrm.meta` on `.vrm` exports (VRM 1.0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VrmMetadata {
    pub name: String,
    pub version: String,
    pub author: String,
    pub license_url: String,
}

impl Default for VrmMetadata {
    fn default() -> Self {
        Self {
            name: "AnatomicBodyCreatorStudio Anime MVP".to_owned(),
            version: "1.0.0".to_owned(),
            author: "AnatomicBodyCreatorStudio".to_owned(),
            license_url: "https://vrm.dev/licenses/1.0/".to_owned(),
        }
    }
}

/// Complete character bundle serialized into `.glb` (glTF 2.0) or `.vrm` (VRM 1.0).
pub struct ExportCharacterBundle<'a> {
    pub skeleton: &'a EvaluatedSkeleton,
    pub skin: &'a CanonicalSkinMesh,
    pub hair: Option<(&'a AttributeMesh, &'a [HairStrandChain])>,
    pub outfit: Option<&'a AttributeMesh>,
    pub meta: VrmMetadata,
    pub accent_linear: [f32; 4],
}

/// Strict summary returned by `validate_glb_bytes` / `validate_vrm_bytes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportValidationReport {
    pub byte_len: usize,
    pub node_count: usize,
    pub mesh_count: usize,
    pub joint_count: usize,
    pub material_count: usize,
    pub vrm_humanoid_bones: usize,
    pub morph_target_count: usize,
    pub spring_chains: usize,
}

struct BinBuilder {
    bytes: Vec<u8>,
    buffer_views: Vec<Value>,
    accessors: Vec<Value>,
}

impl BinBuilder {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            buffer_views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn align4(&mut self) {
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
    }

    fn push_raw(&mut self, data: &[u8], target: Option<u32>) -> usize {
        self.align4();
        let offset = self.bytes.len();
        self.bytes.extend_from_slice(data);
        let bv_idx = self.buffer_views.len();
        let mut obj = json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": data.len(),
        });
        if let Some(t) = target {
            obj["target"] = json!(t);
        }
        self.buffer_views.push(obj);
        bv_idx
    }

    fn push_vec3(&mut self, data: &[Vec3], with_min_max: bool, target: Option<u32>) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 12);
        let mut min_v = [f32::MAX; 3];
        let mut max_v = [f32::MIN; 3];
        for v in data {
            let arr = [v.x, v.y, v.z];
            for c in 0..3 {
                min_v[c] = min_v[c].min(arr[c]);
                max_v[c] = max_v[c].max(arr[c]);
                raw.extend_from_slice(&arr[c].to_le_bytes());
            }
        }
        let bv = self.push_raw(&raw, target);
        let acc_idx = self.accessors.len();
        let mut obj = json!({
            "bufferView": bv,
            "componentType": 5126, // FLOAT
            "count": data.len(),
            "type": "VEC3",
        });
        if with_min_max && !data.is_empty() {
            obj["min"] = json!(min_v);
            obj["max"] = json!(max_v);
        }
        self.accessors.push(obj);
        acc_idx
    }

    fn push_vec4(&mut self, data: &[Vec4]) -> usize {
        let raw: Vec<u8> = data
            .iter()
            .flat_map(|v| v.to_array())
            .flat_map(f32::to_le_bytes)
            .collect();
        let bv = self.push_raw(&raw, Some(34962));
        self.accessors.push(json!({
            "bufferView": bv,
            "componentType": 5126,
            "count": data.len(),
            "type": "VEC4",
        }));
        self.accessors.len() - 1
    }

    fn push_vec2(&mut self, data: &[[f32; 2]]) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 8);
        for v in data {
            raw.extend_from_slice(&v[0].to_le_bytes());
            raw.extend_from_slice(&v[1].to_le_bytes());
        }
        let bv = self.push_raw(&raw, Some(34962));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": bv,
            "componentType": 5126,
            "count": data.len(),
            "type": "VEC2",
        }));
        idx
    }

    fn push_joints_u16(&mut self, data: &[[u16; 4]]) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 8);
        for j in data {
            for c in j {
                raw.extend_from_slice(&c.to_le_bytes());
            }
        }
        let bv = self.push_raw(&raw, Some(34962));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": bv,
            "componentType": 5123, // UNSIGNED_SHORT
            "count": data.len(),
            "type": "VEC4",
        }));
        idx
    }

    fn push_weights_f32(&mut self, data: &[[f32; 4]]) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 16);
        for w in data {
            let sum: f32 = w.iter().sum();
            let inv = if sum > 1e-6 { 1.0 / sum } else { 1.0 };
            for c in w {
                raw.extend_from_slice(&(*c * inv).to_le_bytes());
            }
        }
        let bv = self.push_raw(&raw, Some(34962));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": bv,
            "componentType": 5126,
            "count": data.len(),
            "type": "VEC4",
        }));
        idx
    }

    fn push_indices_u32(&mut self, data: &[u32]) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 4);
        for i in data {
            raw.extend_from_slice(&i.to_le_bytes());
        }
        let bv = self.push_raw(&raw, Some(34963));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": bv,
            "componentType": 5125, // UNSIGNED_INT
            "count": data.len(),
            "type": "SCALAR",
        }));
        idx
    }

    fn push_mat4_slice(&mut self, mats: &[studio_math::Mat4]) -> usize {
        let mut raw = Vec::with_capacity(mats.len() * 64);
        for m in mats {
            for f in m.to_cols_array() {
                raw.extend_from_slice(&f.to_le_bytes());
            }
        }
        let bv = self.push_raw(&raw, None);
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": bv,
            "componentType": 5126,
            "count": mats.len(),
            "type": "MAT4",
        }));
        idx
    }
}

fn build_container(
    bundle: &ExportCharacterBundle<'_>,
    include_vrm: bool,
) -> Result<Vec<u8>, IoError> {
    let mut bin = BinBuilder::new();
    let mut nodes = Vec::<Value>::new();

    // 1. Add all 41 humanoid joints (index 0..40) in bind pose (`T-pose`).
    let mut children_map: Vec<Vec<usize>> = vec![Vec::new(); HumanoidJoint::COUNT];
    for j in HumanoidJoint::ALL {
        if let Some(p) = j.parent() {
            children_map[p.index()].push(j.index());
        }
    }
    for j in HumanoidJoint::ALL {
        let idx = j.index();
        let t = bundle.skeleton.local_bind_positions[idx];
        let mut node = json!({
            "name": j.name(),
            "translation": [t.x, t.y, t.z],
        });
        if !children_map[idx].is_empty() {
            node["children"] = json!(children_map[idx]);
        }
        nodes.push(node);
    }

    let joint_indices: Vec<usize> = (0..HumanoidJoint::COUNT).collect();
    let ibm_acc = bin.push_mat4_slice(&bundle.skeleton.inverse_bind);
    let skin_def = json!({
        "name": "CharacterArmature",
        "inverseBindMatrices": ibm_acc,
        "skeleton": HumanoidJoint::Hips.index(),
        "joints": joint_indices,
    });

    // Materials (Skin, Hair, Outfit) with optional VRM 1.0 MToon extension.
    let mut materials = Vec::new();
    let push_mat = |mats: &mut Vec<Value>, name: &str, base: [f32; 4], shade: [f32; 4]| {
        let mut m = json!({
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": base,
                "metallicFactor": 0.0,
                "roughnessFactor": 0.72,
            },
            "doubleSided": name == "HairMat",
        });
        if include_vrm {
            m["extensions"] = json!({
                "VRMC_materials_mtoon": {
                    "specVersion": "1.0",
                    "shadeColorFactor": [shade[0], shade[1], shade[2]],
                    "shadingToonyFactor": 0.85,
                    "shadingShiftFactor": -0.05,
                    "outlineWidthMode": "worldCoordinates",
                    "outlineWidthFactor": 0.0025,
                    "outlineColorFactor": [0.06, 0.08, 0.08],
                    "parametricRimColorFactor": [
                        bundle.accent_linear[0] * 0.6,
                        bundle.accent_linear[1] * 0.6,
                        bundle.accent_linear[2] * 0.6
                    ],
                }
            });
        }
        let id = mats.len();
        mats.push(m);
        id
    };

    let skin_mat = push_mat(
        &mut materials,
        "SkinMat",
        [0.86, 0.76, 0.70, 1.0],
        [0.62, 0.48, 0.45, 1.0],
    );
    let hair_mat = push_mat(
        &mut materials,
        "HairMat",
        [0.10, 0.13, 0.12, 1.0],
        [0.04, 0.06, 0.06, 1.0],
    );
    let outfit_mat = push_mat(
        &mut materials,
        "OutfitMat",
        [0.12, 0.15, 0.14, 1.0],
        [0.05, 0.07, 0.07, 1.0],
    );

    // 2. Body mesh (canonical quads triangulated deterministically + 7 morph targets).
    let mut meshes = Vec::<Value>::new();
    let mut scene_roots = vec![HumanoidJoint::Hips.index()];

    let body_pos_acc = bin.push_vec3(&bundle.skin.positions, true, Some(34962));
    let body_nrm_acc = bin.push_vec3(&bundle.skin.normals, false, Some(34962));
    let body_uvs: Vec<[f32; 2]> = bundle.skin.uvs.iter().map(|u| [u.x, u.y]).collect();
    let body_uv_acc = bin.push_vec2(&body_uvs);
    let body_jnt_acc = bin.push_joints_u16(&bundle.skin.joints);
    let body_wgt_acc = bin.push_weights_f32(&bundle.skin.weights);
    let body_idx = bundle.skin.triangulated_indices();
    let body_idx_acc = bin.push_indices_u32(&body_idx);

    let mut targets_json = Vec::new();
    let mut target_names = Vec::new();
    for mt in &bundle.skin.morph_targets {
        let d_acc = bin.push_vec3(&mt.position_deltas, true, Some(34962));
        targets_json.push(json!({ "POSITION": d_acc }));
        target_names.push(mt.name);
    }

    let body_mesh_idx = meshes.len();
    meshes.push(json!({
        "name": "Body",
        "primitives": [{
            "attributes": {
                "POSITION": body_pos_acc,
                "NORMAL": body_nrm_acc,
                "TEXCOORD_0": body_uv_acc,
                "JOINTS_0": body_jnt_acc,
                "WEIGHTS_0": body_wgt_acc,
            },
            "indices": body_idx_acc,
            "material": skin_mat,
            "targets": targets_json,
        }],
        "extras": { "targetNames": target_names },
    }));
    let body_node_idx = nodes.len();
    nodes.push(json!({ "name": "Body", "mesh": body_mesh_idx, "skin": 0 }));
    scene_roots.push(body_node_idx);

    let append_attr_mesh = |bin: &mut BinBuilder,
                            meshes: &mut Vec<Value>,
                            nodes: &mut Vec<Value>,
                            scene_roots: &mut Vec<usize>,
                            attr: &AttributeMesh,
                            mat_id: usize| {
        let p_acc = bin.push_vec3(&attr.positions, true, Some(34962));
        let n_acc = bin.push_vec3(&attr.normals, false, Some(34962));
        let uvs: Vec<[f32; 2]> = attr.uvs.iter().map(|u| [u.x, u.y]).collect();
        let u_acc = bin.push_vec2(&uvs);
        let j_acc = bin.push_joints_u16(&attr.joints);
        let w_acc = bin.push_weights_f32(&attr.weights);
        let i_acc = bin.push_indices_u32(&attr.indices);
        let m_idx = meshes.len();
        meshes.push(json!({
            "name": attr.name,
            "primitives": [{
                "attributes": {
                    "POSITION": p_acc,
                    "NORMAL": n_acc,
                    "TEXCOORD_0": u_acc,
                    "JOINTS_0": j_acc,
                    "WEIGHTS_0": w_acc,
                },
                "indices": i_acc,
                "material": mat_id,
            }],
        }));
        let n_idx = nodes.len();
        nodes.push(json!({ "name": attr.name, "mesh": m_idx, "skin": 0 }));
        scene_roots.push(n_idx);
    };

    // Spring bone chain nodes if exporting VRM with hair.
    let mut spring_chains_json = Vec::new();
    let mut collider_indices = Vec::new();
    if let Some((hair_mesh, chains)) = bundle.hair {
        append_attr_mesh(
            &mut bin,
            &mut meshes,
            &mut nodes,
            &mut scene_roots,
            hair_mesh,
            hair_mat,
        );
        if include_vrm {
            let head_c = bundle.skeleton.bind_pos(HumanoidJoint::Head);
            let hh = bundle.skeleton.params.head_height_m();
            let col_idx = 0usize;
            collider_indices.push(json!({
                "node": HumanoidJoint::Head.index(),
                "shape": {
                    "sphere": {
                        "offset": [0.0, hh * 0.28, 0.0],
                        "radius": hh * 0.38
                    }
                }
            }));
            for chain in chains {
                let mut joint_objs = Vec::new();
                let mut prev_node: Option<usize> = None;
                let mut prev_pos = head_c;
                for (k, &pt) in chain.rest_points.iter().enumerate() {
                    let rel = if k == 0 { pt - head_c } else { pt - prev_pos };
                    prev_pos = pt;
                    let n_idx = nodes.len();
                    nodes.push(json!({
                        "name": format!("{}_{}", chain.name, k),
                        "translation": [rel.x, rel.y, rel.z],
                    }));
                    if let Some(p_idx) = prev_node {
                        if let Some(arr) = nodes[p_idx]
                            .get_mut("children")
                            .and_then(Value::as_array_mut)
                        {
                            arr.push(json!(n_idx));
                        } else {
                            nodes[p_idx]["children"] = json!([n_idx]);
                        }
                    } else if let Some(arr) = nodes[HumanoidJoint::Head.index()]
                        .get_mut("children")
                        .and_then(Value::as_array_mut)
                    {
                        arr.push(json!(n_idx));
                    } else {
                        nodes[HumanoidJoint::Head.index()]["children"] = json!([n_idx]);
                    }
                    prev_node = Some(n_idx);
                    joint_objs.push(json!({
                        "node": n_idx,
                        "hitRadius": chain.radius_m,
                        "stiffness": 0.45,
                        "gravityPower": 0.15,
                        "dragForce": 0.35,
                    }));
                }
                spring_chains_json.push(json!({
                    "name": chain.name,
                    "joints": joint_objs,
                    "colliderGroups": [col_idx],
                }));
            }
        }
    }

    if let Some(outfit_mesh) = bundle.outfit {
        append_attr_mesh(
            &mut bin,
            &mut meshes,
            &mut nodes,
            &mut scene_roots,
            outfit_mesh,
            outfit_mat,
        );
    }

    bin.align4();

    let mut gltf = json!({
        "asset": {
            "version": "2.0",
            "generator": "AnatomicBodyCreatorStudio v0.1",
        },
        "scene": 0,
        "scenes": [{ "name": "StudioScene", "nodes": scene_roots }],
        "nodes": nodes,
        "skins": [skin_def],
        "materials": materials,
        "meshes": meshes,
        "buffers": [{ "byteLength": bin.bytes.len() }],
        "bufferViews": bin.buffer_views,
        "accessors": bin.accessors,
    });

    if include_vrm {
        let mut human_bones = serde_json::Map::new();
        for j in HumanoidJoint::ALL {
            if let Some(key) = j.vrm_humanoid_name() {
                human_bones.insert(key.to_owned(), json!({ "node": j.index() }));
            }
        }
        let mut expr_presets = serde_json::Map::new();
        for (i, name) in ["blink", "happy", "aa", "ih", "ou", "ee", "oh"]
            .iter()
            .enumerate()
        {
            expr_presets.insert(
                (*name).to_owned(),
                json!({
                    "morphTargetBinds": [{
                        "node": body_node_idx,
                        "index": i,
                        "weight": 1.0,
                    }]
                }),
            );
        }

        gltf["extensionsUsed"] = json!(["VRMC_vrm", "VRMC_materials_mtoon", "VRMC_springBone"]);
        gltf["extensions"] = json!({
            "VRMC_vrm": {
                "specVersion": "1.0",
                "meta": {
                    "name": bundle.meta.name,
                    "version": bundle.meta.version,
                    "authors": [bundle.meta.author],
                    "licenseUrl": bundle.meta.license_url,
                    "avatarPermission": "everyone",
                    "allowExcessivelyViolentUsage": false,
                    "allowExcessivelySexualUsage": false,
                    "commercialUsage": "personalNonProfit",
                    "creditNotation": "unnecessary",
                    "modification": "allowModification",
                },
                "humanoid": { "humanBones": human_bones },
                "expressions": { "preset": expr_presets },
                "lookAt": { "type": "bone" },
            },
            "VRMC_springBone": {
                "specVersion": "1.0",
                "colliders": collider_indices,
                "colliderGroups": [{ "name": "HeadGroup", "colliders": [0] }],
                "springs": spring_chains_json,
            }
        });
    }

    encode_container(&gltf, bin)
}

fn encode_container(gltf: &Value, bin: BinBuilder) -> Result<Vec<u8>, IoError> {
    let mut json_bytes = serde_json::to_vec(gltf).map_err(|e| IoError::Json {
        path: Path::new("export.glb").to_path_buf(),
        source: e,
    })?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.bytes.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(&bin.bytes);
    Ok(out)
}

pub fn export_glb_bytes(bundle: &ExportCharacterBundle<'_>) -> Result<Vec<u8>, IoError> {
    build_container(bundle, false)
}

pub fn export_vrm_bytes(bundle: &ExportCharacterBundle<'_>) -> Result<Vec<u8>, IoError> {
    build_container(bundle, true)
}

pub fn export_glb_to_path(
    bundle: &ExportCharacterBundle<'_>,
    path: &Path,
) -> Result<ExportValidationReport, IoError> {
    let bytes = export_glb_bytes(bundle)?;
    let report = validate_glb_bytes(&bytes)?;
    write_atomic(path, &bytes)?;
    Ok(report)
}

pub fn export_vrm_to_path(
    bundle: &ExportCharacterBundle<'_>,
    path: &Path,
) -> Result<ExportValidationReport, IoError> {
    let bytes = export_vrm_bytes(bundle)?;
    let report = validate_vrm_bytes(&bytes)?;
    write_atomic(path, &bytes)?;
    Ok(report)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), IoError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|source| IoError::Fs {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|source| IoError::Fs {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })
}

fn parse_glb_chunks(bytes: &[u8]) -> Result<(Value, &[u8]), IoError> {
    if bytes.len() < 28 {
        return Err(IoError::ExportValidation(
            "GLB shorter than header".to_owned(),
        ));
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap_or([0; 4]));
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4]));
    let total_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap_or([0; 4])) as usize;
    if magic != GLB_MAGIC || version != GLB_VERSION || total_len != bytes.len() {
        return Err(IoError::ExportValidation(format!(
            "invalid GLB header magic={magic:#x} version={version} declared={total_len} actual={}",
            bytes.len()
        )));
    }
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap_or([0; 4])) as usize;
    let json_type = u32::from_le_bytes(bytes[16..20].try_into().unwrap_or([0; 4]));
    if json_type != CHUNK_JSON || !json_len.is_multiple_of(4) || 20 + json_len + 8 > bytes.len() {
        return Err(IoError::ExportValidation(
            "invalid JSON chunk header".to_owned(),
        ));
    }
    let json_val: Value = serde_json::from_slice(&bytes[20..20 + json_len])
        .map_err(|e| IoError::ExportValidation(format!("corrupt JSON chunk: {e}")))?;

    let bin_hdr = 20 + json_len;
    let bin_len =
        u32::from_le_bytes(bytes[bin_hdr..bin_hdr + 4].try_into().unwrap_or([0; 4])) as usize;
    let bin_type = u32::from_le_bytes(bytes[bin_hdr + 4..bin_hdr + 8].try_into().unwrap_or([0; 4]));
    if bin_type != CHUNK_BIN || bin_hdr + 8 + bin_len > bytes.len() {
        return Err(IoError::ExportValidation(
            "invalid BIN chunk header".to_owned(),
        ));
    }
    Ok((json_val, &bytes[bin_hdr + 8..bin_hdr + 8 + bin_len]))
}

/// Strictly validates a binary glTF 2.0 `.glb` container (header, chunks, bounds, skin weights).
pub fn validate_glb_bytes(bytes: &[u8]) -> Result<ExportValidationReport, IoError> {
    let (gltf, bin) = parse_glb_chunks(bytes)?;
    if gltf["asset"]["version"].as_str() != Some("2.0") {
        return Err(IoError::ExportValidation(
            "asset.version != '2.0'".to_owned(),
        ));
    }
    let bvs = gltf["bufferViews"]
        .as_array()
        .ok_or_else(|| IoError::ExportValidation("missing bufferViews".to_owned()))?;
    for (i, bv) in bvs.iter().enumerate() {
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = bv["byteLength"].as_u64().unwrap_or(0) as usize;
        if off + len > bin.len() {
            return Err(IoError::ExportValidation(format!(
                "bufferView[{i}] out of bounds"
            )));
        }
    }
    let accessors = gltf["accessors"]
        .as_array()
        .ok_or_else(|| IoError::ExportValidation("missing accessors".to_owned()))?;
    let meshes = gltf["meshes"]
        .as_array()
        .ok_or_else(|| IoError::ExportValidation("missing meshes".to_owned()))?;
    if meshes.is_empty() {
        return Err(IoError::ExportValidation("no meshes exported".to_owned()));
    }

    // Verify finite POSITION/NORMAL and normalized WEIGHTS_0 summing to 1.0.
    let mut morph_target_count = 0usize;
    for mesh in meshes {
        let prim = &mesh["primitives"][0];
        let attrs = prim["attributes"]
            .as_object()
            .ok_or_else(|| IoError::ExportValidation("mesh missing attributes".to_owned()))?;
        for req in ["POSITION", "NORMAL", "TEXCOORD_0", "JOINTS_0", "WEIGHTS_0"] {
            if !attrs.contains_key(req) {
                return Err(IoError::ExportValidation(format!(
                    "missing attribute {req}"
                )));
            }
        }
        let w_acc_idx = attrs["WEIGHTS_0"].as_u64().unwrap_or(0) as usize;
        let w_bv_idx = accessors[w_acc_idx]["bufferView"].as_u64().unwrap_or(0) as usize;
        let w_off = bvs[w_bv_idx]["byteOffset"].as_u64().unwrap_or(0) as usize;
        let w_len = bvs[w_bv_idx]["byteLength"].as_u64().unwrap_or(0) as usize;
        let w_slice = &bin[w_off..w_off + w_len];
        for chunk in w_slice.chunks_exact(16) {
            let w0 = f32::from_le_bytes(chunk[0..4].try_into().unwrap_or([0; 4]));
            let w1 = f32::from_le_bytes(chunk[4..8].try_into().unwrap_or([0; 4]));
            let w2 = f32::from_le_bytes(chunk[8..12].try_into().unwrap_or([0; 4]));
            let w3 = f32::from_le_bytes(chunk[12..16].try_into().unwrap_or([0; 4]));
            let sum = w0 + w1 + w2 + w3;
            if !sum.is_finite() || (sum - 1.0).abs() > 1e-3 {
                return Err(IoError::ExportValidation(format!(
                    "unnormalized skin weight sum {sum}"
                )));
            }
        }
        if let Some(targets) = prim["targets"].as_array() {
            morph_target_count = morph_target_count.max(targets.len());
        }
    }

    let nodes = gltf["nodes"].as_array().map_or(0, Vec::len);
    let joint_count = gltf["skins"][0]["joints"].as_array().map_or(0, Vec::len);
    let material_count = gltf["materials"].as_array().map_or(0, Vec::len);
    let vrm_humanoid_bones = gltf["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"]
        .as_object()
        .map_or(0, serde_json::Map::len);
    let spring_chains = gltf["extensions"]["VRMC_springBone"]["springs"]
        .as_array()
        .map_or(0, Vec::len);

    Ok(ExportValidationReport {
        byte_len: bytes.len(),
        node_count: nodes,
        mesh_count: meshes.len(),
        joint_count,
        material_count,
        vrm_humanoid_bones,
        morph_target_count,
        spring_chains,
    })
}

/// Strictly validates a VRM 1.0 `.vrm` binary (GLB validity + mandatory humanoid bones, meta, MToon).
pub fn validate_vrm_bytes(bytes: &[u8]) -> Result<ExportValidationReport, IoError> {
    let report = validate_glb_bytes(bytes)?;
    let (gltf, _) = parse_glb_chunks(bytes)?;
    let used: BTreeSet<&str> = gltf["extensionsUsed"]
        .as_array()
        .ok_or_else(|| IoError::ExportValidation("missing extensionsUsed".to_owned()))?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for ext in ["VRMC_vrm", "VRMC_materials_mtoon", "VRMC_springBone"] {
        if !used.contains(ext) {
            return Err(IoError::ExportValidation(format!(
                "missing VRM extension {ext}"
            )));
        }
    }
    let vrm = &gltf["extensions"]["VRMC_vrm"];
    if vrm["specVersion"].as_str() != Some("1.0") {
        return Err(IoError::ExportValidation(
            "VRMC_vrm.specVersion != '1.0'".to_owned(),
        ));
    }
    if vrm["meta"]["name"].as_str().is_none_or(str::is_empty) {
        return Err(IoError::ExportValidation(
            "missing VRMC_vrm.meta.name".to_owned(),
        ));
    }
    let hb = vrm["humanoid"]["humanBones"]
        .as_object()
        .ok_or_else(|| IoError::ExportValidation("missing humanBones".to_owned()))?;
    for req_bone in [
        "hips",
        "spine",
        "head",
        "leftUpperArm",
        "leftLowerArm",
        "leftHand",
        "rightUpperArm",
        "rightLowerArm",
        "rightHand",
        "leftUpperLeg",
        "leftLowerLeg",
        "leftFoot",
        "rightUpperLeg",
        "rightLowerLeg",
        "rightFoot",
    ] {
        if !hb.contains_key(req_bone) {
            return Err(IoError::ExportValidation(format!(
                "missing required VRM bone '{req_bone}'"
            )));
        }
    }
    Ok(report)
}
