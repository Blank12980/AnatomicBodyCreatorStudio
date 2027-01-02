//! The studio character as a game-ready GLB: one skeleton with loose hair and
//! coat chains, embedded textures and facial morph targets.
use super::{encode_container, parse_glb_chunks, write_atomic, BinBuilder, IoError};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use studio_anatomy::blender_asset::couture::Atlas;
use studio_anatomy::blender_asset::figure::{Figure, FigureMesh, Finish, Joint};
use studio_math::{Mat4, Vec3};

const ARRAY_BUFFER: Option<u32> = Some(34962);

/// Counts for the status line, read back from the finished file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FigureReport {
    pub joints: usize,
    pub triangles: usize,
    pub textures: usize,
    pub morphs: usize,
    pub bytes: usize,
}

pub fn export_figure_to_path(figure: &Figure, path: &Path) -> Result<FigureReport, IoError> {
    let bytes = figure_bytes(figure)?;
    let report = report(&bytes)?;
    write_atomic(path, &bytes)?;
    Ok(report)
}

pub(super) fn invalid(message: impl Into<String>) -> IoError {
    IoError::ExportValidation(message.into())
}

pub(super) fn check(figure: &Figure) -> Result<(), IoError> {
    let joints = figure.joints.len();
    let tree = |(i, j): (usize, &Joint)| j.head.is_finite() && j.parent.is_none_or(|p| p < i);
    if joints == 0 || !figure.joints.iter().enumerate().all(tree) {
        return Err(invalid("figure skeleton is not an ordered tree"));
    }
    if figure.meshes.is_empty() {
        return Err(invalid("figure has no surfaces"));
    }
    for m in &figure.meshes {
        let n = m.vertices.len();
        let sound = m.indices.len().is_multiple_of(3)
            && m.indices.iter().all(|&i| (i as usize) < n)
            && m.joints.len() == n
            && m.weights.len() == n
            && m.joints.iter().flatten().all(|&j| usize::from(j) < joints)
            && m.vertices.iter().all(|v| {
                v.pos.is_finite()
                    && v.normal.is_finite()
                    && v.uv.is_finite()
                    && v.color.iter().all(|c| c.is_finite())
            })
            && m.weights
                .iter()
                .all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-3)
            && m.morphs.iter().all(|t| {
                t.deltas.windows(2).all(|w| w[0].0 < w[1].0)
                    && t.deltas
                        .iter()
                        .all(|(i, d)| (*i as usize) < n && d.is_finite())
            });
        if !sound {
            return Err(invalid(format!("invalid figure surface {}", m.name)));
        }
    }
    Ok(())
}

fn png(image: &image::RgbImage) -> Result<Vec<u8>, IoError> {
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| invalid(format!("cannot encode a texture: {e}")))?;
    Ok(out.into_inner())
}

struct Textures {
    images: Vec<Value>,
}

impl Textures {
    fn add(
        &mut self,
        bin: &mut BinBuilder,
        name: &str,
        atlas: &Atlas,
        pixel: impl Fn(&[u8]) -> [u8; 3],
    ) -> Result<usize, IoError> {
        let rgb: Vec<u8> = atlas.rgba8.chunks_exact(4).flat_map(pixel).collect();
        let image = image::RgbImage::from_raw(atlas.size, atlas.size, rgb)
            .ok_or_else(|| invalid(format!("texture {name} has a wrong size")))?;
        let view = bin.push_raw(&png(&image)?, None);
        self.images
            .push(json!({"name": name, "bufferView": view, "mimeType": "image/png"}));
        Ok(self.images.len() - 1)
    }

    /// Two eyes of one colour share their picture.
    fn eyes(
        &mut self,
        bin: &mut BinBuilder,
        [left, right]: &[Atlas; 2],
    ) -> Result<[usize; 2], IoError> {
        let mut add = |name, eye| self.add(bin, name, eye, |p| [p[0], p[1], p[2]]);
        let first = add("Eye.L", left)?;
        let second = if left == right {
            first
        } else {
            add("Eye.R", right)?
        };
        Ok([first, second])
    }
}

/// Positions of a morph target. Only moved vertices are stored.
pub(super) fn push_sparse(bin: &mut BinBuilder, count: usize, deltas: &[(u32, Vec3)]) -> usize {
    let ids: Vec<u8> = deltas.iter().flat_map(|(i, _)| i.to_le_bytes()).collect();
    let values: Vec<u8> = deltas
        .iter()
        .flat_map(|(_, d)| d.to_array())
        .flat_map(f32::to_le_bytes)
        .collect();
    let ids = bin.push_raw(&ids, None);
    let values = bin.push_raw(&values, None);
    // Untouched vertices are zero and belong to the bounds.
    let (lo, hi) = deltas
        .iter()
        .fold((Vec3::ZERO, Vec3::ZERO), |(lo, hi), (_, d)| {
            (lo.min(*d), hi.max(*d))
        });
    bin.accessors.push(json!({
        "componentType": 5126, "count": count, "type": "VEC3",
        "min": lo.to_array(), "max": hi.to_array(),
        "sparse": {
            "count": deltas.len(),
            "indices": {"bufferView": ids, "componentType": 5125},
            "values": {"bufferView": values},
        },
    }));
    bin.accessors.len() - 1
}

fn push_mesh(bin: &mut BinBuilder, m: &FigureMesh, material: usize) -> Value {
    let positions: Vec<_> = m.vertices.iter().map(|v| v.pos).collect();
    let normals: Vec<_> = m
        .vertices
        .iter()
        .map(|v| v.normal.normalize_or(Vec3::Y))
        .collect();
    let uvs: Vec<_> = m.vertices.iter().map(|v| v.uv.to_array()).collect();
    let painted = m.finish == Finish::Painted;
    let colors: Vec<_> = m
        .vertices
        .iter()
        .map(|v| {
            // Permanent shade under collars and brims has no light of its own.
            let shade = if painted {
                0.55 + 0.45 * v.color[3]
            } else {
                1.0
            };
            let [r, g, b, _] = v.color;
            (Vec3::new(r, g, b) * shade).clamp(Vec3::ZERO, Vec3::ONE)
        })
        .collect();
    let colors = if m.finish == Finish::Veil {
        let alpha = m.vertices.iter().map(|v| v.color[3].clamp(0.0, 1.0));
        let colors: Vec<_> = colors.iter().zip(alpha).map(|(c, a)| c.extend(a)).collect();
        bin.push_vec4(&colors)
    } else {
        bin.push_vec3(&colors, false, ARRAY_BUFFER)
    };
    let mut primitive = json!({
        "attributes": {
            "POSITION": bin.push_vec3(&positions, true, ARRAY_BUFFER),
            "NORMAL": bin.push_vec3(&normals, false, ARRAY_BUFFER),
            "TEXCOORD_0": bin.push_vec2(&uvs),
            "COLOR_0": colors,
            "JOINTS_0": bin.push_joints_u16(&m.joints),
            "WEIGHTS_0": bin.push_weights_f32(&m.weights),
        },
        "indices": bin.push_indices_u32(&m.indices),
        "material": material,
    });
    let mut mesh = json!({"name": m.name});
    if !m.morphs.is_empty() {
        let targets: Vec<_> = m
            .morphs
            .iter()
            .map(|t| json!({"POSITION": push_sparse(bin, m.vertices.len(), &t.deltas)}))
            .collect();
        let names: Vec<_> = m.morphs.iter().map(|t| t.name).collect();
        primitive["targets"] = json!(targets);
        mesh["weights"] = json!(vec![0.0; names.len()]);
        mesh["extras"] = json!({"targetNames": names});
    }
    mesh["primitives"] = json!([primitive]);
    mesh
}

/// Index of the finish in the material list.
fn material_index(finish: Finish) -> usize {
    match finish {
        Finish::Skin | Finish::Fold => 0,
        Finish::Painted => 1,
        Finish::Eye(side) => 2 + usize::from(side.min(1)),
        Finish::Veil => 4,
        Finish::Ink => 5,
        Finish::Dyed(k) => 6 + usize::from(k.min(4)),
    }
}

/// Share of the drawing that shows regardless of the light. It keeps cast
/// shadows from cutting through the drawn face under ordinary lights.
const GLOW: f32 = 0.38;

fn materials(
    atlas: Option<[usize; 2]>,
    face: Option<(usize, [f32; 3])>,
    eyes: Option<[usize; 2]>,
) -> Vec<Value> {
    let plain = |name: &str, metallic: f32, roughness: f32| {
        json!({"name": name, "doubleSided": true, "pbrMetallicRoughness":
            {"metallicFactor": metallic, "roughnessFactor": roughness}})
    };
    let unlit = |mut m: Value| {
        m["extensions"] = json!({"KHR_materials_unlit": {}});
        m
    };
    let mut skin = plain("Skin", 0.0, 0.85);
    let mut painted = plain("Painted", 0.0, 0.9);
    let [left, right] = [0, 1].map(|side| {
        let mut eye = plain(["Eye.L", "Eye.R"][side], 0.0, 0.9);
        if let Some(eyes) = eyes {
            eye["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": eyes[side]});
        }
        unlit(eye)
    });
    let mut veil = unlit(plain("Eye shade", 0.0, 0.9));
    veil["alphaMode"] = json!("BLEND");
    let lit = 1.0 - GLOW;
    if let Some((face, tone)) = face {
        skin["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": face});
        skin["pbrMetallicRoughness"]["baseColorFactor"] = json!([lit, lit, lit, 1.0]);
        skin["emissiveTexture"] = json!({"index": face});
        skin["emissiveFactor"] = json!(tone.map(|c| (c * GLOW).clamp(0.0, 1.0)));
    }
    if let Some([color, polish]) = atlas {
        painted["pbrMetallicRoughness"] = json!({
            "baseColorTexture": {"index": color},
            "metallicRoughnessTexture": {"index": polish},
            "baseColorFactor": [lit, lit, lit, 1.0],
        });
        painted["emissiveTexture"] = json!({"index": color});
        painted["emissiveFactor"] = json!([GLOW, GLOW, GLOW]);
    }
    vec![
        skin,
        painted,
        left,
        right,
        veil,
        unlit(plain("Ink", 0.0, 0.9)),
        plain("Pigment", 0.0, 0.72),
        plain("Leather", 0.0, 0.39),
        plain("Metal", 0.74, 0.31),
        plain("Gem", 0.15, 0.18),
        plain("Lacquer", 0.0, 0.24),
    ]
}

/// Mean linear vertex colour of the face.
fn face_tone(figure: &Figure) -> [f32; 3] {
    let skin = figure.meshes.iter().filter(|m| m.finish.is_skin());
    let face = skin.flat_map(|m| &m.vertices).filter(|v| v.face_mask > 0.5);
    let (sum, count) = face.fold(([0.0f32; 3], 0.0f32), |(sum, n), v| {
        ([0, 1, 2].map(|k| sum[k] + v.color[k]), n + 1.0)
    });
    sum.map(|c| c / count.max(1.0))
}

/// Nodes of the joints, the numbers of those without a parent, and the skin.
pub(super) fn armature(bin: &mut BinBuilder, joints: &[Joint]) -> (Vec<Value>, Vec<usize>, Value) {
    let mut nodes: Vec<Value> = joints
        .iter()
        .map(|j| {
            let local = j.head - j.parent.map_or(Vec3::ZERO, |p| joints[p].head);
            let mut node = json!({"name": j.name, "translation": local.to_array()});
            if j.loose {
                node["extras"] = json!({"loose": true});
            }
            node
        })
        .collect();
    let mut roots = Vec::new();
    let mut children = vec![Vec::new(); joints.len()];
    for (i, j) in joints.iter().enumerate() {
        j.parent.map_or(&mut roots, |p| &mut children[p]).push(i);
    }
    for (node, children) in nodes.iter_mut().zip(children) {
        if !children.is_empty() {
            node["children"] = json!(children);
        }
    }
    let inverse: Vec<_> = joints
        .iter()
        .map(|j| Mat4::from_translation(-j.head))
        .collect();
    let mut skin = json!({
        "name": "Armature",
        "inverseBindMatrices": bin.push_mat4_slice(&inverse),
        "joints": (0..joints.len()).collect::<Vec<_>>(),
    });
    if let [root] = roots[..] {
        skin["skeleton"] = json!(root);
    }
    (nodes, roots, skin)
}

pub(super) fn figure_bytes(figure: &Figure) -> Result<Vec<u8>, IoError> {
    check(figure)?;
    let mut bin = BinBuilder::new();
    let (mut nodes, mut roots, skin) = armature(&mut bin, &figure.joints);

    let mut textures = Textures { images: Vec::new() };
    let atlas = figure
        .atlas
        .as_ref()
        .map(|a| {
            // Roughness is stored in green and metalness in blue.
            let polish = |p: &[u8]| {
                let m = u32::from(p[3]);
                [255, (235 - m * 145 / 255) as u8, (m * 140 / 255) as u8]
            };
            Ok::<_, IoError>([
                textures.add(&mut bin, "Atlas", a, |p| [p[0], p[1], p[2]])?,
                textures.add(&mut bin, "Atlas polish", a, polish)?,
            ])
        })
        .transpose()?;
    let face = figure
        .face
        .as_ref()
        .map(|a| {
            let index = textures.add(&mut bin, "Face", a, |p| [p[0], p[1], p[2]])?;
            Ok::<_, IoError>((index, face_tone(figure)))
        })
        .transpose()?;
    let eyes = figure.eyes.as_ref();
    let eyes = eyes.map(|e| textures.eyes(&mut bin, e)).transpose()?;

    let mut used = Vec::new();
    let mut meshes = Vec::new();
    for m in &figure.meshes {
        let id = material_index(m.finish);
        let slot = used.iter().position(|&u| u == id).unwrap_or_else(|| {
            used.push(id);
            used.len() - 1
        });
        roots.push(nodes.len());
        nodes.push(json!({"name": m.name, "mesh": meshes.len(), "skin": 0}));
        meshes.push(push_mesh(&mut bin, m, slot));
    }
    let all = materials(atlas, face, eyes);
    let materials: Vec<_> = used.iter().map(|&i| &all[i]).collect();
    bin.align4();
    let mut gltf = json!({
        "asset": {"version": "2.0", "generator": "AnatomicBodyCreatorStudio"},
        "scene": 0,
        "scenes": [{"name": "Character", "nodes": roots}],
        "nodes": nodes,
        "skins": [skin],
        "meshes": meshes,
        "materials": materials,
        "buffers": [{"byteLength": bin.bytes.len()}],
        "bufferViews": bin.buffer_views,
        "accessors": bin.accessors,
    });
    let unlit = [Finish::Eye(0), Finish::Eye(1), Finish::Veil, Finish::Ink].map(material_index);
    if used.iter().any(|i| unlit.contains(i)) {
        gltf["extensionsUsed"] = json!(["KHR_materials_unlit"]);
    }
    if !textures.images.is_empty() {
        gltf["samplers"] =
            json!([{"magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071}]);
        gltf["textures"] = (0..textures.images.len())
            .map(|i| json!({"sampler": 0, "source": i}))
            .collect();
        gltf["images"] = json!(textures.images);
    }
    encode_container(&gltf, bin)
}

fn report(bytes: &[u8]) -> Result<FigureReport, IoError> {
    let (doc, _) = parse_glb_chunks(bytes)?;
    let list = |v: &Value| v.as_array().map_or(0, Vec::len);
    let meshes = doc["meshes"].as_array().map_or(&[][..], Vec::as_slice);
    let corners: u64 = meshes
        .iter()
        .filter_map(|m| m["primitives"][0]["indices"].as_u64())
        .filter_map(|i| doc["accessors"][i as usize]["count"].as_u64())
        .sum();
    // Each mesh lists only the expressions that move it.
    let expressions: BTreeSet<_> = meshes
        .iter()
        .filter_map(|m| m["extras"]["targetNames"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    Ok(FigureReport {
        joints: list(&doc["skins"][0]["joints"]),
        triangles: corners as usize / 3,
        textures: list(&doc["images"]),
        morphs: expressions.len(),
        bytes: bytes.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_anatomy::blender_asset::couture::Scheme;
    use studio_anatomy::{CausalDeformParams, SculptedCharacterAsset};
    use studio_schema::MeshDetailLevel;

    fn figure(p: &CausalDeformParams) -> Figure {
        let asset = SculptedCharacterAsset::load_from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/characters/female_canon.abcs"),
        )
        .unwrap();
        Figure::build(&asset, p, MeshDetailLevel::Draft)
    }

    fn list(v: &Value) -> &[Value] {
        v.as_array().map_or(&[], Vec::as_slice)
    }

    #[test]
    fn rigged_figure_roundtrips_with_skin_morphs_and_drawing() {
        let model = figure(&CausalDeformParams::illustrated(Scheme::Lotus));
        let path = std::env::temp_dir().join(format!("abcs_figure_{}.glb", std::process::id()));
        let report = export_figure_to_path(&model, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(report.bytes, bytes.len());
        assert_eq!(report.joints, model.joints.len());
        // Atlas, its polish, the face and one picture for both eyes.
        assert_eq!((report.textures, report.morphs), (4, 13));

        let (doc, bin) = parse_glb_chunks(&bytes).unwrap();
        assert_eq!(doc["buffers"][0]["byteLength"], bin.len());
        let accessors = list(&doc["accessors"]);
        let views = list(&doc["bufferViews"]);
        for view in views {
            let end =
                view["byteOffset"].as_u64().unwrap_or(0) + view["byteLength"].as_u64().unwrap();
            assert!(end as usize <= bin.len());
        }
        let count = |i: &Value| accessors[i.as_u64().unwrap() as usize]["count"].as_u64();
        let joints = list(&doc["skins"][0]["joints"]);
        assert_eq!(joints.len(), model.joints.len());
        assert_eq!(
            count(&doc["skins"][0]["inverseBindMatrices"]),
            Some(joints.len() as u64)
        );
        let nodes = list(&doc["nodes"]);
        assert_eq!(nodes.len(), joints.len() + model.meshes.len());
        for (node, mesh) in nodes[joints.len()..].iter().zip(&model.meshes) {
            assert_eq!(node["name"], mesh.name);
            assert_eq!(node["skin"], 0);
            let shape = &doc["meshes"][node["mesh"].as_u64().unwrap() as usize];
            let part = &shape["primitives"][0];
            let vertices = Some(mesh.vertices.len() as u64);
            for name in ["POSITION", "NORMAL", "JOINTS_0", "WEIGHTS_0"] {
                assert_eq!(count(&part["attributes"][name]), vertices, "{name}");
            }
            assert_eq!(count(&part["indices"]), Some(mesh.indices.len() as u64));
            let names = list(&shape["extras"]["targetNames"]);
            assert_eq!(names.len(), mesh.morphs.len());
            assert_eq!(list(&part["targets"]).len(), mesh.morphs.len());
            for (name, morph) in names.iter().zip(&mesh.morphs) {
                assert_eq!(name, morph.name);
            }
        }
        for picture in list(&doc["images"]) {
            assert_eq!(picture["mimeType"], "image/png");
            let view = &views[picture["bufferView"].as_u64().unwrap() as usize];
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            let size = view["byteLength"].as_u64().unwrap() as usize;
            let png = image::load_from_memory(&bin[start..start + size]).unwrap();
            assert_eq!(png.width(), png.height());
        }
        // The drawing keeps part of its own light, and the eyes keep all.
        let material = |name: &str| {
            let mut all = list(&doc["materials"]).iter();
            all.find(|m| m["name"] == name).unwrap()
        };
        for name in ["Skin", "Painted"] {
            let glow = material(name)["emissiveFactor"][1].as_f64().unwrap();
            assert!(glow > 0.05 && glow <= 1.0, "{name} {glow}");
            assert!(material(name)["emissiveTexture"]["index"].is_u64());
        }
        for name in ["Eye.L", "Eye.R", "Eye shade"] {
            assert!(material(name)["extensions"]["KHR_materials_unlit"].is_object());
        }
        assert_eq!(material("Eye shade")["alphaMode"], "BLEND");
        assert_eq!(doc["extensionsUsed"], json!(["KHR_materials_unlit"]));
    }

    #[test]
    fn broken_figures_are_rejected_before_a_file_appears() {
        let good = figure(&CausalDeformParams {
            outfit_style: 1,
            ..CausalDeformParams::default()
        });
        assert!(figure_bytes(&good).is_ok());
        let edits: [fn(&mut Figure); 7] = [
            |f| f.joints.clear(),
            |f| f.joints[1].parent = Some(1),
            |f| f.meshes.clear(),
            |f| f.meshes[0].vertices[0].pos.x = f32::NAN,
            |f| f.meshes[0].weights[0] = [0.0; 4],
            |f| f.meshes[0].joints[0][0] = u16::MAX,
            |f| f.meshes[0].indices[0] = u32::MAX,
        ];
        let path = std::env::temp_dir().join(format!("abcs_broken_{}.glb", std::process::id()));
        for (i, edit) in edits.iter().enumerate() {
            let mut bad = good.clone();
            edit(&mut bad);
            assert!(export_figure_to_path(&bad, &path).is_err(), "edit {i}");
            assert!(!path.exists(), "edit {i}");
        }
    }
}
