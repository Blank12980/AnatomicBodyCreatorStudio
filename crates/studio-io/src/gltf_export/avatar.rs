//! The studio character as an avatar in VRM 1.0: humanoid bones in the
//! T-pose, MToon materials, expressions, gaze and swinging hair and clothes.
use super::bake::{bake, matcap, Baked, Piece, Stuff};
use super::figure::{armature, check, invalid, push_sparse};
use super::{encode_container, parse_glb_chunks, write_atomic, BinBuilder, IoError, VrmMetadata};
use image::{DynamicImage, ImageFormat};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use studio_anatomy::blender_asset::couture::Atlas;
use studio_anatomy::blender_asset::figure::{Avatar, Figure, Gaze};
use studio_math::Vec3;

const ARRAY_BUFFER: Option<u32> = Some(34962);

/// Counts for the status line, read back from the finished file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarReport {
    pub bones: usize,
    pub springs: usize,
    pub expressions: usize,
    pub triangles: usize,
    pub bytes: usize,
}

pub fn export_avatar_to_path(
    avatar: &Avatar,
    meta: &VrmMetadata,
    path: &Path,
) -> Result<AvatarReport, IoError> {
    let bytes = avatar_bytes(avatar, meta)?;
    let report = report(&bytes)?;
    write_atomic(path, &bytes)?;
    Ok(report)
}

/// Pictures of the file and how they are read.
#[derive(Default)]
struct Pictures {
    images: Vec<Value>,
    textures: Vec<Value>,
}

/// Samplers: smooth with mip levels, and smooth without them for the palette,
/// whose neighbouring blocks have nothing in common.
const SMOOTH: usize = 0;
const PLAIN: usize = 1;

impl Pictures {
    fn add(
        &mut self,
        bin: &mut BinBuilder,
        name: &str,
        picture: impl Into<DynamicImage>,
        sampler: usize,
    ) -> Result<usize, IoError> {
        let mut png = std::io::Cursor::new(Vec::new());
        picture
            .into()
            .write_to(&mut png, ImageFormat::Png)
            .map_err(|e| invalid(format!("cannot encode picture {name}: {e}")))?;
        let view = bin.push_raw(&png.into_inner(), None);
        self.images
            .push(json!({"name": name, "bufferView": view, "mimeType": "image/png"}));
        self.textures
            .push(json!({"name": name, "source": self.images.len() - 1, "sampler": sampler}));
        Ok(self.textures.len() - 1)
    }

    fn atlas(&mut self, bin: &mut BinBuilder, name: &str, atlas: &Atlas) -> Result<usize, IoError> {
        let rgb = atlas.rgba8.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]);
        let picture = image::RgbImage::from_raw(atlas.size, atlas.size, rgb.collect())
            .ok_or_else(|| invalid(format!("picture {name} has a wrong size")))?;
        self.add(bin, name, picture, SMOOTH)
    }
}

/// How a material takes the light, in the terms of MToon.
struct Toon {
    /// Multiplier of the colour in the shade.
    shade: [f32; 3],
    /// 1 has a hard edge between light and shade.
    toony: f32,
    /// Positive values widen the light.
    shift: f32,
    /// Width in millimetres and colour of the outline.
    line: Option<(f32, [f32; 3])>,
}

impl Toon {
    const FLAT: Self = Self {
        shade: [1.0; 3],
        toony: 0.9,
        shift: 0.0,
        line: None,
    };

    fn of(stuff: Stuff) -> Self {
        const CLOTH: [f32; 3] = [0.016, 0.009, 0.013];
        match stuff {
            Stuff::Skin => Self {
                shade: [0.80, 0.60, 0.58],
                toony: 0.62,
                shift: -0.06,
                line: Some((0.55, [0.235, 0.062, 0.052])),
            },
            Stuff::Fold => Self {
                line: None,
                ..Self::of(Stuff::Skin)
            },
            Stuff::Hair => Self {
                shade: [0.67, 0.61, 0.69],
                toony: 0.80,
                shift: -0.05,
                line: Some((0.70, [0.036, 0.014, 0.020])),
            },
            Stuff::Cloth => Self {
                shade: [0.62, 0.56, 0.68],
                toony: 0.80,
                shift: -0.05,
                line: Some((0.75, CLOTH)),
            },
            Stuff::Lining => Self {
                shade: [0.80, 0.77, 0.84],
                toony: 0.80,
                shift: -0.55,
                line: None,
            },
            // Clothes in one colour, leather, metal, gems and lacquer.
            Stuff::Dyed(kind) => Self {
                shade: if kind == 2 {
                    [0.46, 0.42, 0.46]
                } else {
                    [0.55, 0.50, 0.62]
                },
                toony: if kind == 0 { 0.75 } else { 0.85 },
                shift: -0.05,
                line: Some((0.55, CLOTH)),
            },
            Stuff::Eye(_) => Self {
                shade: [0.84, 0.78, 0.86],
                shift: 0.35,
                ..Self::FLAT
            },
            Stuff::Veil | Stuff::Ink => Self::FLAT,
        }
    }
}

/// Textures of one material.
#[derive(Clone, Copy, Default)]
struct Coat {
    color: Option<usize>,
    /// Reflection and the picture that says where it is seen.
    matcap: Option<usize>,
    mask: Option<usize>,
}

fn name_of(stuff: Stuff) -> &'static str {
    match stuff {
        Stuff::Skin => "Skin",
        Stuff::Fold => "Skin.Folds",
        Stuff::Cloth => "Cloth",
        Stuff::Lining => "Lining",
        Stuff::Hair => "Hair",
        Stuff::Eye(0) => "Eye.L",
        Stuff::Eye(_) => "Eye.R",
        Stuff::Veil => "Eye shade",
        Stuff::Ink => "Ink",
        Stuff::Dyed(0) => "Pigment",
        Stuff::Dyed(1) => "Leather",
        Stuff::Dyed(2) => "Metal",
        Stuff::Dyed(3) => "Gem",
        Stuff::Dyed(_) => "Lacquer",
    }
}

fn material(stuff: Stuff, coat: Coat) -> Value {
    let toon = Toon::of(stuff);
    let picture = |index: usize| json!({ "index": index });
    let mut pbr = json!({"metallicFactor": 0.0, "roughnessFactor": 0.9});
    let mut mtoon = json!({
        "specVersion": "1.0",
        "shadeColorFactor": toon.shade,
        "shadingToonyFactor": toon.toony,
        "shadingShiftFactor": toon.shift,
        "giEqualizationFactor": 0.9,
        "outlineWidthMode": "none",
    });
    // Linings keep the picture of the cloth and lose its light.
    let base = if stuff == Stuff::Lining {
        [0.70, 0.66, 0.74, 1.0]
    } else {
        [1.0; 4]
    };
    pbr["baseColorFactor"] = json!(base);
    if let Some(color) = coat.color {
        pbr["baseColorTexture"] = picture(color);
        mtoon["shadeMultiplyTexture"] = picture(color);
    }
    if stuff == Stuff::Lining {
        let shade = [0, 1, 2].map(|k| toon.shade[k] * base[k]);
        mtoon["shadeColorFactor"] = json!(shade);
    }
    if let Some(matcap) = coat.matcap {
        mtoon["matcapTexture"] = picture(matcap);
        mtoon["matcapFactor"] = json!([1.0, 1.0, 1.0]);
    }
    if let Some(mask) = coat.mask {
        mtoon["rimMultiplyTexture"] = picture(mask);
    }
    if let Some((width, color)) = toon.line {
        mtoon["outlineWidthMode"] = json!("worldCoordinates");
        mtoon["outlineWidthFactor"] = json!(width * 0.001);
        mtoon["outlineColorFactor"] = json!(color);
        mtoon["outlineLightingMixFactor"] = json!(1.0);
    }
    let solid = matches!(stuff, Stuff::Skin | Stuff::Fold);
    let mut out = json!({
        "name": name_of(stuff),
        "doubleSided": !solid,
        "pbrMetallicRoughness": pbr,
        "extensions": {"VRMC_materials_mtoon": mtoon},
    });
    if stuff == Stuff::Veil {
        out["alphaMode"] = json!("BLEND");
    }
    out
}

/// A mesh of the file: its node and the morph targets that it has.
struct Placed {
    node: usize,
    morphs: Vec<&'static str>,
}

fn push_piece(bin: &mut BinBuilder, figure: &Figure, piece: &Piece, material: usize) -> Value {
    let m = &figure.meshes[piece.source];
    let from = || piece.points.iter().map(|(i, _)| *i as usize);
    let positions: Vec<_> = from().map(|i| m.vertices[i].pos).collect();
    let normals: Vec<_> = from()
        .map(|i| m.vertices[i].normal.normalize_or(Vec3::Y))
        .collect();
    let places: Vec<_> = piece.points.iter().map(|(_, uv)| uv.to_array()).collect();
    let joints: Vec<_> = from().map(|i| m.joints[i]).collect();
    let weights: Vec<_> = from().map(|i| m.weights[i]).collect();
    let mut primitive = json!({
        "attributes": {
            "POSITION": bin.push_vec3(&positions, true, ARRAY_BUFFER),
            "NORMAL": bin.push_vec3(&normals, false, ARRAY_BUFFER),
            "TEXCOORD_0": bin.push_vec2(&places),
            "JOINTS_0": bin.push_joints_u16(&joints),
            "WEIGHTS_0": bin.push_weights_f32(&weights),
        },
        "indices": bin.push_indices_u32(&piece.indices),
        "material": material,
    });
    let mut mesh = json!({"name": m.name});
    if !m.morphs.is_empty() {
        let targets: Vec<_> = m
            .morphs
            .iter()
            .map(|morph| {
                // One vertex can appear in several blocks of the palette.
                let moved: Vec<_> = (0u32..)
                    .zip(from())
                    .filter_map(|(new, old)| {
                        let at = morph.deltas.binary_search_by_key(&(old as u32), |d| d.0);
                        at.ok().map(|k| (new, morph.deltas[k].1))
                    })
                    .collect();
                // An accessor cannot be empty.
                let moved = if moved.is_empty() {
                    vec![(0, Vec3::ZERO)]
                } else {
                    moved
                };
                json!({"POSITION": push_sparse(bin, piece.points.len(), &moved)})
            })
            .collect();
        let names: Vec<_> = m.morphs.iter().map(|t| t.name).collect();
        primitive["targets"] = json!(targets);
        mesh["weights"] = json!(vec![0.0; names.len()]);
        mesh["extras"] = json!({"targetNames": names});
    }
    mesh["primitives"] = json!([primitive]);
    mesh
}

/// What an expression does with others that are active.
fn overrides(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        // The lids are already half closed.
        "relaxed" | "happy" => &[("overrideBlink", "blend")],
        "surprised" => &[("overrideMouth", "blend")],
        _ => &[],
    }
}

/// Presets of the face, with the four looks of eyes that are pictures.
fn expressions(placed: &[Placed], gaze: Gaze, eyes: &[usize]) -> Value {
    let mut presets: BTreeMap<&str, Value> = BTreeMap::new();
    for mesh in placed {
        for (index, name) in mesh.morphs.iter().enumerate() {
            let entry = presets
                .entry(name)
                .or_insert_with(|| json!({"morphTargetBinds": []}));
            if let Some(binds) = entry["morphTargetBinds"].as_array_mut() {
                binds.push(json!({"node": mesh.node, "index": index, "weight": 1.0}));
            }
            for (key, value) in overrides(name) {
                entry[*key] = json!(value);
            }
        }
    }
    if let Gaze::Picture { left, up } = gaze {
        for (name, shift) in [
            ("lookLeft", left),
            ("lookRight", -left),
            ("lookUp", up),
            ("lookDown", -up),
        ] {
            let binds: Vec<_> = eyes
                .iter()
                .map(|m| json!({"material": m, "scale": [1.0, 1.0], "offset": shift.to_array()}))
                .collect();
            presets.insert(name, json!({"textureTransformBinds": binds}));
        }
    }
    json!({"preset": presets})
}

fn look_at(avatar: &Avatar) -> Value {
    // Degrees of the look that bring the eyes to their farthest place, and
    // the turn of the eyes or the weight of the expression there.
    let (kind, aside, up) = match avatar.gaze {
        Gaze::Picture { .. } => ("expression", [50.0, 1.0], [35.0, 1.0]),
        Gaze::Joints => ("bone", [70.0, 14.0], [50.0, 10.0]),
    };
    let range = |[most, scale]: [f32; 2]| json!({"inputMaxValue": most, "outputScale": scale});
    json!({
        "type": kind,
        "offsetFromHeadBone": avatar.eyes.to_array(),
        "rangeMapHorizontalInner": range(aside),
        "rangeMapHorizontalOuter": range(aside),
        "rangeMapVerticalDown": range(up),
        "rangeMapVerticalUp": range(up),
    })
}

/// Colliders and springs. Each chain names the colliders that hold it, so
/// every collider is a group of its own.
fn spring_bone(avatar: &Avatar) -> Value {
    let colliders: Vec<_> = avatar
        .colliders
        .iter()
        .map(|c| {
            let [offset, tail] = c.ends.map(|p| p.to_array());
            let shape = if offset == tail {
                json!({"sphere": {"offset": offset, "radius": c.radius}})
            } else {
                json!({"capsule": {"offset": offset, "tail": tail, "radius": c.radius}})
            };
            json!({"node": c.joint, "shape": shape})
        })
        .collect();
    let groups: Vec<_> = (0..)
        .zip(&avatar.colliders)
        .map(|(i, c): (usize, _)| json!({"name": c.name, "colliders": [i]}))
        .collect();
    let springs: Vec<_> = avatar
        .springs
        .iter()
        .map(|spring| {
            let joints: Vec<_> = spring
                .links
                .iter()
                .map(|link| {
                    json!({
                        "node": link.joint,
                        "hitRadius": link.radius,
                        "stiffness": link.stiffness,
                        "gravityPower": link.gravity,
                        "gravityDir": [0.0, -1.0, 0.0],
                        "dragForce": link.drag,
                    })
                })
                .collect();
            json!({"name": spring.name, "joints": joints, "colliderGroups": spring.colliders})
        })
        .collect();
    let mut out = json!({"specVersion": "1.0"});
    // Empty lists are not allowed.
    for (key, list) in [
        ("colliders", colliders),
        ("colliderGroups", groups),
        ("springs", springs),
    ] {
        if !list.is_empty() {
            out[key] = json!(list);
        }
    }
    out
}

fn meta(meta: &VrmMetadata) -> Value {
    json!({
        "name": meta.name,
        "version": meta.version,
        "authors": [meta.author],
        "licenseUrl": meta.license_url,
        "avatarPermission": "onlyAuthor",
        "allowExcessivelyViolentUsage": false,
        "allowExcessivelySexualUsage": false,
        "commercialUsage": "personalNonProfit",
        "allowPoliticalOrReligiousUsage": false,
        "allowAntisocialOrHateUsage": false,
        "creditNotation": "required",
        "allowRedistribution": false,
        "modification": "prohibited",
    })
}

/// Textures of every kind of material that the model uses.
fn coats(
    bin: &mut BinBuilder,
    pictures: &mut Pictures,
    baked: Baked,
    figure: &Figure,
) -> Result<(Vec<Piece>, BTreeMap<Stuff, Coat>), IoError> {
    let mut coats: BTreeMap<Stuff, Coat> = BTreeMap::new();
    for piece in &baked.pieces {
        coats.entry(piece.stuff).or_default();
    }
    let has = |coats: &BTreeMap<Stuff, Coat>, f: fn(&Stuff) -> bool| coats.keys().any(f);
    let metal = if baked.cloth.is_some() || coats.contains_key(&Stuff::Dyed(2)) {
        Some(pictures.add(bin, "Metal light", matcap(true), SMOOTH)?)
    } else {
        None
    };
    let gloss = if has(&coats, |s| matches!(s, Stuff::Dyed(1 | 3 | 4))) {
        Some(pictures.add(bin, "Gloss", matcap(false), SMOOTH)?)
    } else {
        None
    };
    let skin = baked.skin.map(|p| pictures.add(bin, "Skin", p, SMOOTH));
    let skin = skin.transpose()?;
    let hair = baked.hair.map(|p| pictures.add(bin, "Hair", p, SMOOTH));
    let hair = hair.transpose()?;
    let palette = baked
        .palette
        .map(|p| pictures.add(bin, "Palette", p, PLAIN));
    let palette = palette.transpose()?;
    let cloth = match baked.cloth {
        Some(cloth) => Some((
            pictures.add(bin, "Cloth", cloth.color, SMOOTH)?,
            pictures.add(bin, "Cloth shine", cloth.shine, SMOOTH)?,
        )),
        None => None,
    };
    let eyes = match &figure.eyes {
        Some([left, right]) => {
            let first = pictures.atlas(bin, "Eye.L", left)?;
            let second = if left == right {
                first
            } else {
                pictures.atlas(bin, "Eye.R", right)?
            };
            [Some(first), Some(second)]
        }
        None => [None, None],
    };
    for (stuff, coat) in &mut coats {
        *coat = match stuff {
            Stuff::Skin | Stuff::Fold => Coat {
                color: skin,
                ..Coat::default()
            },
            Stuff::Hair => Coat {
                color: hair,
                ..Coat::default()
            },
            Stuff::Cloth => Coat {
                color: cloth.map(|c| c.0),
                matcap: metal,
                mask: cloth.map(|c| c.1),
            },
            Stuff::Lining => Coat {
                color: cloth.map(|c| c.0),
                ..Coat::default()
            },
            Stuff::Eye(side) => Coat {
                color: eyes[usize::from(*side).min(1)],
                ..Coat::default()
            },
            Stuff::Dyed(2) => Coat {
                color: palette,
                matcap: metal,
                mask: palette,
            },
            Stuff::Dyed(1 | 3 | 4) => Coat {
                color: palette,
                matcap: gloss,
                mask: None,
            },
            Stuff::Veil | Stuff::Ink | Stuff::Dyed(_) => Coat {
                color: palette,
                ..Coat::default()
            },
        };
    }
    Ok((baked.pieces, coats))
}

pub(super) fn avatar_bytes(avatar: &Avatar, about: &VrmMetadata) -> Result<Vec<u8>, IoError> {
    let figure = &avatar.figure;
    check(figure)?;
    check_rig(avatar)?;
    let mut bin = BinBuilder::new();
    let (mut nodes, mut roots, skin) = armature(&mut bin, &figure.joints);
    for roll in &avatar.rolls {
        nodes[roll.joint]["extensions"]["VRMC_node_constraint"] = json!({
            "specVersion": "1.0",
            "constraint": {"roll": {
                "source": roll.source, "rollAxis": "X", "weight": roll.share,
            }},
        });
    }
    let mut pictures = Pictures::default();
    let (pieces, coats) = coats(&mut bin, &mut pictures, bake(figure), figure)?;
    let kinds: Vec<_> = coats.keys().copied().collect();
    let number = |stuff: Stuff| kinds.iter().position(|k| *k == stuff);

    let mut meshes = Vec::new();
    let mut placed = Vec::new();
    for piece in &pieces {
        let m = &figure.meshes[piece.source];
        let node = nodes.len();
        roots.push(node);
        nodes.push(json!({"name": m.name, "mesh": meshes.len(), "skin": 0}));
        let material = number(piece.stuff).unwrap_or_default();
        meshes.push(push_piece(&mut bin, figure, piece, material));
        placed.push(Placed {
            node,
            morphs: m.morphs.iter().map(|m| m.name).collect(),
        });
    }
    let eyes = [Stuff::Eye(0), Stuff::Eye(1)];
    let eyes: Vec<_> = eyes.into_iter().filter_map(number).collect();
    let bones: Map<String, Value> = avatar
        .bones
        .iter()
        .map(|(name, joint)| (name.clone(), json!({"node": joint})))
        .collect();
    let sight: Vec<_> = placed
        .iter()
        .map(|p| json!({"node": p.node, "type": "auto"}))
        .collect();
    let materials: Vec<_> = coats.into_iter().map(|(s, c)| material(s, c)).collect();
    bin.align4();
    let gltf = json!({
        "asset": {"version": "2.0", "generator": "AnatomicBodyCreatorStudio"},
        "scene": 0,
        "scenes": [{"name": "Avatar", "nodes": roots}],
        "nodes": nodes,
        "skins": [skin],
        "meshes": meshes,
        "materials": materials,
        "samplers": [
            {"magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071},
            {"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071},
        ],
        "textures": pictures.textures,
        "images": pictures.images,
        "buffers": [{"byteLength": bin.bytes.len()}],
        "bufferViews": bin.buffer_views,
        "accessors": bin.accessors,
        "extensionsUsed": [
            "VRMC_vrm", "VRMC_materials_mtoon", "VRMC_springBone", "VRMC_node_constraint",
        ],
        "extensions": {
            "VRMC_vrm": {
                "specVersion": "1.0",
                "meta": meta(about),
                "humanoid": {"humanBones": bones},
                "firstPerson": {"meshAnnotations": sight},
                "lookAt": look_at(avatar),
                "expressions": expressions(&placed, avatar.gaze, &eyes),
            },
            "VRMC_springBone": spring_bone(avatar),
        },
    });
    encode_container(&gltf, bin)
}

/// Everything beside the surfaces must point at joints that exist, and no
/// joint may swing in two chains.
fn check_rig(avatar: &Avatar) -> Result<(), IoError> {
    let count = avatar.figure.joints.len();
    let mut swings = vec![false; count];
    for link in avatar.springs.iter().flat_map(|s| &s.links) {
        let taken = swings.get_mut(link.joint);
        if taken.is_none_or(|taken| std::mem::replace(taken, true)) {
            return Err(invalid(format!("joint {} swings twice", link.joint)));
        }
    }
    let joints = avatar.bones.iter().map(|b| b.1);
    let joints = joints
        .chain(avatar.rolls.iter().flat_map(|r| [r.joint, r.source]))
        .chain(avatar.colliders.iter().map(|c| c.joint));
    let held = avatar.springs.iter().flat_map(|s| &s.colliders);
    let sound = { joints }.all(|j| j < count)
        && { held }.all(|&c| c < avatar.colliders.len())
        && avatar
            .colliders
            .iter()
            .all(|c| c.radius > 0.0 && c.ends.iter().all(|p| p.is_finite()));
    if sound {
        Ok(())
    } else {
        Err(invalid("rig of the avatar points at missing joints"))
    }
}

fn report(bytes: &[u8]) -> Result<AvatarReport, IoError> {
    super::validate_vrm_bytes(bytes)?;
    let (doc, _) = parse_glb_chunks(bytes)?;
    let count = |v: &Value| match v {
        Value::Array(list) => list.len(),
        Value::Object(map) => map.len(),
        _ => 0,
    };
    let vrm = &doc["extensions"]["VRMC_vrm"];
    let meshes = doc["meshes"].as_array().map_or(&[][..], Vec::as_slice);
    let corners: u64 = meshes
        .iter()
        .filter_map(|m| m["primitives"][0]["indices"].as_u64())
        .filter_map(|i| doc["accessors"][i as usize]["count"].as_u64())
        .sum();
    Ok(AvatarReport {
        bones: count(&vrm["humanoid"]["humanBones"]),
        springs: count(&doc["extensions"]["VRMC_springBone"]["springs"]),
        expressions: count(&vrm["expressions"]["preset"]),
        triangles: corners as usize / 3,
        bytes: bytes.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use studio_anatomy::blender_asset::couture::Scheme;
    use studio_anatomy::{CausalDeformParams, SculptedCharacterAsset};
    use studio_schema::MeshDetailLevel;

    fn avatar(p: &CausalDeformParams) -> Avatar {
        let asset = SculptedCharacterAsset::load_from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/characters/female_canon.abcs"),
        )
        .unwrap();
        Avatar::build(&asset, p, MeshDetailLevel::Draft)
    }

    fn list(v: &Value) -> &[Value] {
        v.as_array().map_or(&[], Vec::as_slice)
    }

    fn index(v: &Value) -> usize {
        v.as_u64().unwrap_or_else(|| panic!("{v} is no index")) as usize
    }

    fn numbers(v: &Value) -> Vec<f64> {
        list(v).iter().filter_map(Value::as_f64).collect()
    }

    /// Everything that names a texture inside a material.
    fn pictures(v: &Value, out: &mut Vec<usize>) {
        if let Value::Object(map) = v {
            for (key, inner) in map {
                if key.ends_with("Texture") {
                    out.push(index(&inner["index"]));
                }
                pictures(inner, out);
            }
        }
    }

    #[test]
    fn an_avatar_is_a_complete_model_in_vrm() {
        let model = avatar(&CausalDeformParams::illustrated(Scheme::Peony));
        let about = VrmMetadata {
            name: "Test".to_owned(),
            ..Default::default()
        };
        let path = std::env::temp_dir().join(format!("abcs_avatar_{}.vrm", std::process::id()));
        let report = export_avatar_to_path(&model, &about, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(report.bytes, bytes.len());
        assert_eq!((report.bones, report.expressions), (52, 17));
        assert_eq!(report.springs, model.springs.len());

        let (doc, bin) = parse_glb_chunks(&bytes).unwrap();
        let accessors = list(&doc["accessors"]);
        for view in list(&doc["bufferViews"]) {
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            assert!(start + index(&view["byteLength"]) <= bin.len());
        }
        let nodes = list(&doc["nodes"]);
        let materials = list(&doc["materials"]);
        let textures = list(&doc["textures"]);

        // MToon does not read vertex colours, so none are written.
        for mesh in list(&doc["meshes"]) {
            let part = &mesh["primitives"][0];
            assert!(index(&part["material"]) < materials.len());
            let names: Vec<_> = part["attributes"].as_object().unwrap().keys().collect();
            let wanted = ["JOINTS_0", "NORMAL", "POSITION", "TEXCOORD_0", "WEIGHTS_0"];
            assert_eq!(names, wanted, "{}", mesh["name"]);
            let counts: BTreeSet<_> = wanted
                .iter()
                .map(|name| index(&accessors[index(&part["attributes"][name])]["count"]))
                .collect();
            assert_eq!(counts.len(), 1, "{}", mesh["name"]);
            let targets = list(&part["targets"]);
            assert_eq!(targets.len(), list(&mesh["extras"]["targetNames"]).len());
            for target in targets {
                assert_eq!(target.as_object().unwrap().len(), 1);
                let size = index(&accessors[index(&target["POSITION"])]["count"]);
                assert!(counts.contains(&size));
            }
        }
        for m in materials {
            let toon = &m["extensions"]["VRMC_materials_mtoon"];
            assert_eq!(toon["specVersion"], "1.0", "{}", m["name"]);
            let mut used = Vec::new();
            pictures(m, &mut used);
            assert!(!used.is_empty() && used.iter().all(|&t| t < textures.len()));
            let clear = m["name"] == "Eye shade";
            assert_eq!(m["alphaMode"] == "BLEND", clear, "{}", m["name"]);
            // Lines are drawn only around bodies.
            let lined = toon["outlineWidthMode"] != "none";
            let name = m["name"].as_str().unwrap();
            assert_eq!(
                lined,
                !["Eye", "Ink", "Lining", "Skin.Folds"]
                    .iter()
                    .any(|n| name.starts_with(n)),
                "{name}"
            );
        }

        let vrm = &doc["extensions"]["VRMC_vrm"];
        assert_eq!(vrm["specVersion"], "1.0");
        assert_eq!(vrm["meta"]["name"], "Test");
        assert_eq!(vrm["meta"]["creditNotation"], "required");
        let bones = vrm["humanoid"]["humanBones"].as_object().unwrap();
        let used: BTreeSet<_> = bones.values().map(|b| index(&b["node"])).collect();
        assert_eq!(used.len(), bones.len(), "two bones share a joint");

        let faces = vrm["expressions"]["preset"].as_object().unwrap();
        for (name, face) in faces {
            for bind in list(&face["morphTargetBinds"]) {
                let mesh = &doc["meshes"][index(&nodes[index(&bind["node"])]["mesh"])];
                let target = &list(&mesh["extras"]["targetNames"])[index(&bind["index"])];
                assert_eq!(target, name);
            }
            let looks = name.starts_with("look");
            assert_eq!(
                list(&face["textureTransformBinds"]).len(),
                2 * usize::from(looks)
            );
            assert_eq!(face["morphTargetBinds"].is_null(), looks);
            for bind in list(&face["textureTransformBinds"]) {
                let eye = materials[index(&bind["material"])]["name"]
                    .as_str()
                    .unwrap();
                assert!(eye.starts_with("Eye.") && bind["scale"] == json!([1.0, 1.0]));
            }
        }
        let shift = |name: &str| numbers(&faces[name]["textureTransformBinds"][0]["offset"]);
        for (one, other) in [("lookLeft", "lookRight"), ("lookUp", "lookDown")] {
            let (one, other) = (shift(one), shift(other));
            assert!(one.iter().zip(&other).all(|(a, b)| (a + b).abs() < 1e-6));
            assert!(one.iter().any(|a| a.abs() > 0.01));
        }
        assert_eq!(vrm["lookAt"]["type"], "expression");

        let swing = &doc["extensions"]["VRMC_springBone"];
        let (colliders, groups) = (list(&swing["colliders"]), list(&swing["colliderGroups"]));
        assert_eq!(
            (colliders.len(), groups.len()),
            (model.colliders.len(), colliders.len())
        );
        for (spring, own) in list(&swing["springs"]).iter().zip(&model.springs) {
            let joints: Vec<_> = list(&spring["joints"])
                .iter()
                .map(|j| index(&j["node"]))
                .collect();
            assert_eq!(
                joints,
                own.links.iter().map(|l| l.joint).collect::<Vec<_>>()
            );
            for pair in joints.windows(2) {
                let children = numbers(&nodes[pair[0]]["children"]);
                assert!(children.contains(&(pair[1] as f64)));
            }
            assert!(list(&spring["colliderGroups"])
                .iter()
                .all(|g| index(g) < groups.len()));
        }
        let rolls: Vec<_> = nodes
            .iter()
            .filter(|n| n["extensions"]["VRMC_node_constraint"].is_object())
            .collect();
        assert_eq!(rolls.len(), 2);
        assert!(rolls
            .iter()
            .all(|n| n["name"].as_str().unwrap().starts_with("ForearmTwist")));
    }

    #[test]
    fn modelled_eyes_turn_on_their_bones() {
        let mut p = CausalDeformParams::astra();
        p.hair_style = 0;
        p.toggle_drawing(true);
        let bytes = avatar_bytes(&avatar(&p), &VrmMetadata::default()).unwrap();
        let (doc, _) = parse_glb_chunks(&bytes).unwrap();
        let vrm = &doc["extensions"]["VRMC_vrm"];
        assert_eq!(vrm["lookAt"]["type"], "bone");
        let bones = &vrm["humanoid"]["humanBones"];
        assert!(bones["leftEye"].is_object() && bones["rightEye"].is_object());
        let faces = vrm["expressions"]["preset"].as_object().unwrap();
        assert!(faces.keys().all(|name| !name.starts_with("look")) && faces.len() == 13);
    }

    #[test]
    fn broken_avatars_are_rejected_before_a_file_appears() {
        let mut p = CausalDeformParams::default();
        p.choose_closet(studio_anatomy::blender_asset::couture::closet::Outfit::Cozy);
        let good = avatar(&p);
        assert!(avatar_bytes(&good, &VrmMetadata::default()).is_ok());
        let edits: [fn(&mut Avatar); 8] = [
            |a| a.bones.retain(|(name, _)| name != "hips"),
            |a| a.bones[0].1 = usize::MAX,
            |a| a.rolls[0].source = usize::MAX,
            |a| a.colliders[0].radius = f32::NAN,
            |a| a.colliders[0].ends[1].x = f32::INFINITY,
            |a| a.springs[0].colliders.push(usize::MAX),
            |a| a.springs[1].links[0].joint = a.springs[0].links[0].joint,
            |a| a.figure.meshes[0].vertices[0].pos.y = f32::NAN,
        ];
        let path = std::env::temp_dir().join(format!("abcs_bad_{}.vrm", std::process::id()));
        for (i, edit) in edits.iter().enumerate() {
            let mut bad = good.clone();
            edit(&mut bad);
            let result = export_avatar_to_path(&bad, &VrmMetadata::default(), &path);
            assert!(result.is_err(), "edit {i}");
            assert!(!path.exists(), "edit {i}");
        }
    }
}
