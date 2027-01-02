//! A static snapshot of the editor control result, with separate anatomy
//! scenes. The lightweight humanoid/VRM exporters retain their own contract.
use super::{encode_container, write_atomic, BinBuilder, IoError};
use serde_json::json;
use std::path::Path;
use studio_anatomy::{blender_asset::atelier, EvaluatedSculptedCharacter, SubmeshLayer};
use studio_math::Vec3;

pub fn export_assembly_to_path(
    ch: &EvaluatedSculptedCharacter,
    path: &Path,
) -> Result<(), IoError> {
    let bytes = assembly_bytes(ch)?;
    write_atomic(path, &bytes)
}

fn assembly_bytes(ch: &EvaluatedSculptedCharacter) -> Result<Vec<u8>, IoError> {
    let mut bin = BinBuilder::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut groups: [Vec<usize>; 3] = Default::default();
    for sm in &ch.submeshes {
        let verts = &sm.vertices;
        if sm.indices.is_empty() {
            continue;
        }
        if !sm.indices.len().is_multiple_of(3)
            || sm.indices.iter().any(|&i| i as usize >= verts.len())
            || verts.iter().any(|v| {
                !v.pos.is_finite()
                    || !v.normal.is_finite()
                    || !v.uv.is_finite()
                    || v.color.iter().any(|v| !v.is_finite())
            })
        {
            return Err(IoError::ExportValidation(format!(
                "invalid assembly surface {}",
                sm.name
            )));
        }
        let i = match sm.layer {
            SubmeshLayer::L1Skeleton => 0,
            SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => 1,
            _ => 2,
        };
        let part = verts[0].part_id;
        let wearable = atelier::slot(part);
        let (label, joint) = if let Some((slot, joint)) = wearable {
            (slot.to_owned(), joint)
        } else if sm.layer == SubmeshLayer::L3Eyes {
            let joint = if sm.name.contains("Eye.L") {
                "Eye.L"
            } else if sm.name.contains("Eye.R") {
                "Eye.R"
            } else {
                "Head"
            };
            let detail = match sm.material_id {
                9 => "Sclera",
                10 => "Pupil",
                11 => "Limbus",
                12 => "Iris.Inner",
                13 => "Iris.Outer",
                14 => "Glint",
                _ => "Surface",
            };
            (format!("{joint}.{detail}"), joint)
        } else {
            let joint = match sm.layer {
                SubmeshLayer::L3HairShort
                | SubmeshLayer::L3HairBob
                | SubmeshLayer::L3HairLong
                | SubmeshLayer::L3HairSculpted => "Head",
                SubmeshLayer::L3FaceDetail
                    if sm.name.contains("Teeth_Lower") || sm.material_id == 17 =>
                {
                    "Jaw"
                }
                SubmeshLayer::L3FaceDetail => "Head",
                _ => "",
            };
            (sm.name.clone(), joint)
        };
        let pos = bin.push_vec3(
            &verts.iter().map(|v| v.pos).collect::<Vec<_>>(),
            true,
            Some(34962),
        );
        let normal = bin.push_vec3(
            &verts
                .iter()
                .map(|v| v.normal.normalize_or(Vec3::Y))
                .collect::<Vec<_>>(),
            false,
            Some(34962),
        );
        let uv = bin.push_vec2(&verts.iter().map(|v| v.uv.to_array()).collect::<Vec<_>>());
        let color = bin.push_vec3(
            &verts
                .iter()
                .map(|v| Vec3::new(v.color[0], v.color[1], v.color[2]).clamp(Vec3::ZERO, Vec3::ONE))
                .collect::<Vec<_>>(),
            false,
            Some(34962),
        );
        let attributes = json!({"POSITION":pos,"NORMAL":normal,"TEXCOORD_0":uv,"COLOR_0":color});
        let mut splits: [Vec<u32>; 5] = Default::default();
        for tri in sm.indices.chunks_exact(3) {
            let mask = verts[tri[0] as usize].face_mask;
            let category = if wearable.is_some() {
                [0.22, 0.52, 0.8, 0.95].partition_point(|&edge| edge < mask)
            } else {
                0
            };
            splits[category].extend_from_slice(tri);
        }
        let primitives: Vec<_> = splits
            .into_iter()
            .enumerate()
            .filter(|(_, v)| !v.is_empty())
            .map(|(material, idx)| {
                let indices = bin.push_indices_u32(&idx);
                json!({"attributes":attributes,"indices":indices,"material":material})
            })
            .collect();
        let name = format!("L{} · {label}", i + 1);
        let idx = nodes.len();
        groups[i].push(idx);
        nodes.push(
            json!({"name":name,"mesh":idx,"extras":{"abcs_layer":format!("{:?}",sm.layer),
            "abcs_part":part,"abcs_slot":label,"abcs_joint":joint,"abcs_material":sm.material_id}}),
        );
        meshes.push(json!({"name":name,"primitives":primitives}));
    }
    if groups[2].is_empty() {
        return Err(IoError::ExportValidation("missing L3 geometry".into()));
    }
    let mut scenes = Vec::new();
    for i in [2, 0, 1] {
        if !groups[i].is_empty() {
            scenes.push(
                json!({"name":(["L1 Skeleton","L2 Tissues","L3 Appearance"][i]),"nodes":groups[i]}),
            );
        }
    }
    let finishes = [
        ("Pigment", 0., 0.72),
        ("Leather", 0., 0.39),
        ("Metal", 0.74, 0.31),
        ("Gem", 0.15, 0.18),
        ("Lacquer", 0., 0.24),
    ];
    let materials: Vec<_> = finishes
        .into_iter()
        .map(|(name, metallic, roughness)| {
            let pbr = json!({"metallicFactor":metallic,"roughnessFactor":roughness});
            json!({"name":name,"doubleSided":true,"pbrMetallicRoughness":pbr})
        })
        .collect();
    let gltf = json!({"asset":{"version":"2.0","generator":"AnatomicBodyCreatorStudio"},"scene":0,
        "scenes":scenes,"nodes":nodes,"meshes":meshes,"materials":materials,
        "buffers":[{"byteLength":bin.bytes.len()}],"bufferViews":bin.buffer_views,"accessors":bin.accessors});
    encode_container(&gltf, bin)
}
#[cfg(test)]
mod tests {
    use super::*;
    use studio_anatomy::{deform_sculpted_character, CausalDeformParams, SculptedCharacterAsset};
    use studio_schema::MeshDetailLevel;
    #[test]
    fn atelier_export_roundtrips_slots_and_rejects_invalid_meshes() {
        let asset = SculptedCharacterAsset::load_from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/characters/female_canon.abcs"),
        )
        .unwrap();
        let mut p = CausalDeformParams::camellia();
        p.wardrobe.hands[0].second = true;
        // Drawn eyes are pictures on the head.
        let drawn = deform_sculpted_character(&asset, &p, MeshDetailLevel::Draft);
        let (doc, _) = super::super::parse_glb_chunks(&assembly_bytes(&drawn).unwrap()).unwrap();
        let mut nodes = doc["nodes"].as_array().unwrap().iter();
        let eyes = nodes.find(|n| n["extras"]["abcs_slot"] == "Drawn | Eyes:22");
        assert_eq!(eyes.unwrap()["extras"]["abcs_joint"], "Head");
        // Modelled ones have parts that turn on their own bones.
        p.toggle_drawing(true);
        let mut model = deform_sculpted_character(&asset, &p, MeshDetailLevel::Draft);
        let bytes = assembly_bytes(&model).unwrap();
        let (doc, bin) = super::super::parse_glb_chunks(&bytes).unwrap();
        assert_eq!(doc["scenes"].as_array().unwrap().len(), 3);
        assert_eq!(doc["buffers"][0]["byteLength"], bin.len());
        let nodes = doc["nodes"].as_array().unwrap();
        assert_eq!(
            nodes.len(),
            model
                .submeshes
                .iter()
                .filter(|sm| !sm.indices.is_empty())
                .count()
        );
        let slot = |part: &str| {
            nodes
                .iter()
                .find(|n| n["extras"]["abcs_slot"] == part)
                .unwrap()
        };
        assert_eq!(slot("Ring.Index.L")["extras"]["abcs_joint"], "Index_02.L");
        assert_eq!(slot("Nail.Middle.R")["extras"]["abcs_joint"], "Middle_03.R");
        assert_eq!(slot("Eye.L.Pupil")["extras"]["abcs_joint"], "Eye.L");
        assert_eq!(slot("Eye.R.Glint")["extras"]["abcs_joint"], "Eye.R");
        assert_eq!(slot("Hat")["extras"]["abcs_part"], 202);
        assert!(doc["scenes"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|id| nodes[id.as_u64().unwrap() as usize]["name"]
                .as_str()
                .unwrap()
                .starts_with("L3")));
        model.submeshes[0].indices[0] = u32::MAX;
        assert!(matches!(
            assembly_bytes(&model),
            Err(IoError::ExportValidation(_))
        ));
        model.submeshes.clear();
        assert!(assembly_bytes(&model).is_err());
    }
}
