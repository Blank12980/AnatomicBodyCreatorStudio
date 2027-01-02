use std::collections::HashMap;
use std::fs;
use std::path::Path;

use studio_math::{Mat4, Quat, Vec2, Vec3};
use studio_schema::{
    BustPreset, CharacterGender, FaceAnatomyParams, FaceDetailParams, FacialExpressionPreset,
    LimbState, MeshDetailLevel,
};
use thiserror::Error;

use crate::face_sculpt::{
    classify_expression_ink, compute_ear_mask, evaluate_body_face_sculpt, evaluate_ink_face_sculpt,
    evaluate_teeth_tongue_sculpt, extract_face_landmarks_and_uvs, eye_shift, eyeball_shape,
    FaceLandmarks, FaceUvAnchors, InkPartKind,
};
use crate::skin::CausalHashes;
use crate::soft_tissue_types::{SoftLobeOffset, SoftTissueFrameOffsets};

mod astra;
pub mod atelier;
mod bust;
mod canon;
mod complexion;
pub mod couture;
mod fascia;
pub mod figure;
mod guard;
pub mod hair;
mod hand;
mod inner;
pub mod linea;
mod mira;
mod overlap;
mod portrait;
mod profile;
mod reach;
mod repair;
mod shelf;
pub use overlap::Clash;
pub use reach::Reach;
mod skeleton;
use skeleton::{Proportions, Skeleton};
mod speech;
pub use speech::FacePose;
mod stance;
mod stump;
pub use stance::{Footing, StandingLeg};
mod stylize;
pub use stylize::{FaceMotion, PortraitStyle};
mod surface;
mod underwear;

const ABCS_MAGIC: &[u8; 4] = b"ABCS";
const ABCS_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum AssetLoadError {
    #[error("failed to read sculpted asset '{path}': {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("invalid ABCS header or magic bytes")]
    InvalidHeader,
    #[error("unsupported ABCS version {0} (expected {ABCS_VERSION})")]
    UnsupportedVersion(u32),
    #[error("unexpected end of ABCS buffer at offset {0}")]
    Truncated(usize),
    #[error("mesh index outside the vertex buffer of {0}")]
    InvalidIndex(String),
    #[error("invalid UTF-8 string in ABCS asset")]
    InvalidUtf8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum SubmeshLayer {
    L1Skeleton = 0,
    L2Muscle = 1,
    L2Adipose = 2,
    L3Body = 3,
    L3Eyes = 4,
    L3FaceDetail = 5,
    L3HairShort = 6,
    L3HairBob = 7,
    L3HairLong = 8,
    L3OutfitAthletic = 9,
    L3OutfitTunic = 10,
    /// Built by the studio, never stored in a file.
    L3HairSculpted = 11,
}

impl SubmeshLayer {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::L1Skeleton,
            1 => Self::L2Muscle,
            2 => Self::L2Adipose,
            3 => Self::L3Body,
            4 => Self::L3Eyes,
            5 => Self::L3FaceDetail,
            6 => Self::L3HairShort,
            7 => Self::L3HairBob,
            8 => Self::L3HairLong,
            9 => Self::L3OutfitAthletic,
            _ => Self::L3OutfitTunic,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MuscleRegion {
    Other,
    Chest,
    Arm,
    Core,
    Back,
    Glute,
    Leg,
}

impl MuscleRegion {
    fn from_name(name: &str) -> Self {
        let s = name.to_ascii_lowercase();
        if s.contains("pecmajor")
            || s.contains("pector")
            || s.contains("serratus")
            || s.contains("subclav")
        {
            Self::Chest
        } else if (s.contains("biceps") && !s.contains("femor"))
            || s.contains("triceps")
            || s.contains("deltoid")
            || s.contains("brach")
            || s.contains("flexor")
            || s.contains("extensor")
            || s.contains("forearm")
        {
            Self::Arm
        } else if s.contains("rectusab") || s.contains("oblique") || s.contains("transvers") {
            Self::Core
        } else if s.contains("trap")
            || s.contains("latissimus")
            || s.contains("erector")
            || s.contains("rhomb")
            || s.contains("infraspin")
            || s.contains("teres")
        {
            Self::Back
        } else if s.contains("glute") || s.contains("piriform") {
            Self::Glute
        } else if s.contains("femor")
            || s.contains("vastus")
            || s.contains("adductor")
            || s.contains("gracilis")
            || s.contains("sartor")
            || s.contains("semitend")
            || s.contains("gastroc")
            || s.contains("soleus")
            || s.contains("tibial")
            || s.contains("perone")
            || s.contains("achilles")
            || s.contains("tfl")
            || s.contains("itband")
        {
            Self::Leg
        } else {
            Self::Other
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoneRole {
    Other = 0,
    Hips = 1,
    Spine = 2,
    UpperSpine = 3,
    Chest = 4,
    UpperChest = 5,
    Neck = 6,
    Head = 7,
    Jaw = 8,
    EyeL = 9,
    EyeR = 10,
    ClavicleL = 11,
    ClavicleR = 12,
    UpperArmL = 13,
    UpperArmR = 14,
    LowerArmL = 15,
    LowerArmR = 16,
    HandL = 17,
    HandR = 18,
    UpperLegL = 19,
    UpperLegR = 20,
    LowerLegL = 21,
    LowerLegR = 22,
    FootL = 23,
    FootR = 24,
    BreastL = 25,
    BreastR = 26,
    EyeLidUpperL = 27,
    EyeLidLowerL = 28,
    EyeLidUpperR = 29,
    EyeLidLowerR = 30,
    ToesL = 31,
    ToesR = 32,
    UpperArmTwistL = 33,
    UpperArmTwistR = 34,
    ForearmTwistL = 35,
    ForearmTwistR = 36,
    ScapulaL = 37,
    ScapulaR = 38,
    GluteL = 39,
    GluteR = 40,
    UpperLegTwistL = 41,
    UpperLegTwistR = 42,
}

impl BoneRole {
    fn from_u8_and_name(v: u8, name: &str) -> Self {
        let base = match v {
            1 => Self::Hips,
            2 => Self::Spine,
            3 => Self::UpperSpine,
            4 => Self::Chest,
            5 => Self::UpperChest,
            6 => Self::Neck,
            7 => Self::Head,
            8 => Self::Jaw,
            9 => Self::EyeL,
            10 => Self::EyeR,
            11 => Self::ClavicleL,
            12 => Self::ClavicleR,
            13 => Self::UpperArmL,
            14 => Self::UpperArmR,
            15 => Self::LowerArmL,
            16 => Self::LowerArmR,
            17 => Self::HandL,
            18 => Self::HandR,
            19 => Self::UpperLegL,
            20 => Self::UpperLegR,
            21 => Self::LowerLegL,
            22 => Self::LowerLegR,
            23 => Self::FootL,
            24 => Self::FootR,
            25 => Self::BreastL,
            26 => Self::BreastR,
            27 => Self::EyeLidUpperL,
            28 => Self::EyeLidLowerL,
            29 => Self::EyeLidUpperR,
            30 => Self::EyeLidLowerR,
            31 => Self::ToesL,
            32 => Self::ToesR,
            33 => Self::UpperArmTwistL,
            34 => Self::UpperArmTwistR,
            35 => Self::ForearmTwistL,
            36 => Self::ForearmTwistR,
            _ => Self::Other,
        };
        if base != Self::Other {
            return base;
        }
        match name {
            "Scapula.L" => Self::ScapulaL,
            "Scapula.R" => Self::ScapulaR,
            "Glute.L" => Self::GluteL,
            "Glute.R" => Self::GluteR,
            "UpperLegTwist.L" => Self::UpperLegTwistL,
            "UpperLegTwist.R" => Self::UpperLegTwistR,
            _ => Self::Other,
        }
    }
}

/// Canonical rest-space anatomical anchors derived directly from the loaded asset bones & ink.
#[derive(Clone, Copy, Debug)]
pub struct CharacterLandmarks {
    pub hips_y: f32,
    pub waist_y: f32,
    pub chest_y: f32,
    pub upper_chest_y: f32,
    pub neck_y: f32,
    pub head_y: f32,
    pub knee_y: f32,
    pub shoulder_x: f32,
    pub shoulder_y: f32,
    pub jaw_head: Vec3,
    pub jaw_tail: Vec3,
    pub eye_l: Vec3,
    pub eye_r: Vec3,
    pub breast_l_anchor: Vec3,
    pub breast_r_anchor: Vec3,
    pub glute_l_anchor: Vec3,
    pub glute_r_anchor: Vec3,
    pub brow_y: f32,
    pub upper_lash_y: f32,
    pub mouth_y: f32,
    pub mouth_half_w: f32,
    pub mouth_z: f32,
    pub blink_drop_y: f32,
}

#[derive(Clone, Debug)]
pub struct SculptedBone {
    pub name: String,
    pub parent: i32,
    pub head_rest: Vec3,
    pub tail_rest: Vec3,
    pub rest_world: Mat4,
    pub inv_bind: Mat4,
    pub rest_world_rot: Quat,
    pub rest_len: f32,
    pub local_rest_srt: (Vec3, Quat, Vec3),
    pub limb_slot: u8,
    pub is_distal: bool,
    pub role: BoneRole,
}

#[derive(Clone, Copy, Debug)]
pub struct SculptedVertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub joints: [u16; 4],
    pub weights: [f32; 4],
    /// `[thick_mask, face_mask, belly_w, bust_or_glute_signed_w]`
    pub aux: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct StumpDeltaSet {
    /// `0=L Arm, 1=R Arm, 2=L Leg, 3=R Leg`
    pub limb_slot: u8,
    pub distal: Vec<(u32, Vec3)>,
    pub proximal: Vec<(u32, Vec3)>,
}

#[derive(Clone, Debug)]
pub struct SculptedSubmesh {
    pub name: String,
    pub layer: SubmeshLayer,
    pub material_id: u8,
    pub limb_slot: u8,
    pub is_distal: bool,
    pub muscle_region: MuscleRegion,
    pub vertices: Vec<SculptedVertex>,
    pub indices: Vec<u32>,
    pub quads: Vec<[u32; 4]>,
    pub stumps: Vec<StumpDeltaSet>,
    pub blink: Vec<(u32, Vec3)>,
    pub blink_l: Vec<(u32, Vec3)>,
    pub blink_r: Vec<(u32, Vec3)>,
    pub ink_parts: Vec<InkPartKind>,
    pub brow_spine_dy: Vec<f32>,
    pub ear_mask: Vec<f32>,
    pub seam_weld_groups: Vec<u32>,
    pub weld_group_count: u32,
    pub rest_centroid: Vec3,
    pub is_left_biceps: bool,
}

/// Complete sculpted character loaded from `assets/characters/{female,male}_canon.abcs`.
#[derive(Clone, Debug)]
pub struct SculptedCharacterAsset {
    pub gender: CharacterGender,
    pub bones: Vec<SculptedBone>,
    pub submeshes: Vec<SculptedSubmesh>,
    pub landmarks: CharacterLandmarks,
    pub face_landmarks: FaceLandmarks,
    pub face_uv_anchors: FaceUvAnchors,
    hand_mounts: Vec<astra::hands::Mount>,
    underwear: Option<[underwear::Panel; 2]>,
    face_rings: Vec<SurfaceRing>,
    /// Sculpted on first use by an illustrated character.
    visage: std::sync::OnceLock<Option<couture::visage::Visage>>,
    /// The same for the adult mannequin itself.
    adult: std::sync::OnceLock<Option<couture::visage::Visage>>,
    lower_pole: Vec<SurfaceRing>,
    fascia: fascia::Fascia,
    surface: surface::Surface,
    canon: canon::Canon,
    /// Muscles and bones that fill the skin.
    inner: inner::Inner,
    /// How each limb ends when a part of it is missing.
    ends: stump::Ends,
    /// Bodies measured for the arms, by the settings that shape them.
    rooms: guard::Rooms,
    complexion: Vec<Vec3>,
    sportswear: Option<underwear::Panel>,
    /// The one-piece suit, cut on first use.
    suit: std::sync::OnceLock<Option<underwear::Panel>>,
    hose: Option<[underwear::Panel; 2]>,
    slip: Option<underwear::Panel>,
    /// Hairstyles cut for the heads of this model.
    tresses: hair::Tresses,
    /// Garments of the catalogue cut for its body.
    hangers: couture::closet::Hangers,
    library: Option<std::sync::Arc<linea::Library>>,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], AssetLoadError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(AssetLoadError::Truncated(self.pos))?;
        if end > self.data.len() {
            return Err(AssetLoadError::Truncated(self.pos));
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, AssetLoadError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, AssetLoadError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn i32(&mut self) -> Result<i32, AssetLoadError> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u32(&mut self) -> Result<u32, AssetLoadError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, AssetLoadError> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn vec3(&mut self) -> Result<Vec3, AssetLoadError> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    fn mat4(&mut self) -> Result<Mat4, AssetLoadError> {
        let mut arr = [0.0_f32; 16];
        for v in &mut arr {
            *v = self.f32()?;
        }
        Ok(Mat4::from_cols_array(&arr))
    }

    fn string(&mut self) -> Result<String, AssetLoadError> {
        let len = usize::from(self.u16()?);
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(ToOwned::to_owned)
            .map_err(|_| AssetLoadError::InvalidUtf8)
    }
}

fn build_seam_weld_groups(vertices: &[SculptedVertex]) -> (Vec<u32>, u32) {
    let mut map: HashMap<(i32, i32, i32), u32> = HashMap::with_capacity(vertices.len());
    let mut groups = Vec::with_capacity(vertices.len());
    let mut next_id = 0u32;
    for v in vertices {
        let key = (
            (v.pos.x * 10_000.0).round() as i32,
            (v.pos.y * 10_000.0).round() as i32,
            (v.pos.z * 10_000.0).round() as i32,
        );
        let id = *map.entry(key).or_insert_with(|| {
            let cur = next_id;
            next_id += 1;
            cur
        });
        groups.push(id);
    }
    (groups, next_id)
}

fn compute_landmarks(bones: &[SculptedBone], submeshes: &[SculptedSubmesh]) -> CharacterLandmarks {
    let find = |role: BoneRole| bones.iter().find(|b| b.role == role);
    let hips = find(BoneRole::Hips);
    let spine = find(BoneRole::Spine);
    let chest = find(BoneRole::Chest);
    let uchest = find(BoneRole::UpperChest);
    let neck = find(BoneRole::Neck);
    let head = find(BoneRole::Head);
    let jaw = find(BoneRole::Jaw);
    let eye_l_b = find(BoneRole::EyeL);
    let eye_r_b = find(BoneRole::EyeR);
    let bl = find(BoneRole::BreastL);
    let br = find(BoneRole::BreastR);
    let gl = find(BoneRole::GluteL);
    let gr = find(BoneRole::GluteR);
    let ul = find(BoneRole::UpperLegL);
    let ua = find(BoneRole::UpperArmL);

    let eye_l = eye_l_b.map_or(Vec3::new(0.037, 1.548, 0.063), |b| b.head_rest);
    let eye_r = eye_r_b.map_or(Vec3::new(-0.037, 1.548, 0.063), |b| b.head_rest);
    let jaw_head = jaw.map_or(Vec3::new(0.0, 1.520, 0.010), |b| b.head_rest);
    let jaw_tail = jaw.map_or(Vec3::new(0.0, 1.452, 0.079), |b| b.tail_rest);

    let breast_l_anchor = bl.map_or(Vec3::new(0.068, 1.225, 0.088), |b| {
        b.head_rest.lerp(b.tail_rest, 0.65)
    });
    let breast_r_anchor = br.map_or(Vec3::new(-0.068, 1.225, 0.088), |b| {
        b.head_rest.lerp(b.tail_rest, 0.65)
    });
    let glute_l_anchor = gl.map_or(Vec3::new(0.072, 0.905, -0.095), |b| {
        b.head_rest.lerp(b.tail_rest, 0.72)
    });
    let glute_r_anchor = gr.map_or(Vec3::new(-0.072, 0.905, -0.095), |b| {
        b.head_rest.lerp(b.tail_rest, 0.72)
    });

    let mut brow_y = eye_l.y + 0.024;
    let mut upper_lash_y = eye_l.y + 0.002;
    let mut mouth_y = jaw_tail.y + 0.033;
    let mut mouth_half_w = 0.017;
    let mut mouth_z = jaw_tail.z + 0.009;
    let mut blink_drop_y = 0.014;

    for sm in submeshes {
        if sm.layer == SubmeshLayer::L3FaceDetail && sm.material_id == 10 && !sm.vertices.is_empty()
        {
            let thresh = eye_l.y + 0.013;
            let mut b_sum = 0.0;
            let mut b_cnt = 0usize;
            let mut l_sum = 0.0;
            let mut l_cnt = 0usize;
            for v in &sm.vertices {
                if v.pos.y > thresh {
                    b_sum += v.pos.y;
                    b_cnt += 1;
                } else {
                    l_sum += v.pos.y;
                    l_cnt += 1;
                }
            }
            if b_cnt > 0 {
                brow_y = b_sum / b_cnt as f32;
            }
            if l_cnt > 0 {
                upper_lash_y = l_sum / l_cnt as f32;
            }
        } else if sm.layer == SubmeshLayer::L3FaceDetail
            && sm.material_id == 15
            && !sm.vertices.is_empty()
        {
            let mut y_sum = 0.0;
            let mut z_sum = 0.0;
            let mut max_x = 0.0_f32;
            for v in &sm.vertices {
                y_sum += v.pos.y;
                z_sum += v.pos.z;
                max_x = max_x.max(v.pos.x.abs());
            }
            let n = sm.vertices.len() as f32;
            mouth_y = y_sum / n;
            mouth_z = z_sum / n;
            mouth_half_w = max_x.max(0.012);
        } else if sm.layer == SubmeshLayer::L3Body && !sm.blink.is_empty() {
            let mut max_drop = 0.0_f32;
            for &(_, d) in &sm.blink {
                if d.y < 0.0 {
                    max_drop = max_drop.max(-d.y);
                }
            }
            if max_drop > 0.004 {
                blink_drop_y = (max_drop * 0.88).clamp(0.008, 0.022);
            }
        }
    }

    CharacterLandmarks {
        hips_y: hips.map_or(0.907, |b| b.head_rest.y),
        waist_y: spine.map_or(1.077, |b| (b.head_rest.y + b.tail_rest.y) * 0.5),
        chest_y: chest.map_or(1.249, |b| (b.head_rest.y + b.tail_rest.y) * 0.5),
        upper_chest_y: uchest.map_or(1.361, |b| (b.head_rest.y + b.tail_rest.y) * 0.5),
        neck_y: neck.map_or(1.442, |b| (b.head_rest.y + b.tail_rest.y) * 0.5),
        head_y: head.map_or(1.483, |b| b.head_rest.y),
        knee_y: ul.map_or(0.506, |b| b.tail_rest.y),
        shoulder_x: ua.map_or(0.150, |b| b.head_rest.x.abs()),
        shoulder_y: ua.map_or(1.325, |b| b.head_rest.y),
        jaw_head,
        jaw_tail,
        eye_l,
        eye_r,
        breast_l_anchor,
        breast_r_anchor,
        glute_l_anchor,
        glute_r_anchor,
        brow_y,
        upper_lash_y,
        mouth_y,
        mouth_half_w,
        mouth_z,
        blink_drop_y,
    }
}

impl SculptedCharacterAsset {
    pub fn load_from_path(path: &Path) -> Result<Self, AssetLoadError> {
        let bytes = fs::read(path).map_err(|source| AssetLoadError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::load_from_bytes(&bytes)
    }

    pub fn load_from_bytes(bytes: &[u8]) -> Result<Self, AssetLoadError> {
        let mut c = Cursor::new(bytes);
        let magic = c.take(4)?;
        if magic != ABCS_MAGIC {
            return Err(AssetLoadError::InvalidHeader);
        }
        let ver = c.u32()?;
        if ver != ABCS_VERSION {
            return Err(AssetLoadError::UnsupportedVersion(ver));
        }
        let gender = if c.u8()? == 1 {
            CharacterGender::Male
        } else {
            CharacterGender::Female
        };
        let bone_count = c.u32()? as usize;
        let submesh_count = c.u32()? as usize;

        let mut bones: Vec<SculptedBone> = Vec::with_capacity(bone_count);
        for _ in 0..bone_count {
            let name = c.string()?;
            let parent = c.i32()?;
            let head_rest = c.vec3()?;
            let tail_rest = c.vec3()?;
            let rest_world = c.mat4()?;
            let inv_bind = c.mat4()?;
            let limb_slot = c.u8()?;
            let is_distal = c.u8()? != 0;
            let role = BoneRole::from_u8_and_name(c.u8()?, &name);
            let local_rest = if parent >= 0 && (parent as usize) < bones.len() {
                bones[parent as usize].rest_world.inverse() * rest_world
            } else {
                rest_world
            };
            let local_rest_srt = local_rest.to_scale_rotation_translation();
            let (_, rest_world_rot, _) = rest_world.to_scale_rotation_translation();
            let rest_len = (tail_rest - head_rest).length().max(1e-4);
            bones.push(SculptedBone {
                name,
                parent,
                head_rest,
                tail_rest,
                rest_world,
                inv_bind,
                rest_world_rot: rest_world_rot.normalize(),
                rest_len,
                local_rest_srt,
                limb_slot,
                is_distal,
                role,
            });
        }
        for bi in 0..bones.len() {
            let parent = bones[bi].parent;
            if parent >= bi as i32 && (parent as usize) < bones.len() {
                let local_rest = bones[parent as usize].rest_world.inverse() * bones[bi].rest_world;
                bones[bi].local_rest_srt = local_rest.to_scale_rotation_translation();
            }
        }

        let mut submeshes = Vec::with_capacity(submesh_count);
        for _ in 0..submesh_count {
            let name = c.string()?;
            let layer = SubmeshLayer::from_u8(c.u8()?);
            let material_id = c.u8()?;
            let limb_slot = c.u8()?;
            let is_distal = c.u8()? != 0;
            let vc = c.u32()? as usize;
            let ic = c.u32()? as usize;
            let qc = c.u32()? as usize;
            let sc = c.u32()? as usize;
            let bc = c.u32()? as usize;

            let mut vertices = Vec::with_capacity(vc);
            let mut sum_pos = Vec3::ZERO;
            for _ in 0..vc {
                let pos = c.vec3()?;
                let normal = c.vec3()?;
                let uv = Vec2::new(c.f32()?, c.f32()?);
                let joints = [c.u16()?, c.u16()?, c.u16()?, c.u16()?];
                let weights = [c.f32()?, c.f32()?, c.f32()?, c.f32()?];
                let aux = [c.f32()?, c.f32()?, c.f32()?, c.f32()?];
                sum_pos += pos;
                vertices.push(SculptedVertex {
                    pos,
                    normal,
                    uv,
                    joints,
                    weights,
                    aux,
                });
            }
            let mut indices = Vec::with_capacity(ic);
            for _ in 0..ic {
                indices.push(c.u32()?);
            }
            let mut quads = Vec::with_capacity(qc);
            for _ in 0..qc {
                quads.push([c.u32()?, c.u32()?, c.u32()?, c.u32()?]);
            }
            if indices
                .iter()
                .chain(quads.iter().flatten())
                .any(|&i| i as usize >= vc)
            {
                return Err(AssetLoadError::InvalidIndex(name));
            }
            let mut stumps = Vec::with_capacity(sc);
            for _ in 0..sc {
                let slot = c.u8()?;
                let nd = c.u32()? as usize;
                let np = c.u32()? as usize;
                let mut distal = Vec::with_capacity(nd);
                for _ in 0..nd {
                    distal.push((c.u32()?, c.vec3()?));
                }
                let mut proximal = Vec::with_capacity(np);
                for _ in 0..np {
                    proximal.push((c.u32()?, c.vec3()?));
                }
                stumps.push(StumpDeltaSet {
                    limb_slot: slot,
                    distal,
                    proximal,
                });
            }
            let mut blink = Vec::with_capacity(bc);
            let mut blink_l = Vec::new();
            let mut blink_r = Vec::new();
            for _ in 0..bc {
                let vi = c.u32()?;
                let d = c.vec3()?;
                if let Some(v) = vertices.get(vi as usize) {
                    if v.pos.x >= 0.0 {
                        blink_l.push((vi, d));
                    } else {
                        blink_r.push((vi, d));
                    }
                }
                blink.push((vi, d));
            }
            let needs_weld = matches!(
                layer,
                SubmeshLayer::L3Body
                    | SubmeshLayer::L2Adipose
                    | SubmeshLayer::L2Muscle
                    | SubmeshLayer::L3OutfitAthletic
                    | SubmeshLayer::L3OutfitTunic
            );
            let (seam_weld_groups, weld_group_count) = if needs_weld {
                build_seam_weld_groups(&vertices)
            } else {
                (Vec::new(), 0)
            };
            let rest_centroid = if vc > 0 {
                sum_pos / (vc as f32)
            } else {
                Vec3::ZERO
            };
            let muscle_region = if layer == SubmeshLayer::L2Muscle {
                MuscleRegion::from_name(&name)
            } else {
                MuscleRegion::Other
            };
            let is_left_biceps = layer == SubmeshLayer::L2Muscle
                && limb_slot == 1
                && muscle_region == MuscleRegion::Arm
                && name.to_ascii_lowercase().contains("biceps");
            submeshes.push(SculptedSubmesh {
                name,
                layer,
                material_id,
                limb_slot,
                is_distal,
                muscle_region,
                vertices,
                indices,
                quads,
                stumps,
                blink,
                blink_l,
                blink_r,
                ink_parts: Vec::new(),
                brow_spine_dy: Vec::new(),
                ear_mask: Vec::new(),
                seam_weld_groups,
                weld_group_count,
                rest_centroid,
                is_left_biceps,
            });
        }

        for sm in &mut submeshes {
            if sm.layer == SubmeshLayer::L3FaceDetail {
                let (kinds, brow_dy) = classify_expression_ink(sm);
                sm.ink_parts = kinds;
                sm.brow_spine_dy = brow_dy;
            }
        }

        repair::sort_limbs(&mut bones);
        let landmarks = compute_landmarks(&bones, &submeshes);
        for sm in &mut submeshes {
            if sm.layer == SubmeshLayer::L3Body && sm.material_id == 7 {
                sm.ear_mask = compute_ear_mask(sm, landmarks.eye_l.y);
                // The relaxed upper lid partly covers the iris. Retain the
                // original closure by subtracting the rest offset from the key.
                if gender == CharacterGender::Female {
                    for (i, d) in sm.blink_l.iter_mut().chain(&mut sm.blink_r) {
                        if d.y < 0.0 {
                            let rest = *d * 0.115;
                            sm.vertices[*i as usize].pos += rest;
                            *d -= rest;
                        }
                    }
                }
            }
        }
        let (face_landmarks, face_uv_anchors) =
            extract_face_landmarks_and_uvs(&bones, &submeshes, &landmarks);
        let head = bones.iter().position(|b| b.role == BoneRole::Head);
        let jaw = bones.iter().position(|b| b.role == BoneRole::Jaw);
        for sm in &mut submeshes {
            if portrait::is_iris(sm) {
                portrait::iris_mesh(sm, &face_landmarks, gender);
            }
            if sm.layer == SubmeshLayer::L3FaceDetail && sm.material_id == 10 {
                portrait::lashes(sm, &face_landmarks, gender == CharacterGender::Female);
            }
            if sm.layer == SubmeshLayer::L3FaceDetail
                && sm.material_id == 16
                && sm.name.contains(" | Teeth_")
            {
                portrait::incisors(sm, &face_landmarks);
            }
            if sm.layer == SubmeshLayer::L3Body && sm.material_id == 8 {
                if let Some(head) = head {
                    portrait::palate(sm, &face_landmarks, head as u16);
                }
            }
            if (sm.layer == SubmeshLayer::L3Body && sm.material_id == 7)
                || (sm.layer == SubmeshLayer::L3FaceDetail && sm.material_id == 15)
            {
                if let (Some(head), Some(jaw)) = (head, jaw) {
                    portrait::lip_weights(sm, &face_landmarks, head as u16, jaw as u16);
                }
            }
            if (sm.layer == SubmeshLayer::L3Body && sm.material_id == 7)
                || sm.layer == SubmeshLayer::L3FaceDetail
            {
                for v in &mut sm.vertices {
                    v.pos += portrait::profile(
                        v.pos,
                        &face_landmarks,
                        gender == CharacterGender::Female,
                    );
                    if gender == CharacterGender::Female {
                        v.pos += portrait::cheeks(v.pos, &face_landmarks);
                    }
                }
                if gender == CharacterGender::Female && sm.layer == SubmeshLayer::L3Body {
                    portrait::smooth_cheeks(sm, &face_landmarks);
                }
            }
        }
        let skin = submeshes
            .iter_mut()
            .find(|sm| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7);
        let female = gender == CharacterGender::Female;
        let (canon, complexion) = skin
            .map(|sm| {
                let canon = canon::Canon::sculpt(sm, &bones, face_landmarks.eye_l, gender);
                (canon, complexion::sculpt(sm, &landmarks, &bones, female))
            })
            .unwrap_or_default();
        let skin = submeshes
            .iter()
            .find(|sm| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7);
        let hand_mounts = skin
            .map(|sm| astra::hands::bind(&bones, sm))
            .unwrap_or_default();
        let body = skin.filter(|_| female);
        let underwear = body.map(underwear::cut);
        let slip = body.map(underwear::slip);
        let sportswear = skin
            .filter(|_| {
                !female
                    || submeshes
                        .iter()
                        .any(|sm| sm.name == "F | Outfit_Athletic:19")
            })
            .map(|sm| underwear::athletic(sm, female));
        let joint = |role| {
            let bone = bones.iter().find(|b| b.role == role)?;
            Some(bone.head_rest * 1000.0)
        };
        let shin = joint(BoneRole::LowerLegL).zip(joint(BoneRole::FootL));
        let hose = body
            .zip(shin)
            .map(|(sm, (knee, ankle))| underwear::hose(sm, knee, ankle));
        let face_rings = skin
            .map(|sm| profile::rings(sm, &face_landmarks))
            .unwrap_or_default();
        let lower_pole = body
            .map(|sm| lower_pole_rings(sm, landmarks.breast_l_anchor.y))
            .unwrap_or_default();
        // Hair is cut by the designer, the modelled wigs are not used.
        submeshes.retain(|sm| {
            !matches!(
                sm.layer,
                SubmeshLayer::L3HairShort | SubmeshLayer::L3HairBob | SubmeshLayer::L3HairLong
            )
        });
        // The skin answers to the plain muscles of the file, which give way
        // to sculpted ones.
        let mut fascia = fascia::Fascia::bind(&mut submeshes, &bones);
        let shape = |points: &mut Vec<Vec3>| {
            let plain = CausalDeformParams::default();
            for p in &mut *points {
                *p += soft_shape(*p, &landmarks, &plain, female, false).0;
            }
            relax_lower_pole(points, &lower_pole, 0.0);
        };
        let inner = inner::Inner::build(&mut submeshes, &bones, gender, shape);
        fascia.cover(submeshes.len());
        Ok(Self {
            face_rings,
            visage: std::sync::OnceLock::new(),
            adult: std::sync::OnceLock::new(),
            hand_mounts,
            fascia,
            surface: surface::Surface::default(),
            canon,
            inner,
            ends: stump::Ends::default(),
            rooms: guard::Rooms::default(),
            complexion,
            sportswear,
            suit: std::sync::OnceLock::new(),
            hose,
            slip,
            gender,
            bones,
            submeshes,
            landmarks,
            face_landmarks,
            face_uv_anchors,
            underwear,
            lower_pole,
            tresses: hair::Tresses::default(),
            hangers: couture::closet::Hangers::default(),
            library: None,
        })
    }

    fn jaw(&self) -> Option<usize> {
        self.bones.iter().position(|b| b.role == BoneRole::Jaw)
    }

    /// The round drawn face, sculpted on first use.
    fn visage(&self) -> Option<&couture::visage::Visage> {
        self.visage
            .get_or_init(|| couture::visage::Visage::sculpt(self))
            .as_ref()
    }

    /// The drawn face of the adult mannequin.
    fn adult(&self) -> Option<&couture::visage::Visage> {
        self.adult
            .get_or_init(|| couture::visage::Visage::mature(self))
            .as_ref()
    }

    /// Where the open eye of a drawn face lies on its paint, in millimetres:
    /// the middle, the lower and the upper lid and half the width.
    #[must_use]
    pub fn drawn_eye(&self, params: &CausalDeformParams) -> [f32; 4] {
        let mask = couture::visage::Mask::of(params, self.gender);
        couture::eyes::outline(mask, params)
    }

    /// Beauty marks on the paint of a drawn face: the place of each and one
    /// over its radius along both axes.
    #[must_use]
    pub fn drawn_marks(&self, params: &CausalDeformParams) -> [[f32; 4]; 4] {
        couture::face::marks(couture::visage::Mask::of(params, self.gender), params)
    }

    #[must_use]
    pub fn base_height_m(&self) -> f32 {
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for sm in &self.submeshes {
            if sm.layer == SubmeshLayer::L3Body {
                for v in &sm.vertices {
                    min_y = min_y.min(v.pos.y);
                    max_y = max_y.max(v.pos.y);
                }
            }
        }
        if max_y > min_y {
            max_y - min_y
        } else {
            1.68
        }
    }
}

/// Live rotations in character axes, degrees, in left/right order.
/// root_y includes stance compression, unlike the sole clearance.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct ActionPose {
    /// Turn of the whole figure around the vertical. Everything else belongs
    /// to the frame that turns with it.
    pub heading: f32,
    pub root_y: f32,
    /// Way of the pelvis ahead of its place at rest, metres.
    pub root_z: f32,
    pub lean: f32,
    pub counter_yaw: f32,
    /// Roll of the pelvis and of the chest. Positive raises the left side.
    pub roll: [f32; 2],
    /// Turn, nod and tilt of the head over the chest.
    pub head: [f32; 3],
    pub arm_in: f32,
    /// How far the fingers close, 0 to 1.
    pub grip: f32,
    pub shoulder: [f32; 2],
    pub elbow: [f32; 2],
    pub thigh: [f32; 2],
    pub knee: [f32; 2],
    pub ankle: [f32; 2],
    /// Feet that are led to a place, instead of the angles of the leg.
    pub feet: [Footing; 2],
}

impl ActionPose {
    /// Rotation of the figure in the world.
    #[must_use]
    pub fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.heading.to_radians())
    }
}

impl CausalDeformParams {
    pub const BLACK_UNDERWEAR: u8 = 3;

    pub fn set_bust(&mut self, preset: BustPreset) {
        let [size, fullness, ptosis, separation, height] = match preset {
            BustPreset::Minimal => [-0.90, -0.30, -0.12, 0.10, 0.32],
            BustPreset::Small => [0.0, -0.10, -0.06, 0.04, 0.25],
            BustPreset::Large => [1.29, 0.20, 0.34, -0.10, -0.10],
        };
        self.bust_size = size;
        self.bust_fullness = fullness;
        self.bust_ptosis = ptosis;
        self.bust_separation = separation;
        self.bust_height = height;
        self.bust_base_width = 0.0;
        self.bust_lower_fullness = 0.0;
        self.bust_tail = Self::BUST_TAIL;
        self.bust_asymmetry = 0.0;
        self.bust_firmness = 0.0;
    }

    #[must_use]
    pub fn bust_preset(&self) -> Option<BustPreset> {
        let mut candidate = Self::default();
        BustPreset::ALL.into_iter().find(|&preset| {
            candidate.set_bust(preset);
            self.bust_size == candidate.bust_size
                && self.bust_fullness == candidate.bust_fullness
                && self.bust_ptosis == candidate.bust_ptosis
                && self.bust_separation == candidate.bust_separation
                && self.bust_height == candidate.bust_height
                && self.bust_base_width == candidate.bust_base_width
                && self.bust_lower_fullness == candidate.bust_lower_fullness
                && self.bust_tail == candidate.bust_tail
                && self.bust_asymmetry == candidate.bust_asymmetry
                && self.bust_firmness == candidate.bust_firmness
        })
    }
}

/// Complete causal `L1 -> L2 -> L3` deformation parameters applied to a sculpted Blender character.
#[derive(Clone, Debug, PartialEq)]
pub struct CausalDeformParams {
    // L1: Skeleton (Bones + Posture)
    pub height_delta: f32,
    pub shoulder_width: f32,
    pub ribcage_width: f32,
    pub waist_width: f32,
    pub pelvis_width: f32,
    pub torso_length: f32,
    pub neck_length: f32,
    pub arm_length: f32,
    pub forearm_ratio: f32,
    pub finger_curl: [f32; 2],
    pub hand_size: f32,
    pub leg_length: f32,
    /// Bring the ankles towards the centre line, preserving segment lengths.
    pub stance_in: f32,
    /// Transverse reduction in bone-local space, independent of limb length.
    pub limb_taper: f32,
    pub thigh_shin_ratio: f32,
    pub foot_size: f32,
    pub head_size: f32,
    pub head_width: f32,
    pub head_elongation: f32,
    pub jaw_width: f32,
    pub chin_length: f32,
    pub limb_presence: [LimbState; 4],
    pub shoulder_abduction_deg: f32,
    pub elbow_flex_deg: f32,
    pub spine_arch_deg: f32,
    pub hip_tilt_deg: f32,
    /// Forward bend of the trunk above the pelvis, added to the live motion.
    pub torso_lean_deg: f32,
    pub head_yaw_deg: f32,
    pub head_pitch_deg: f32,
    /// Tilt of the head towards its left shoulder is negative.
    pub head_roll_deg: f32,

    // L2: Regional Muscles & Subcutaneous Fat
    pub muscle_mass: f32,
    pub chest_muscle: f32,
    pub arm_muscle: f32,
    pub core_muscle: f32,
    pub back_muscle: f32,
    pub leg_muscle: f32,
    pub glute_muscle: f32,
    pub body_fat: f32,
    pub belly_size: f32,
    pub waist_fat: f32,
    pub thigh_fat: f32,
    pub arm_fat: f32,

    // L2: Detailed Breast & Glute Sculpting
    pub bust_size: f32,
    pub bust_fullness: f32,
    pub bust_ptosis: f32,
    pub bust_separation: f32,
    pub bust_height: f32,
    pub bust_base_width: f32,
    pub bust_lower_fullness: f32,
    /// Tissue running from the upper outer quadrant into the front armpit.
    pub bust_tail: f32,
    /// Left minus right difference in size. Heights follow the size.
    pub bust_asymmetry: f32,
    /// Tissue tone. Affects the resting drape and the motion.
    pub bust_firmness: f32,
    pub glute_volume: f32,
    pub glute_lift: f32,
    pub glute_width: f32,
    pub glute_upper_fullness: f32,
    pub glute_fold: f32,
    pub hip_roundness: f32,

    // L2: Live Physics & Kinematic Motion (does NOT alter L1 hash!)
    pub soft_offsets: SoftTissueFrameOffsets,
    pub action: ActionPose,
    /// Left and right arm led by the hand, for gestures.
    pub reach: [Reach; 2],
    pub motion_offset_y: f32,
    pub motion_sway_x: f32,
    pub motion_twist_deg: f32,

    // L3: External Appearance, Facial Anatomy & Skin Detail
    pub skin_color_linear: [f32; 4],
    pub skin_thickness_mm: f32,
    pub skin_smoothness: f32,
    pub eye_hue_deg: f32,
    /// 0 none, 1 short, 2 bob, 3 long, 4 the illustrated cut, 5 own design.
    pub hair_style: u8,
    pub hair_offsets: Vec<hair::HairChain>,
    /// Shape of the hair in style 5.
    pub hair: hair::HairDesign,
    pub portrait: PortraitStyle,
    pub face_motion: FaceMotion,
    /// Single features on top of the expression.
    pub face_pose: FacePose,
    pub hair_color_linear: [f32; 4],
    pub wardrobe: atelier::Wardrobe,
    /// Clothes of outfit 6.
    pub closet: couture::closet::Closet,
    pub linea: linea::Fitting,
    pub motif: atelier::Motif,
    /// Painted look shared by the couture outfit, sculpted hair and drawn eyes.
    pub design: couture::Design,
    /// 0 none, 1 athletic, 2 one-piece suit, 3 black underwear, 4 Astra, 5 couture,
    /// 6 clothes from the closet, 7 LINEA.
    pub outfit_style: u8,
    pub outfit_color_linear: [f32; 4],
    pub expression_preset: FacialExpressionPreset,
    pub expression_intensity: f32,
    pub blink_weight: f32,
    pub jaw_open: f32,
    pub eye_yaw_deg: f32,
    pub eye_pitch_deg: f32,
    pub breath_phase: f32,
    pub face: FaceAnatomyParams,
    pub face_detail: FaceDetailParams,
}

impl Default for CausalDeformParams {
    fn default() -> Self {
        Self {
            height_delta: 0.0,
            shoulder_width: 0.0,
            ribcage_width: 0.0,
            waist_width: 0.0,
            pelvis_width: 0.0,
            torso_length: 0.0,
            neck_length: 0.0,
            arm_length: 0.0,
            forearm_ratio: 0.0,
            finger_curl: [0.; 2],
            hand_size: 0.0,
            leg_length: 0.0,
            stance_in: 0.,
            limb_taper: 0.,
            thigh_shin_ratio: 0.0,
            foot_size: 0.0,
            head_size: 0.0,
            head_width: 0.0,
            head_elongation: 0.0,
            jaw_width: 0.0,
            chin_length: 0.0,
            limb_presence: [LimbState::Full; 4],
            shoulder_abduction_deg: 0.0,
            elbow_flex_deg: 0.0,
            spine_arch_deg: 0.0,
            hip_tilt_deg: 0.0,
            torso_lean_deg: 0.0,
            head_yaw_deg: 0.0,
            head_pitch_deg: 0.0,
            head_roll_deg: 0.0,
            muscle_mass: 0.0,
            chest_muscle: 0.0,
            arm_muscle: 0.0,
            core_muscle: 0.0,
            back_muscle: 0.0,
            leg_muscle: 0.0,
            glute_muscle: 0.0,
            body_fat: 0.0,
            belly_size: 0.0,
            waist_fat: 0.0,
            thigh_fat: 0.0,
            arm_fat: 0.0,
            bust_size: 0.0,
            bust_fullness: 0.0,
            bust_ptosis: 0.0,
            bust_separation: 0.0,
            bust_height: 0.0,
            bust_base_width: 0.0,
            bust_lower_fullness: 0.0,
            bust_tail: Self::BUST_TAIL,
            bust_asymmetry: 0.0,
            bust_firmness: 0.0,
            glute_volume: 0.0,
            glute_lift: 0.0,
            glute_width: 0.0,
            glute_upper_fullness: 0.0,
            glute_fold: 0.0,
            hip_roundness: 0.0,
            soft_offsets: SoftTissueFrameOffsets::default(),
            action: ActionPose::default(),
            reach: [Reach::default(); 2],
            motion_offset_y: 0.0,
            motion_sway_x: 0.0,
            motion_twist_deg: 0.0,
            skin_color_linear: [0.91, 0.78, 0.70, 1.0],
            skin_thickness_mm: 0.0,
            skin_smoothness: 0.85,
            eye_hue_deg: 198.0,
            portrait: PortraitStyle::default(),
            face_motion: FaceMotion::default(),
            face_pose: FacePose::default(),
            hair_style: 2,
            hair_offsets: Vec::new(),
            hair: hair::HairDesign::default(),
            hair_color_linear: [0.10, 0.14, 0.24, 1.0],
            wardrobe: Default::default(),
            closet: Default::default(),
            linea: Default::default(),
            motif: Default::default(),
            design: Default::default(),
            outfit_style: 0,
            outfit_color_linear: [0.14, 0.34, 0.40, 1.0],
            expression_preset: FacialExpressionPreset::Neutral,
            expression_intensity: 1.0,
            blink_weight: 0.0,
            jaw_open: 0.0,
            eye_yaw_deg: 0.0,
            eye_pitch_deg: 0.0,
            breath_phase: 0.0,
            face: FaceAnatomyParams::default(),
            face_detail: FaceDetailParams::default(),
        }
    }
}

/// Torso transforms in a frame following the character's standing height.
/// The constant root height is omitted when differentiating these positions.
#[derive(Clone, Copy, Debug)]
pub struct TorsoPose {
    pub hips_anchor: Vec3,
    pub hips_rot: Quat,
    pub chest_anchor: Vec3,
    pub chest_rot: Quat,
}

struct TorsoRotations {
    hips: Quat,
    hips_live: Quat,
    spine_live: Quat,
    spine: Quat,
    upper_spine: Quat,
    chest: Quat,
    chest_live: Quat,
    upper_chest: Quat,
    upper_chest_live: Quat,
    neck_live: Quat,
}

impl TorsoRotations {
    fn new(params: &CausalDeformParams) -> Self {
        let arch = params.spine_arch_deg.clamp(-18.0, 28.0).to_radians();
        let tilt = params.hip_tilt_deg.clamp(-20.0, 20.0).to_radians();
        let twist = params.motion_twist_deg.clamp(-35.0, 35.0).to_radians();
        let breath = params.breath_phase.sin() * 0.012;
        let lean = (params.action.lean + params.torso_lean_deg.clamp(-20.0, 60.0)).to_radians();
        let counter = params.action.counter_yaw.to_radians();
        let [pelvis, ribs] = params.action.roll.map(f32::to_radians);
        // The spine bends sideways between the pelvis and the chest.
        let bend = ribs - pelvis;
        let [turn, nod, side] = params.action.head.map(|v| 0.35 * v.to_radians());
        Self {
            hips: Quat::from_rotation_z(tilt) * Quat::from_rotation_x(arch * 0.30),
            hips_live: Quat::from_rotation_y(twist * 0.55 - counter)
                * Quat::from_rotation_z(pelvis),
            spine_live: Quat::from_rotation_x(lean * 0.65) * Quat::from_rotation_z(bend * 0.6),
            spine: Quat::from_rotation_z(-tilt * 0.45) * Quat::from_rotation_x(-arch * 0.48),
            upper_spine: Quat::from_rotation_z(-tilt * 0.30) * Quat::from_rotation_x(-arch * 0.26),
            chest: Quat::from_rotation_x(arch * 0.18) * Quat::from_rotation_z(-tilt * 0.25),
            chest_live: Quat::from_rotation_y(twist * 0.45 + counter)
                * Quat::from_rotation_x(breath + lean * 0.35)
                * Quat::from_rotation_z(bend * 0.4),
            upper_chest: Quat::from_rotation_x(arch * 0.12),
            upper_chest_live: Quat::from_rotation_x(breath * 0.55),
            // The neck takes a third of what the head does.
            neck_live: Quat::from_rotation_y(turn)
                * Quat::from_rotation_x(nod)
                * Quat::from_rotation_z(side),
        }
    }
}

impl SculptedCharacterAsset {
    /// Effective centres of the moving tissue in the same local space used
    /// by skinning. The deep attachment remains closer to the ribcage.
    #[must_use]
    pub fn breast_centres(&self, params: &CausalDeformParams) -> [Vec3; 2] {
        let lm = &self.landmarks;
        let chest = self
            .bones
            .iter()
            .find(|b| b.role == BoneRole::Chest)
            .map_or(Vec3::new(0.0, lm.chest_y, 0.0), |b| b.head_rest);
        let scale = Vec3::new(
            (1.0 + params.ribcage_width * 0.34).clamp(0.70, 1.40),
            (1.0 + params.torso_length * 0.28).clamp(0.78, 1.28),
            1.0 + params.ribcage_width * 0.14,
        ) * (1.0 + params.height_delta).clamp(0.75, 1.35);
        let drape = params.bust_drape();
        [lm.breast_l_anchor, lm.breast_r_anchor].map(|anchor| {
            let size = params.bust_side(anchor.x);
            let raised = params.arm_raise(anchor.x);
            let delta = Vec3::new(
                anchor.x.signum() * (params.bust_separation * 0.014 + size.max(0.0) * 0.006),
                params.bust_height * 0.022 - drape * 0.020 - size.max(0.0) * 0.012
                    + raised * bust::ARM_LIFT.y,
                0.009 + size * 0.024,
            );
            (anchor - chest + delta) * scale
        })
    }

    /// Sample the same spine chain as skinning, without rebuilding any
    /// vertices. Positions and rotations of the world, with the heading.
    #[must_use]
    pub fn torso_pose(&self, params: &CausalDeformParams) -> TorsoPose {
        let r = TorsoRotations::new(params);
        let turn = params.action.turn();
        let hips_rot = turn * r.hips * r.hips_live;
        let spine_rot = hips_rot * r.spine * r.spine_live;
        let upper_rot = spine_rot * r.upper_spine;
        let hips_anchor = turn
            * Vec3::new(
                params.motion_sway_x,
                params.action.root_y,
                params.action.root_z,
            );
        let mut chest_anchor = hips_anchor;
        let torso_scale = (1.0 + params.torso_length * 0.28).clamp(0.78, 1.28);
        let height = (1.0 + params.height_delta).clamp(0.75, 1.35);
        for bone in &self.bones {
            let parent_rot = match bone.role {
                BoneRole::Spine => hips_rot,
                BoneRole::UpperSpine => spine_rot,
                BoneRole::Chest => upper_rot,
                _ => continue,
            };
            if let Some(parent) = self.bones.get(bone.parent as usize) {
                let mut delta = bone.head_rest - parent.head_rest;
                delta.y *= torso_scale;
                chest_anchor += parent_rot * (delta * height);
            }
        }
        TorsoPose {
            hips_anchor,
            hips_rot,
            chest_anchor,
            chest_rot: (upper_rot * r.chest * r.chest_live).normalize(),
        }
    }
}

/// Deformed vertex ready for GPU packing (carries exact material ID & shader layer).
#[derive(Clone, Copy, Debug)]
pub struct EvaluatedVertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub color: [f32; 4],
    pub layer_id: f32,
    pub material_id: u8,
    /// Face weight on skin, pupil flag on eye ink, fine-tip weight on guided hair, finish on Astra clothing.
    pub face_mask: f32,
    pub tension: f32,
    pub part_id: u32,
}

#[derive(Clone, Debug)]
pub struct EvaluatedSculptedSubmesh {
    pub name: String,
    pub layer: SubmeshLayer,
    pub material_id: u8,
    pub vertices: Vec<EvaluatedVertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct EvaluatedSculptedCharacter {
    pub submeshes: Vec<EvaluatedSculptedSubmesh>,
    pub causal_hashes: CausalHashes,
    pub total_height_m: f32,
    pub min_sole_y: f32,
    pub hand_focus: [Option<Vec3>; 2],
    pub eye_world_y: f32,
    pub total_tris: usize,
    pub total_verts: usize,
    pub pose: PosedRig,
}

impl EvaluatedSculptedCharacter {
    /// Turns the finished figure around the vertical.
    fn turn(&mut self, by: Quat) {
        for vertex in self.submeshes.iter_mut().flat_map(|s| &mut s.vertices) {
            vertex.pos = by * vertex.pos;
            vertex.normal = by * vertex.normal;
        }
        for point in self.hand_focus.iter_mut().flatten() {
            *point = by * *point;
        }
        for mat in &mut self.pose.mats {
            *mat = Mat4::from_quat(by) * *mat;
        }
        for node in self.pose.tails.iter_mut().flatten() {
            *node = by * *node;
        }
    }
}

/// What an exporter needs to bind the evaluated surfaces to a skeleton.
#[derive(Clone, Debug, Default)]
pub struct PosedRig {
    /// Skin matrices in the order of the asset's bones.
    mats: Vec<Mat4>,
    /// Centre lines of the hanging coat panel or of the skirt.
    tails: Vec<[Vec3; 5]>,
}

#[derive(Clone, Copy, Debug, Default)]
struct ExpressionBlendParams {
    blink_l: f32,
    blink_r: f32,
    eye_wide: f32,
    eye_squint: f32,
    brow_inner_y: f32,
    brow_outer_y: f32,
    brow_furrow_x: f32,
    brow_asym_y: f32,
    smile_corners_y: f32,
    smile_width: f32,
    mouth_open_o: f32,
    mouth_pout: f32,
    mouth_asym_y: f32,
    jaw_open: f32,
    eye_yaw_deg: f32,
    eye_pitch_deg: f32,
    head_tilt_pitch_deg: f32,
    head_tilt_roll_deg: f32,
}

fn resolve_expression(params: &CausalDeformParams) -> ExpressionBlendParams {
    let k = params.expression_intensity.clamp(0.0, 1.0);
    let mut e = match params.expression_preset {
        FacialExpressionPreset::Neutral => ExpressionBlendParams::default(),
        FacialExpressionPreset::Happy => ExpressionBlendParams {
            eye_squint: 0.36 * k,
            brow_inner_y: 0.0022 * k,
            brow_outer_y: 0.0028 * k,
            smile_corners_y: 0.0085 * k,
            smile_width: 0.0052 * k,
            jaw_open: 0.14 * k,
            ..ExpressionBlendParams::default()
        },
        FacialExpressionPreset::Sad => ExpressionBlendParams {
            brow_inner_y: 0.0068 * k,
            brow_outer_y: -0.0046 * k,
            brow_furrow_x: 0.0025 * k,
            smile_corners_y: -0.0068 * k,
            mouth_pout: 0.003 * k,
            eye_pitch_deg: -6.0 * k,
            head_tilt_pitch_deg: 4.5 * k,
            ..ExpressionBlendParams::default()
        },
        FacialExpressionPreset::Angry => ExpressionBlendParams {
            eye_squint: 0.58 * k,
            brow_inner_y: -0.0088 * k,
            brow_outer_y: 0.0035 * k,
            brow_furrow_x: 0.0052 * k,
            smile_corners_y: -0.0062 * k,
            smile_width: -0.0025 * k,
            jaw_open: 0.10 * k,
            ..ExpressionBlendParams::default()
        },
        FacialExpressionPreset::Surprised => ExpressionBlendParams {
            eye_wide: 0.95 * k,
            brow_inner_y: 0.0108 * k,
            brow_outer_y: 0.0092 * k,
            mouth_open_o: 0.85 * k,
            smile_width: -0.0045 * k,
            jaw_open: 0.45 * k,
            head_tilt_pitch_deg: -2.0 * k,
            ..ExpressionBlendParams::default()
        },
        FacialExpressionPreset::Shy => ExpressionBlendParams {
            eye_squint: 0.25 * k,
            brow_inner_y: 0.0045 * k,
            brow_outer_y: -0.0022 * k,
            smile_corners_y: 0.0038 * k,
            mouth_pout: 0.0020 * k,
            eye_yaw_deg: 10.0 * k,
            eye_pitch_deg: -4.5 * k,
            head_tilt_pitch_deg: 5.0 * k,
            head_tilt_roll_deg: -4.0 * k,
            ..ExpressionBlendParams::default()
        },
        FacialExpressionPreset::Wink => ExpressionBlendParams {
            blink_l: k,
            brow_asym_y: 0.0038 * k,
            smile_corners_y: 0.0072 * k,
            smile_width: 0.0038 * k,
            mouth_asym_y: 0.0025 * k,
            head_tilt_roll_deg: 4.5 * k,
            ..ExpressionBlendParams::default()
        },
        FacialExpressionPreset::Smirk => ExpressionBlendParams {
            eye_squint: 0.30 * k,
            brow_asym_y: 0.0052 * k,
            brow_furrow_x: 0.0018 * k,
            smile_corners_y: 0.0022 * k,
            mouth_asym_y: 0.0068 * k,
            smile_width: 0.0028 * k,
            eye_yaw_deg: -5.0 * k,
            head_tilt_roll_deg: -2.5 * k,
            ..ExpressionBlendParams::default()
        },
    };
    params.face_pose.add_to(&mut e);
    let live = params.portrait.motion;
    let response = params.face_motion;
    let manual_blink = if params.blink_weight > 0.
        || live <= 0.
        || params.expression_preset == FacialExpressionPreset::Wink
    {
        params.blink_weight
    } else {
        response.blink
    }
    .clamp(0., 1.);
    e.eye_yaw_deg += live * response.gaze_yaw_deg;
    e.eye_pitch_deg += live * response.gaze_pitch_deg;
    e.blink_l = e.blink_l.max(manual_blink).clamp(0.0, 1.0);
    e.blink_r = e.blink_r.max(manual_blink).clamp(0.0, 1.0);
    e.jaw_open = (e.jaw_open + params.jaw_open.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    e.eye_yaw_deg = (e.eye_yaw_deg + params.eye_yaw_deg).clamp(-26.0, 26.0);
    e.eye_pitch_deg = (e.eye_pitch_deg + params.eye_pitch_deg).clamp(-18.0, 18.0);
    e
}

fn fnv1a_f32(mut h: u32, v: f32) -> u32 {
    let q = (v * 10_000.0).round() as i32;
    for b in q.to_le_bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn gauss2(dx: f32, dy: f32, rx: f32, ry: f32) -> f32 {
    let nx = dx / rx.max(1e-4);
    let ny = dy / ry.max(1e-4);
    (-(nx * nx + ny * ny)).exp()
}

fn hsv_shift_linear(rgb_lin: [f32; 3], hue_deg: f32, sat_mul: f32) -> [f32; 4] {
    let rad = (hue_deg - 210.0).to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let k = 1.0_f32 / 3.0_f32.sqrt();
    let axis = Vec3::splat(k);
    let c = Vec3::new(rgb_lin[0], rgb_lin[1], rgb_lin[2]);
    let mut rot = c * cos_a + axis.cross(c) * sin_a + axis * (axis.dot(c) * (1.0 - cos_a));
    let luma = 0.2126 * rot.x + 0.7152 * rot.y + 0.0722 * rot.z;
    let s = sat_mul.clamp(0.1, 2.0);
    rot = Vec3::splat(luma) + (rot - Vec3::splat(luma)) * s;
    [rot.x.max(0.0), rot.y.max(0.0), rot.z.max(0.0), 1.0]
}

fn material_base_color(mat_id: u8, params: &CausalDeformParams, is_right_eye: bool) -> [f32; 4] {
    let eye_h = params.eye_hue_deg
        + if is_right_eye {
            params.face_detail.eye_heterochromia_deg
        } else {
            0.0
        };
    let eye_sat = params.face_detail.eye_saturation;
    match mat_id {
        0 => [0.76, 0.70, 0.56, 1.0],
        1 => [0.34, 0.58, 0.66, 1.0],
        2 => [0.16, 0.14, 0.12, 1.0],
        3 => [0.64, 0.19, 0.16, 1.0],
        4 => [0.46, 0.13, 0.12, 1.0],
        5 => [0.74, 0.72, 0.66, 1.0],
        6 => [0.78, 0.54, 0.30, 1.0],
        7 => params.skin_color_linear,
        8 => [0.045, 0.009, 0.019, 1.0],
        9 => [0.93, 0.90, 0.92, 1.0],
        10 => [0.027, 0.012, 0.032, 1.0],
        11 => hsv_shift_linear([0.04, 0.10, 0.28], eye_h, eye_sat),
        12 => hsv_shift_linear([0.12, 0.36, 0.62], eye_h, eye_sat),
        13 => hsv_shift_linear([0.36, 0.72, 0.88], eye_h, eye_sat),
        14 => [1.0, 1.0, 1.0, 1.0],
        15 => [0.25, 0.052, 0.069, 1.0],
        16 => [0.82, 0.74, 0.72, 1.0],
        17 => [0.38, 0.067, 0.084, 1.0],
        18 => params.hair_color_linear,
        19 => params.outfit_color_linear,
        20..=22 => [1.0; 4],
        _ => [0.45, 0.50, 0.50, 1.0],
    }
}

fn layer_to_shader_id(layer: SubmeshLayer) -> f32 {
    match layer {
        SubmeshLayer::L1Skeleton => 0.0,
        SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => 1.0,
        SubmeshLayer::L3Body => 2.0,
        SubmeshLayer::L3Eyes | SubmeshLayer::L3FaceDetail => 2.0,
        SubmeshLayer::L3HairShort
        | SubmeshLayer::L3HairBob
        | SubmeshLayer::L3HairLong
        | SubmeshLayer::L3HairSculpted => 3.0,
        SubmeshLayer::L3OutfitAthletic | SubmeshLayer::L3OutfitTunic => 4.0,
    }
}

fn part_id_for_layer(layer: SubmeshLayer, limb_slot: u8) -> u32 {
    match layer {
        SubmeshLayer::L1Skeleton => 30 + u32::from(limb_slot),
        SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => 100 + u32::from(limb_slot),
        SubmeshLayer::L3Body => match limb_slot {
            5 => 2,
            1 => 3,
            2 => 4,
            3 => 5,
            4 => 6,
            _ => 1,
        },
        SubmeshLayer::L3Eyes | SubmeshLayer::L3FaceDetail => 2,
        SubmeshLayer::L3HairShort
        | SubmeshLayer::L3HairBob
        | SubmeshLayer::L3HairLong
        | SubmeshLayer::L3HairSculpted => 10,
        SubmeshLayer::L3OutfitAthletic | SubmeshLayer::L3OutfitTunic => 20,
    }
}

#[derive(Clone, Debug)]
struct SurfaceRing {
    index: usize,
    neighbors: Vec<usize>,
    weight: f32,
}

// The quad rows below the breast are sparse and irregular. Cache their
// one-rings so the profile can be relaxed locally without shrinking the
// whole chest or moving the sternum. Use quad edges, never fan diagonals.
fn lower_pole_rings(body: &SculptedSubmesh, anchor_y: f32) -> Vec<SurfaceRing> {
    let mut adjacent = vec![Vec::new(); body.weld_group_count as usize];
    for q in &body.quads {
        for i in 0..4 {
            let v = q[i] as usize;
            let offset = body.vertices[v].pos.y - anchor_y;
            if (-0.083..0.010).contains(&offset) && body.vertices[v].pos.z > 0.02 {
                let group = body.seam_weld_groups[v] as usize;
                adjacent[group].push(q[(i + 1) % 4] as usize);
            }
        }
    }
    let mut rings = Vec::new();
    for (index, v) in body.vertices.iter().enumerate() {
        let neighbors = &adjacent[body.seam_weld_groups[index] as usize];
        if neighbors.len() < 3 {
            continue;
        }
        let weight = smoothstep01((v.pos.x.abs() - 0.009) / 0.030)
            * smoothstep01((v.pos.z - 0.020) / 0.036)
            * smoothstep01(1.0 - (v.pos.y - anchor_y + 0.039).abs() / 0.044);
        if weight > 0.0 {
            rings.push(SurfaceRing {
                index,
                neighbors: neighbors.clone(),
                weight,
            });
        }
    }
    rings
}

fn relax_lower_pole(points: &mut [Vec3], rings: &[SurfaceRing], size: f32) {
    let blend = 0.20 + 0.24 * smoothstep01((size - 0.25) / 0.9);
    let mut updated = Vec::with_capacity(rings.len());
    for _ in 0..2 {
        updated.clear();
        for ring in rings {
            let sum: Vec3 = ring.neighbors.iter().map(|&i| points[i]).sum();
            let mean = sum / ring.neighbors.len() as f32;
            updated.push(points[ring.index].lerp(mean, ring.weight * blend));
        }
        for (ring, &value) in rings.iter().zip(&updated) {
            points[ring.index] = value;
        }
    }
}

/// Shape the transition from ribcage to lower pole independently of the
/// upper slope. The meridian turns back under its own weight even at rest.
/// All distances are in the canonical mesh's metre coordinate system.
fn full_bust_profile(
    local: Vec3,
    growth: f32,
    params: &CausalDeformParams,
    is_outfit: bool,
) -> (Vec3, f32) {
    let ptosis = params.bust_drape();
    let fullness = params.bust_fullness.clamp(-0.5, 1.0);
    let half_width = 0.077 + 0.014 * growth + 0.011 * params.bust_base_width;
    let u = local.x / half_width;
    let u2 = u * u;
    // Let the fold rise at either end. Keep the inframammary attachment
    // stationary while the far end of the meridian is free to rotate.
    let y = local.y - 0.022 * params.bust_height.clamp(-0.5, 0.5);
    let fold = y - 0.041 * u2;
    let roll = smoothstep01((fold + 0.072) / 0.057);
    let slope = 1.0 - smoothstep01((y - 0.003) / (0.133 + 0.035 * fullness));
    let side = (1.0 - 0.97 * u2).max(0.0) * (1.0 - smoothstep01((u.abs() - 0.84) / 0.18));
    let envelope = roll * slope * side * smoothstep01((local.z - 0.009) / 0.058);
    let depth = 0.014 + 0.045 * growth + 0.005 * fullness;
    let rounded = 1.0 + 0.095 * gauss2(y - 0.033, 0.0, 0.027, 1.0);
    let sag = 0.020 * growth + 0.018 * ptosis;
    // Fade the return on the costal side. A deep fold there would pinch
    // the band against the ribs as the torso compresses on landing.
    let undercut = smoothstep01((local.z - 0.050) / 0.028);
    let lower = 1.0 + (0.72 + 5.2 * roll * (1.0 - roll)) * smoothstep01(-y / 0.045) * undercut;
    let disp = Vec3::new(
        0.024 * growth * u,
        -sag * lower,
        depth * rounded + if is_outfit { 0.003 } else { 0.0 },
    ) * envelope;
    (disp, envelope)
}

/// What the sliders for breasts, seat and fat do to a place of the skin, and
/// how much of it swings with each breast and each half of the seat.
fn soft_shape(
    p: Vec3,
    lm: &CharacterLandmarks,
    params: &CausalDeformParams,
    is_female: bool,
    is_outfit: bool,
) -> (Vec3, [f32; 4]) {
    let (breast, breast_l, breast_r) = evaluate_breast_field(p, lm, params, is_female, is_outfit);
    let (seat, seat_l, seat_r) = evaluate_glute_hip_field(p, lm, params, is_female, is_outfit);
    let tail = if is_female {
        bust::axillary_tail(p, lm.breast_l_anchor, params)
    } else {
        Vec3::ZERO
    };
    let fat = evaluate_torso_fat(p, lm, params, is_outfit);
    (
        breast + tail + seat + fat,
        [breast_l, breast_r, seat_l, seat_r],
    )
}

/// Evaluates sculpted bilateral breast displacement and physics weights in rest space.
fn evaluate_breast_field(
    p: Vec3,
    lm: &CharacterLandmarks,
    params: &CausalDeformParams,
    is_female: bool,
    is_outfit: bool,
) -> (Vec3, f32, f32) {
    let front_gate = smoothstep01((p.z - 0.004) / 0.060);
    if front_gate <= 1e-4 {
        return (Vec3::ZERO, 0.0, 0.0);
    }

    let side = if p.x < 0.0 { -1.0 } else { 1.0 };
    let eff_size = params.bust_side(side);
    let base_polish = if is_female { 0.014 } else { 0.0 };
    // The Blender base already has anterior relief. Reduce it gradually
    // below canonical size, leaving a shallow pectoral arc over the ribs.
    let reduction = if is_female {
        (-eff_size / 0.90).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let proj_amp = if reduction > 0.0 {
        base_polish - reduction * 0.024
    } else {
        (base_polish + eff_size * 0.046).max(-0.020)
    };
    let fullness = params.bust_fullness.clamp(-0.5, 1.0);
    let ptosis = params.bust_drape();
    let sep_shift = params.bust_separation.clamp(-0.6, 0.6) * 0.014;
    let h_shift = params.bust_height.clamp(-0.5, 0.5) * 0.022 - ptosis * 0.016;

    let mut total_disp = Vec3::ZERO;
    let mut wl = 0.0_f32;
    let mut wr = 0.0_f32;

    let rx =
        (0.078 + eff_size.max(0.0) * 0.024 + 0.012 * params.bust_base_width).clamp(0.064, 0.128);
    let ry_upper = (0.088 + fullness * 0.020 + eff_size.max(0.0) * 0.018).clamp(0.072, 0.128);
    let ry_lower = (0.072 + eff_size.max(0.0) * 0.018).clamp(0.062, 0.108);

    for (side, anchor) in [
        (1.0_f32, lm.breast_l_anchor),
        (-1.0_f32, lm.breast_r_anchor),
    ] {
        let cx = anchor.x + side * (sep_shift + eff_size.max(0.0) * 0.006);
        let cy = anchor.y + h_shift * (1.0 - reduction) - reduction * 0.007;
        let dx = p.x - cx;
        let dy = p.y - cy;

        let ry = if dy >= 0.0 { ry_upper } else { ry_lower };
        let u = dx / rx;
        let v = dy / ry;
        let r = (u * u + v * v).sqrt();
        if r >= 1.55 {
            continue;
        }
        // Broad C2 spherical-teardrop cap (zero pointy cone spike, zero harsh underbust ledge).
        let t = (r / 1.55).clamp(0.0, 1.0);
        let s = 1.0 - t * t;
        let dome = s * s * (1.0 + 0.35 * t * t);
        let lower_frac = smoothstep01((-v + 0.65) / 1.30);
        let pole_weight = (0.82 + fullness * 0.32 + reduction * 0.26) * (1.0 - lower_frac)
            + (1.12 + ptosis * 0.22 - fullness * 0.12) * lower_frac;

        let abs_x = p.x.abs();
        let cleavage_valley = if is_outfit {
            0.84 + 0.16 * smoothstep01(abs_x / 0.055)
        } else {
            // A broad, shallow slope towards the sternum. The volume only
            // reaches full depth past the inner third of the base.
            0.12 + 0.88 * smoothstep01((abs_x - 0.004) / (0.032 + 0.007 * eff_size.max(0.0)))
        };
        let side_gate = if is_outfit {
            smoothstep01((p.x * side + 0.032) / 0.064)
        } else {
            smoothstep01((p.x * side + 0.014) / 0.036)
        };
        let env = dome * front_gate * cleavage_valley * side_gate;
        if env <= 1e-4 {
            continue;
        }

        let growth = eff_size.max(0.0);
        let rounded = 1.0 + growth * 0.29 * t * t;
        let z_disp =
            proj_amp * env * pole_weight * rounded + if is_outfit { 0.002 * env } else { 0.0 };
        let x_spread = eff_size.max(0.0) * 0.014 * env * (dx / rx);
        let medial_pull = if is_outfit {
            0.0
        } else {
            -side * (-params.bust_separation).max(0.0) * 0.008 * env
        };
        let y_drop = -(growth * 0.012 + ptosis * 0.014) * env;

        // Taper motion into the chest wall, sternum and upper attachment. Use the
        // same weights on clothing so the skin cannot outrun it on landing.
        // Keep a full ring on each side of the sternum stationary. Otherwise
        // the coarse mesh interpolates motion through the centre of the suit.
        let medial = smoothstep01((p.x * side - 0.014) / 0.026);
        let depth = smoothstep01((p.z - 0.024) / 0.060);
        let free_pole = 1.0 - 0.55 * smoothstep01(v / 1.1);
        let mut soft_w = dome * medial * depth * free_pole;
        let mut disp = Vec3::new(x_spread + medial_pull, y_drop, z_disp);
        if is_female && growth > 0.25 {
            // Ease into the weight-bearing lower arc at intermediate sizes.
            let mix = smoothstep01((growth - 0.25) / 0.72);
            let (volume, mobility) = full_bust_profile(
                Vec3::new(dx, p.y - anchor.y, p.z),
                growth,
                params,
                is_outfit,
            );
            let shape = volume * (cleavage_valley * side_gate) + Vec3::X * medial_pull;
            disp = disp.lerp(shape, mix);
            soft_w += mix * (mobility * medial - soft_w);
        }
        // Move the lateral tissue and the lower arc independently. Fade out
        // before the sternum, the fixed fold and the upper chest attachment.
        let lateral = (dx / rx).clamp(-1.0, 1.0);
        let base = params.bust_base_width * (1.0 - 0.65 * reduction);
        disp.x += 0.013 * lateral * base * env;
        let lower = params.bust_lower_fullness
            * (1.0 - 0.82 * reduction)
            * env
            * gauss2(lateral, dy + 0.026, 0.78, 0.041);
        disp.y -= 0.006 * lower;
        disp.z += 0.014 * lower;
        // Weight settles outwards as well as down. Fill the lower outer
        // quadrant, where the free edge otherwise turns in too early.
        let outer = growth * env * gauss2(dx * side - 0.052, dy + 0.026, 0.024, 0.034);
        disp += Vec3::new(0.0045 * side, -0.0015, 0.0075) * outer;
        disp.z -= 0.0012 * growth * env;
        if !is_female {
            // The relief of a male chest is modelled, so there is no volume of
            // its own to fill or to move. Both act on the skin over the muscle.
            let upper = 1.0 - lower_frac;
            disp.z += 0.014 * fullness * upper * env;
            disp.y += 0.030 * params.bust_height.clamp(-0.5, 0.5) * env;
        }
        // Raised arms pull the skin over the pectoral muscle upwards.
        disp += bust::arm_pull(side, eff_size, params.arm_raise(side)) * soft_w;
        total_disp += disp;
        if side > 0.0 {
            wl = wl.max(soft_w);
        } else {
            wr = wr.max(soft_w);
        }
    }

    // Only clamp midline crossing when horizontal breast displacement is non-zero.
    if !is_outfit && total_disp.x.abs() > 1e-6 && p.x.abs() > 0.003 {
        let next_x = p.x + total_disp.x;
        if next_x * p.x <= 0.0 || next_x.abs() < 0.003 {
            total_disp.x = p.x.signum() * 0.003 - p.x;
        }
    }

    (total_disp, wl, wr)
}

/// Evaluates sculpted bilateral glute & hip-shelf displacement and smooth C2 physics weights.
fn evaluate_glute_hip_field(
    p: Vec3,
    lm: &CharacterLandmarks,
    params: &CausalDeformParams,
    is_female: bool,
    is_outfit: bool,
) -> (Vec3, f32, f32) {
    let eff_vol = (params.glute_volume + params.body_fat * 0.24).clamp(-0.4, 1.85);
    let base_polish = if is_female { 0.014 } else { 0.0 };
    let z_amp = (base_polish + eff_vol * 0.042).max(-0.020);
    let lift = params.glute_lift.clamp(-0.5, 1.0);
    let width = params.glute_width.clamp(-0.4, 1.0);
    let hip_round = params.hip_roundness.clamp(-0.5, 1.0);

    let mut total_disp = Vec3::ZERO;
    let mut wl = 0.0_f32;
    let mut wr = 0.0_f32;

    let back_gate = smoothstep01((-p.z - 0.004) / 0.056);
    if back_gate > 1e-4 {
        let rx = (0.088 + eff_vol.max(0.0) * 0.018 + width.max(0.0) * 0.014).clamp(0.075, 0.132);
        let ry = (0.105 + eff_vol.max(0.0) * 0.018).clamp(0.088, 0.140);
        for (side, anchor) in [(1.0_f32, lm.glute_l_anchor), (-1.0_f32, lm.glute_r_anchor)] {
            let cx = anchor.x + side * width.max(0.0) * 0.008;
            let cy = anchor.y + lift * 0.022 - eff_vol.max(0.0) * 0.005;
            let dx = p.x - cx;
            let dy = p.y - cy;
            let r = ((dx / rx) * (dx / rx) + (dy / ry) * (dy / ry)).sqrt();
            if r >= 1.55 {
                continue;
            }
            let t = (r / 1.55).clamp(0.0, 1.0);
            let s = 1.0 - t * t;
            // A bell comes to a point as it grows, a cap stays round.
            let full = smoothstep01(eff_vol / 0.7);
            let bell = s * s * (1.0 + 0.30 * t * t);
            let dome = bell + (s.powf(1.4) * (1.0 - 0.06 * full) - bell) * full;
            let cleft = if is_outfit {
                0.38 + 0.62 * smoothstep01(p.x.abs() / 0.032)
            } else {
                0.12 + 0.88 * smoothstep01((p.x.abs() - 0.006) / 0.028)
            };
            let side_gate = smoothstep01((p.x * side + 0.014) / 0.036);
            let env = dome * back_gate * cleft * side_gate;
            if env <= 1e-4 {
                continue;
            }

            // A continuous arc through the apex avoids a step when lifting.
            // Broaden the upper mass toward the outer hip and let the fold
            // curve down into the thigh, with a softer return on loose fabric.
            let upper = smoothstep01(0.5 + dy / (ry * 1.22));
            let shelf = 1.0 + lift * (0.38 * upper - 0.14);
            let u = side * dx / rx;
            let upper_mass =
                params.glute_upper_fullness * gauss2(u - 0.18, dy - 0.055, 0.87, 0.056);
            let fold_y = dy + 0.084 - 0.022 * u * u - 0.012 * u;
            let fold = params.glute_fold * gauss2(u + 0.10, fold_y, 0.74, 0.024);
            let depth = z_amp * shelf + 0.017 * upper_mass
                - 0.014 * fold * if is_outfit { 0.45 } else { 1.0 };
            let z_disp = -depth * env * if is_outfit { 1.02 } else { 1.0 };
            let x_disp = side * (eff_vol.max(0.0) * 0.008 + width * 0.014) * env;
            let y_disp = (lift * 0.016 - eff_vol.max(0.0) * 0.006) * env;
            total_disp += Vec3::new(x_disp, y_disp, z_disp);

            let soft_w = (dome * back_gate * cleft * side_gate).clamp(0.0, 1.0);
            if side > 0.0 {
                wl = wl.max(soft_w);
            } else {
                wr = wr.max(soft_w);
            }
        }
    }

    let torso_gate = smoothstep01((lm.shoulder_x + 0.085 - p.x.abs()) / 0.060);
    // Smooth continuous lateral hip shelf & trochanteric hip-dip fill.
    if p.x.abs() > 0.055 {
        let side = p.x.signum();
        let hip_y = lm.hips_y - 0.025;
        let dip_y = lm.hips_y + 0.055;
        let shelf_g = gauss2(0.0, p.y - hip_y, 1.0, 0.135)
            * smoothstep01((p.x.abs() - 0.065) / 0.075)
            * smoothstep01((0.12 - p.z.abs()) / 0.08);
        let dip_g =
            gauss2(0.0, p.y - dip_y, 1.0, 0.085) * smoothstep01((p.x.abs() - 0.065) / 0.068);
        let fem_hip = if is_female { 0.005 } else { 0.0 };
        total_disp.x += side
            * ((fem_hip + width * 0.016 + params.body_fat * 0.008) * shelf_g
                + hip_round * 0.013 * dip_g)
            * torso_gate;
    }

    // Subtle feminine hourglass waist taper in baseline (only on female canon).
    if is_female {
        let waist_g =
            gauss2(0.0, p.y - lm.waist_y, 1.0, 0.095) * smoothstep01((p.x.abs() - 0.055) / 0.060);
        total_disp.x -= p.x.signum() * 0.006 * waist_g * torso_gate;
    }

    (total_disp, wl, wr)
}

/// Torso adipose. Limbs use the bone-bound pads in fascia.
fn evaluate_torso_fat(
    p: Vec3,
    lm: &CharacterLandmarks,
    params: &CausalDeformParams,
    is_outfit: bool,
) -> Vec3 {
    let mut disp = Vec3::ZERO;
    let x_smooth = (p.x / 0.015).clamp(-1.0, 1.0);

    // Belly dome (rounded anterior projection + gentle downward drape at high volume + lateral wrap).
    let belly_amt = (params.belly_size * 0.105 + params.body_fat * 0.036).max(-0.025);
    if belly_amt.abs() > 1e-4 {
        let navel_y = lm.waist_y - 0.052;
        let front_gate = smoothstep01((p.z + 0.015) / 0.082);
        let g = gauss2(p.x, p.y - navel_y, 0.118, 0.125) * front_gate;
        disp.z += belly_amt * g * if is_outfit { 1.02 } else { 1.0 };
        disp.x += x_smooth * belly_amt * 0.30 * g;
        if belly_amt > 0.045 {
            disp.y -= (belly_amt - 0.045) * 0.24 * g * smoothstep01((navel_y - p.y + 0.06) / 0.12);
        }
    }

    // Waist fat (love handles when > 0, snatched corset taper when < 0).
    let waist_f = (params.waist_fat + params.body_fat * 0.38).clamp(-0.4, 1.3);
    if waist_f.abs() > 1e-4 {
        let wy = lm.waist_y - 0.025;
        let g = gauss2(0.0, p.y - wy, 1.0, 0.085) * smoothstep01((p.x.abs() - 0.045) / 0.065);
        disp.x += x_smooth * waist_f * 0.028 * g;
        disp.z += p.z.signum() * waist_f * 0.012 * g * smoothstep01(p.z.abs() / 0.055);
    }

    disp * smoothstep01((lm.shoulder_x + 0.05 - p.x.abs()) / 0.065)
}

#[inline]
fn euler_xyz_quat(r: Vec3) -> Quat {
    Quat::from_rotation_x(r.x) * Quat::from_rotation_y(r.y) * Quat::from_rotation_z(r.z)
}

/// Applies damped live physics deformation around a rest-space soft-tissue anchor.
fn apply_soft_lobe_transform(p: Vec3, anchor: Vec3, offset: SoftLobeOffset, weight: f32) -> Vec3 {
    if weight <= 1e-4 {
        return p;
    }
    let w = weight.clamp(0.0, 1.0);
    let sy = (1.0 + offset.squash_y * w).clamp(0.84, 1.18);
    let sxz = 1.0 / sy.sqrt();
    let q = euler_xyz_quat(offset.rot_rad * w);
    let rel = p - anchor;
    let scaled = Vec3::new(rel.x * sxz, rel.y * sy, rel.z * sxz);
    anchor + q * scaled + offset.disp_m * w
}

/// Shared rest-space facial expression displacement applied to Body_Canonical and Expression ink.
fn evaluate_face_expr_delta(
    p: Vec3,
    lm: &CharacterLandmarks,
    expr: &ExpressionBlendParams,
    ink_part: InkPartKind,
    jaw_weight: f32,
    edge: f32,
) -> Vec3 {
    let mut d = Vec3::ZERO;
    let side = if p.x >= 0.0 { 1.0_f32 } else { -1.0_f32 };
    let eye_x = if side > 0.0 { lm.eye_l.x } else { lm.eye_r.x };
    let eye_y = lm.eye_l.y;
    if !matches!(ink_part, InkPartKind::Other | InkPartKind::Mouth) {
        match ink_part {
            InkPartKind::BrowL | InkPartKind::BrowR => {
                let side_smooth = (p.x / 0.008).clamp(-1.0, 1.0);
                let t = ((p.x.abs() - 0.014) / 0.044).clamp(0.0, 1.0);
                let dy = expr.brow_inner_y * (1.0 - t)
                    + expr.brow_outer_y * t
                    + if side > 0.0 {
                        expr.brow_asym_y
                    } else {
                        -expr.brow_asym_y * 0.25
                    };
                let dx = -side_smooth * expr.brow_furrow_x * (1.0 - t * 0.55);
                d.x += dx;
                d.y += dy;
                d.z += 0.0006;
            }
            _ => {
                let upper = matches!(ink_part, InkPartKind::UpperLashL | InkPartKind::UpperLashR);
                d += portrait::lid(
                    p,
                    edge,
                    if side > 0.0 { lm.eye_l } else { lm.eye_r },
                    expr,
                    upper,
                );
            }
        }
        return d;
    }

    if ink_part == InkPartKind::Mouth {
        let t = (p.x / lm.mouth_half_w).clamp(-1.0, 1.0);
        let at = t.abs();
        let corner_w = at * at;
        let center_w = (1.0 - at * at).max(0.0);
        let asym = if side > 0.0 {
            expr.mouth_asym_y
        } else {
            -expr.mouth_asym_y * 0.15
        };
        d.x += t * expr.smile_width;
        d.y += corner_w * (expr.smile_corners_y + asym);
        d.y += center_w * (expr.mouth_pout * 0.55 + expr.mouth_open_o * 0.0038);
        d.z += 0.0008 + center_w * expr.mouth_pout * 0.45;
        return d;
    }

    // Body_Canonical:7 vertex displacement (only forward face region above neck!)
    if p.y < lm.head_y - 0.03 || p.z < 0.035 {
        return Vec3::ZERO;
    }

    // 1. Eyebrow & forehead ridge motion
    let blink = if side > 0.0 {
        expr.blink_l
    } else {
        expr.blink_r
    };
    let brow_g = gauss2(p.x - side * 0.035, p.y - lm.brow_y, 0.026, 0.015)
        * (1.0 - blink * (1.0 - smoothstep01((p.y - eye_y - 0.004) / 0.013)));
    if brow_g > 0.02 {
        let side_smooth = (p.x / 0.008).clamp(-1.0, 1.0);
        let t = ((p.x.abs() - 0.014) / 0.044).clamp(0.0, 1.0);
        let dy = expr.brow_inner_y * (1.0 - t)
            + expr.brow_outer_y * t
            + if side > 0.0 {
                expr.brow_asym_y
            } else {
                -expr.brow_asym_y * 0.25
            };
        d.y += dy * brow_g * 0.85;
        d.x += -side_smooth * expr.brow_furrow_x * (1.0 - t * 0.55) * brow_g * 0.80;
    }

    // 2. Eye-wide upper eyelid lift & happy/angry lower-lid squint
    if expr.eye_wide > 1e-4 {
        let g = gauss2(p.x - eye_x, p.y - (eye_y + 0.010), 0.019, 0.010);
        d.y += expr.eye_wide * 0.0044 * g * (1.0 - blink);
    }
    if expr.eye_squint > 1e-4 {
        let g_lo = gauss2(p.x - eye_x, p.y - (eye_y - 0.012), 0.020, 0.010);
        let g_up = gauss2(p.x - eye_x, p.y - (eye_y + 0.010), 0.020, 0.009);
        d.y += expr.eye_squint * (0.0036 * g_lo - 0.0030 * g_up) * (1.0 - blink);
    }

    // 3. Cheek lift for Happy / Wink / Shy
    if expr.smile_corners_y > 1e-4 {
        let g_chk = gauss2(p.x - side * 0.040, p.y - (lm.mouth_y + 0.028), 0.024, 0.020);
        d.y += expr.smile_corners_y * 0.45 * g_chk;
        d.z += expr.smile_corners_y * 0.22 * g_chk;
    }

    // 4. Mouth corners, pout, and O-mouth openness
    let g_mouth = gauss2(p.x, p.y - lm.mouth_y, lm.mouth_half_w * 2.1, 0.022);
    if g_mouth > 0.02 {
        let t = (p.x / lm.mouth_half_w).clamp(-1.0, 1.0);
        let corner_w = t * t;
        let center_w = (1.0 - t * t).max(0.0);
        let asym = if side > 0.0 {
            expr.mouth_asym_y
        } else {
            -expr.mouth_asym_y * 0.15
        };
        // The two lip margins can share the same height. Their skinning
        // weights distinguish the mobile lower margin from the upper lip.
        let opening = 1.0 - 1.55 * smoothstep01((jaw_weight - 0.25) / 0.45);
        d.x += t * expr.smile_width * g_mouth * 0.85;
        d.y += corner_w * (expr.smile_corners_y + asym) * g_mouth * 0.90;
        d.y += center_w * (expr.mouth_open_o * 0.0038 * opening + expr.mouth_pout * 0.45) * g_mouth;
        d.z += center_w * expr.mouth_pout * 0.45 * g_mouth;
    }

    d
}

fn recompute_welded_smooth_normals(
    verts: &mut [EvaluatedVertex],
    indices: &[u32],
    weld_groups: &[u32],
    weld_count: u32,
) {
    let wc = weld_count as usize;
    if wc == 0 || weld_groups.len() != verts.len() {
        return;
    }
    let mut acc = vec![Vec3::ZERO; wc];
    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        let p0 = verts[i0].pos;
        let p1 = verts[i1].pos;
        let p2 = verts[i2].pos;
        let n = (p1 - p0).cross(p2 - p0);
        acc[weld_groups[i0] as usize] += n;
        acc[weld_groups[i1] as usize] += n;
        acc[weld_groups[i2] as usize] += n;
    }
    for n in &mut acc {
        let l = n.length();
        *n = if l > 1e-8 && l.is_finite() {
            *n / l
        } else {
            Vec3::Y
        };
    }
    for (vi, v) in verts.iter_mut().enumerate() {
        v.normal = acc[weld_groups[vi] as usize];
    }
}

#[inline]
fn edge_key(u: u32, v: u32) -> u64 {
    let (a, b) = if u < v { (u, v) } else { (v, u) };
    (u64::from(a) << 32) | u64::from(b)
}

/// Waits for a thread and passes its panic on.
fn joined<T>(work: std::thread::ScopedJoinHandle<T>) -> T {
    match work.join() {
        Ok(done) => done,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// Does the same for every item on that many threads, this one among them.
/// Whichever is free takes the next, the results keep the order of the items.
fn share_out<T: Sync, U: Send>(items: &[T], hands: usize, work: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(item) = items.get(i) else {
                return done;
            };
            done.push((i, work(item)));
        }
    };
    let mut done = std::thread::scope(|scope| {
        let others: Vec<_> = (1..hands.min(items.len()))
            .map(|_| scope.spawn(take))
            .collect();
        let mut done = take();
        done.extend(others.into_iter().flat_map(joined));
        done
    });
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Evaluates the sculpted Blender character strictly along `L1 -> L2 -> L3` with non-inheriting
/// local bone volume scales (`inherit_scale = NONE` semantics), seam-welded smooth normals,
/// female breast/glute sculpting, regional muscle/fat fields, soft-body offsets, and facial expressions.
#[must_use]
pub fn deform_sculpted_character(
    asset: &SculptedCharacterAsset,
    params: &CausalDeformParams,
    detail: MeshDetailLevel,
) -> EvaluatedSculptedCharacter {
    let mut resolved = params.resolved();
    let pull = params.pull();
    if pull > 0. {
        let p = resolved.to_mut();
        let grip = smoothstep01(pull / 0.22);
        p.reach[0] = Reach {
            weight: grip,
            wrist: Vec3::new(-0.12, -0.53, 0.29 + 0.22 * pull),
            elbow: Vec3::new(0.82, -0.5, -0.24),
            turn_deg: 58.,
            bend_deg: 24.,
        };
        p.finger_curl[0] = 0.71 * grip;
    }
    let room = asset.room(&resolved);
    let mut character = evaluate(asset, &resolved, detail, Some(&room));
    if resolved.action.heading != 0.0 {
        character.turn(resolved.action.turn());
    }
    character
}

/// The evaluation itself. Without `room` nothing holds the arms back, and
/// only the surfaces that the room is measured from are built.
fn evaluate(
    asset: &SculptedCharacterAsset,
    params: &CausalDeformParams,
    detail: MeshDetailLevel,
    room: Option<&guard::Room>,
) -> EvaluatedSculptedCharacter {
    let is_female = asset.gender == CharacterGender::Female;
    let lm = &asset.landmarks;
    let mut expr = resolve_expression(params);
    // Drawn lids travel on their own sheet and leave the modelled ones open.
    let drawn_blinks = [expr.blink_l, expr.blink_r];
    if params.design.is_drawn() {
        (expr.blink_l, expr.blink_r) = (0.0, 0.0);
    }

    let Proportions {
        h_scale,
        sh_scale,
        rib_scale,
        waist_scale,
        torso_scale,
        neck_scale,
        upper_arm_s,
        forearm_s,
        hand_s,
        head_wx,
        head_hy,
        head_u: head_uz,
        jaw_wx,
        chin_s,
        taper,
    } = Proportions::new(params);
    let stance::LegShape {
        pelv_scale,
        thigh_s,
        shin_s,
        foot_s,
        stance_in,
        ..
    } = asset.leg_shape(params);

    // 1. Strict non-inheriting L1 bone hierarchy.
    let mut skeleton = Skeleton::solve(asset, params, &expr, room);
    let mut skin_mats = skeleton.mats(asset);

    // Keep the lowest sole at the requested clearance during flight.
    let mut min_sole_y = f32::MAX;
    let mut max_head_y = f32::MIN;
    for sm in &asset.submeshes {
        if sm.layer == SubmeshLayer::L3Body {
            for v in &sm.vertices {
                let p = skin_position(v, &skin_mats);
                min_sole_y = min_sole_y.min(p.y);
                max_head_y = max_head_y.max(p.y);
            }
        }
    }
    let ground_shift_y = if min_sole_y.is_finite() {
        -min_sole_y + params.motion_offset_y.max(0.0)
    } else {
        params.motion_offset_y.max(0.0)
    };
    // A figure stands and walks as high as it did before it lost a limb.
    skeleton.shorten(asset, params);
    skin_mats = skeleton.mats(asset);
    let shift_m = Mat4::from_translation(Vec3::new(0.0, ground_shift_y, 0.0));
    for m in &mut skin_mats {
        *m = shift_m * *m;
    }
    let total_height_m = if max_head_y > min_sole_y {
        max_head_y - min_sole_y
    } else {
        1.68 * h_scale
    };
    let eye_world_y = asset
        .bones
        .iter()
        .position(|b| b.role == BoneRole::EyeL)
        .map_or(total_height_m * 0.918, |ei| {
            skeleton.joints[ei].y + ground_shift_y
        });

    // Strict L1 hash: pure L1 bones & limb presence (zero L2/L3/live-physics leakage!).
    let mut l1_hash = 2_166_136_261_u32;
    for p in &skeleton.still {
        l1_hash = fnv1a_f32(l1_hash, p.x);
        l1_hash = fnv1a_f32(l1_hash, p.y);
        l1_hash = fnv1a_f32(l1_hash, p.z);
    }
    for v in [
        h_scale,
        sh_scale,
        rib_scale,
        waist_scale,
        pelv_scale,
        torso_scale,
        neck_scale,
        upper_arm_s,
        forearm_s,
        hand_s,
        thigh_s,
        shin_s,
        foot_s,
        head_wx,
        head_hy,
        head_uz,
        jaw_wx,
        chin_s,
        stance_in,
        taper,
        params.finger_curl[0],
        params.finger_curl[1],
        params.spine_arch_deg,
        params.hip_tilt_deg,
        params.torso_lean_deg,
    ] {
        l1_hash = fnv1a_f32(l1_hash, v);
    }
    for st in &params.limb_presence {
        l1_hash = fnv1a_f32(l1_hash, *st as u8 as f32);
    }
    // The skull takes the form of the head over it.
    for v in params.head_form() {
        l1_hash = fnv1a_f32(l1_hash, v);
    }

    // Strict L2 hash: seeded from L1 + ALL muscle, fat, breast, glute & soft-tissue offsets.
    let mut l2_hash = l1_hash;
    for v in [
        params.muscle_mass,
        params.chest_muscle,
        params.arm_muscle,
        params.core_muscle,
        params.back_muscle,
        params.leg_muscle,
        params.glute_muscle,
        params.body_fat,
        params.belly_size,
        params.waist_fat,
        params.thigh_fat,
        params.arm_fat,
        params.bust_size,
        params.bust_fullness,
        params.bust_ptosis,
        params.bust_separation,
        params.bust_height,
        params.bust_base_width,
        params.bust_lower_fullness,
        params.bust_tail,
        params.bust_asymmetry,
        params.bust_firmness,
        params.glute_volume,
        params.glute_lift,
        params.glute_width,
        params.glute_upper_fullness,
        params.glute_fold,
        params.hip_roundness,
    ] {
        l2_hash = fnv1a_f32(l2_hash, v);
    }

    // Strict L3 hash: seeded from L2 + ALL external appearance & facial expression params.
    let mut l3_hash = params.linea_hash(params.wardrobe.hash(l2_hash));
    if let Some(closet) = params.closet() {
        l3_hash = closet.hash(l3_hash);
    }
    for v in params.face_pose.values() {
        l3_hash = fnv1a_f32(l3_hash, v);
    }
    for v in [
        params.skin_thickness_mm,
        params.skin_smoothness,
        params.eye_hue_deg,
        params.portrait.compact,
        params.portrait.profile,
        params.portrait.oval,
        params.portrait.taper,
        params.portrait.round_eyes,
        params.portrait.relief,
        params.motif as u8 as f32,
        params.portrait.petals,
        params.portrait.motion,
        f32::from(params.hair_style),
        f32::from(params.outfit_style),
        params.expression_preset as u8 as f32,
        params.expression_intensity,
        params.blink_weight,
        params.jaw_open,
        params.eye_yaw_deg,
        params.eye_pitch_deg,
        params.face.forehead_height,
        params.face.brow_ridge,
        params.face.cheekbone_prominence,
        params.face.cheekbone_height,
        params.face.cheek_fullness,
        params.face.jaw_angle,
        params.face.chin_width,
        params.face.chin_projection,
        params.face.nose_length,
        params.face.nose_projection,
        params.face.nose_bridge_height,
        params.face.nose_bridge_width,
        params.face.nose_bridge_curve,
        params.face.nose_tip_size,
        params.face.nose_tip_upturn,
        params.face.nose_width,
        params.face.nostril_flare,
        params.face.nostril_height,
        params.face.nose_asymmetry,
        params.face.eye_size,
        params.face.eye_spacing,
        params.face.eye_height,
        params.face.eye_depth,
        params.face.eye_slant,
        params.face.eye_openness,
        params.face.eyelid_hood,
        params.face.iris_size,
        params.face.pupil_size,
        params.face.brow_height,
        params.face.brow_arch,
        params.face.brow_tilt,
        params.face.brow_thickness,
        params.face.brow_spacing,
        params.face.brow_length,
        params.face.mouth_width,
        params.face.mouth_height,
        params.face.mouth_protrusion,
        params.face.upper_lip_fullness,
        params.face.lower_lip_fullness,
        params.face.lip_cupids_bow,
        params.face.mouth_corners,
        params.face.ear_size,
        params.face.ear_flare,
        params.face.ear_pointed,
        params.face_detail.freckle_pattern as u8 as f32,
        params.face_detail.freckle_density,
        params.face_detail.freckle_intensity,
        params.face_detail.freckle_size,
        params.face_detail.freckle_spread,
        params.face_detail.freckle_warmth,
        params.face_detail.freckle_seed,
        params.face_detail.mole_preset as u8 as f32,
        params.face_detail.mole_intensity,
        params.face_detail.blush_intensity,
        params.face_detail.nose_blush,
        params.face_detail.under_eye_shade,
        params.face_detail.face_pore_detail,
        params.face_detail.lip_tint_strength,
        params.face_detail.lip_gloss,
        params.face_detail.nose_definition,
        params.face_detail.face_realism_shading,
        params.face_detail.eye_heterochromia_deg,
        params.face_detail.eye_saturation,
    ] {
        l3_hash = fnv1a_f32(l3_hash, v);
    }
    for v in params
        .design
        .values()
        .into_iter()
        .chain(params.hair.values())
    {
        l3_hash = fnv1a_f32(l3_hash, v);
    }
    for c in params
        .skin_color_linear
        .iter()
        .chain(params.hair_color_linear.iter())
        .chain(params.outfit_color_linear.iter())
        .chain(params.face_detail.lip_color_linear.iter())
        .chain(params.face_detail.blush_color_linear.iter())
        .chain(params.face_detail.brow_color_linear.iter())
    {
        l3_hash = fnv1a_f32(l3_hash, *c);
    }

    let thick_m = params.skin_thickness_mm.clamp(0.0, 10.0) * 0.001;
    let poses = asset.fascia.pose(params, &skeleton.turns, &asset.bones);
    let has_soft = params
        .soft_offsets
        .max_delta(&SoftTissueFrameOffsets::default())
        > 1e-6;
    let has_expr = params.expression_preset != FacialExpressionPreset::Neutral
        || params.face_pose != FacePose::default()
        || expr.blink_l > 0.005
        || expr.blink_r > 0.005
        || expr.jaw_open > 0.005;
    let has_face = !params.face.is_neutral();
    let flm = &asset.face_landmarks;
    // Under a drawing the modelled face keeps the form that the drawing was
    // made for.
    let under = params.design.is_drawn().then(|| {
        let mask = couture::visage::Mask::of(params, asset.gender);
        mask.under(params)
    });
    let modelled = under.as_ref().unwrap_or(&params.face);
    let head_map = if params.portrait != PortraitStyle::default() {
        asset
            .bones
            .iter()
            .position(|b| b.role == BoneRole::Head)
            .map(|i| stylize::HeadMap::new(skin_mats[i], flm, params, modelled, &expr))
    } else {
        None
    };
    let eye_world_y = eye_world_y + head_map.as_ref().map_or(0., stylize::HeadMap::eye_offset);
    let jaw_index = asset.jaw();
    let head_mat = asset
        .bones
        .iter()
        .position(|b| b.role == BoneRole::Head)
        .map(|i| skin_mats[i]);
    let drawn_face = if params.design.drawn {
        let share = couture::visage::Visage::share(params);
        asset
            .visage()
            .zip(head_mat)
            .map(|(visage, head)| (visage, head, share))
    } else {
        None
    };
    let adult_face = if params.design.adult && !params.design.drawn {
        asset.adult().zip(head_mat)
    } else {
        None
    };
    let reshaped = drawn_face
        .map(|(visage, head, _)| (visage, head))
        .or(adult_face)
        .filter(|(visage, _)| visage.is_reshaped(params));

    let mut out_submeshes = Vec::with_capacity(asset.submeshes.len());
    let mut tails = Vec::new();
    let hair = room.zip(head_mat).and_then(|(room, head)| {
        let tress = asset.tress(params)?;
        let worn = (&tress, room);
        Some(hair::grow(
            asset,
            params,
            &skeleton,
            worn,
            head,
            ground_shift_y,
        ))
    });
    let delta_rot = skeleton.turns;

    // Rotate around the sculpted volume. A fixed rig pivot would amplify motion
    // again as the projection slider increases.
    let bust_size = params.bust_side(1.0).max(params.bust_side(-1.0));
    let drape = params.bust_drape();
    let pivot = |a: Vec3, side: f32| {
        let bust_size = params.bust_side(side);
        a + Vec3::new(
            side * (params.bust_separation * 0.014 + bust_size.max(0.0) * 0.006),
            params.bust_height * 0.022 - drape * 0.02 - bust_size.max(0.0) * 0.009,
            bust_size * 0.034 + if is_female { 0.018 } else { 0.0 },
        )
    };
    let breast_l = pivot(lm.breast_l_anchor, 1.0);
    let breast_r = pivot(lm.breast_r_anchor, -1.0);

    let form = inner::carry::Form {
        head: head_mat.unwrap_or(Mat4::IDENTITY),
        is_plain: adult_face.is_none(),
        map: head_map.as_ref(),
    };
    let inner = std::thread::scope(|scope| {
        let bare = room.map(|_| scope.spawn(|| asset.bare(&skin_mats, params)));
        let mut filled = None;
        for (mesh, sm) in asset.submeshes.iter().enumerate() {
            if room.is_none() && sm.layer != SubmeshLayer::L3Body {
                continue;
            }
            match sm.layer {
                SubmeshLayer::L1Skeleton | SubmeshLayer::L2Muscle | SubmeshLayer::L2Adipose => {
                    continue
                }
                SubmeshLayer::L3OutfitAthletic
                    if params.outfit_style != 1 || asset.sportswear.is_some() =>
                {
                    continue
                }
                // The suit is cut from the skin like all other clothes.
                SubmeshLayer::L3OutfitTunic => continue,
                SubmeshLayer::L3Eyes if params.design.is_drawn() => continue,
                // Eyes, brows and the mouth are drawn anew.
                SubmeshLayer::L3FaceDetail if params.design.is_drawn() => continue,
                SubmeshLayer::L3Body if params.design.is_drawn() && sm.material_id == 8 => continue,
                _ => {}
            }

            let is_body = sm.layer == SubmeshLayer::L3Body;
            let is_outfit = matches!(
                sm.layer,
                SubmeshLayer::L3OutfitAthletic | SubmeshLayer::L3OutfitTunic
            );
            let will_subdiv = is_body
                && sm.material_id == 7
                && !sm.quads.is_empty()
                && detail != MeshDetailLevel::Draft;
            let is_body_or_outfit = is_body || is_outfit;
            let is_ink_brows = sm.layer == SubmeshLayer::L3FaceDetail && sm.material_id == 10;
            let is_ink_mouth = sm.layer == SubmeshLayer::L3FaceDetail && sm.material_id == 15;
            let is_teeth_tongue = sm.layer == SubmeshLayer::L3FaceDetail
                && (sm.material_id == 16 || sm.material_id == 17);
            let is_eye = sm.layer == SubmeshLayer::L3Eyes;
            let iris = portrait::is_iris(sm);
            let is_right_eye = is_eye && sm.rest_centroid.x < 0.0;

            let needs_blink =
                is_body && sm.material_id == 7 && (expr.blink_l > 0.005 || expr.blink_r > 0.005);

            let transfer = asset.fascia.transfer(mesh, &poses, params);
            // The second layer is laid under the skin once that is in its pose.
            // This is what the sliders do to the skin before it.
            let mut ease = inner::Ease::default();

            let col = material_base_color(sm.material_id, params, is_right_eye);
            let layer_id = layer_to_shader_id(sm.layer);
            let pid = part_id_for_layer(sm.layer, sm.limb_slot);

            // Ways of the skin at rest that bones and muscles go along with.
            let mut sculpted: Vec<Vec3> = Vec::new();
            let mut base_pos: Vec<Vec3> = if needs_blink
                || has_expr
                || is_body_or_outfit
                || (has_face && (is_eye || is_ink_brows || is_ink_mouth || is_teeth_tongue))
            {
                sm.vertices.iter().map(|v| v.pos).collect()
            } else {
                Vec::new()
            };

            if !base_pos.is_empty() {
                // 2. Split L/R Blink shape key deltas on Body_Canonical (enables Wink!)
                if needs_blink {
                    for (blink, deltas) in
                        [(expr.blink_l, &sm.blink_l), (expr.blink_r, &sm.blink_r)]
                    {
                        if blink <= 0.005 {
                            continue;
                        }
                        // At full closure, overlap the margins slightly to keep
                        // the moving cheek and raised brow from opening a slit.
                        // Follow the authored arc in depth as well. Moving in Y
                        // alone lets the raised catchlight pierce the closed lid.
                        let close = smoothstep01((blink - 0.8) * 5.0);
                        for &(vi, mut delta) in deltas {
                            if let Some(p) = base_pos.get_mut(vi as usize) {
                                delta.z += 0.00048 * close * smoothstep01(delta.y.abs() / 0.006);
                                delta.y *= 1.0 + 0.10 * close;
                                *p += delta * blink;
                            }
                        }
                    }
                }

                // 2.5. Geometric Facial Anatomy Sculpting (before expressions & skinning)
                if has_face || params.design.drawn {
                    if is_body && sm.material_id == 7 {
                        let form = couture::visage::form(modelled);
                        if room.is_some() && !form.is_neutral() {
                            let way = |p: &Vec3| evaluate_body_face_sculpt(*p, 0.0, flm, &form);
                            sculpted = base_pos.iter().map(way).collect();
                        }
                        for (i, p) in base_pos.iter_mut().enumerate() {
                            let ew = if will_subdiv {
                                0.0
                            } else {
                                sm.ear_mask.get(i).copied().unwrap_or(0.0)
                            };
                            *p += evaluate_body_face_sculpt(*p, ew, flm, modelled);
                        }
                    } else if iris {
                        let eye = if is_right_eye { flm.eye_r } else { flm.eye_l };
                        for (p, v) in base_pos.iter_mut().zip(&sm.vertices) {
                            *p = portrait::cornea(
                                v,
                                eye,
                                flm.eye_radius,
                                &params.face,
                                sm.material_id == 14,
                            );
                        }
                    } else if is_eye {
                        let is_left = !is_right_eye;
                        for p in &mut base_pos {
                            *p += eyeball_shape(*p, sm.material_id, is_left, flm, &params.face);
                        }
                    } else if is_ink_brows || is_ink_mouth {
                        for (i, p) in base_pos.iter_mut().enumerate() {
                            let kind = sm.ink_parts.get(i).copied().unwrap_or(InkPartKind::Other);
                            let bdy = sm.brow_spine_dy.get(i).copied().unwrap_or(0.0);
                            *p += evaluate_ink_face_sculpt(*p, kind, bdy, flm, &params.face);
                        }
                    } else if is_teeth_tongue {
                        for p in &mut base_pos {
                            *p += evaluate_teeth_tongue_sculpt(*p, flm, &params.face);
                        }
                    }
                }

                // 3. Facial Expression morphs on Body_Canonical and Expression ink
                if has_expr && ((is_body && sm.material_id == 7) || is_ink_brows || is_ink_mouth) {
                    for (i, p) in base_pos.iter_mut().enumerate() {
                        let kind = sm.ink_parts.get(i).copied().unwrap_or(InkPartKind::Other);
                        let v = &sm.vertices[i];
                        let jaw_weight = if (p.y - lm.mouth_y).abs() < 0.045 && p.z > 0.035 {
                            v.joints
                                .iter()
                                .zip(v.weights)
                                .find_map(|(&j, w)| (Some(j as usize) == jaw_index).then_some(w))
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        *p += evaluate_face_expr_delta(*p, lm, &expr, kind, jaw_weight, v.aux[2]);
                    }
                }

                // 3.5. The drawn adult face. Expressions and the sliders of
                // the mouth above are measured on the modelled one and travel
                // with it.
                if let Some((visage, _)) = adult_face {
                    if is_body && sm.material_id == 7 {
                        for (i, p) in base_pos.iter_mut().enumerate() {
                            *p += visage.offset(i);
                        }
                    }
                }

                // 4. Rest-space L2 anatomical sculpting + live soft-body physics!
                let fills = is_body && sm.material_id == 7;
                if is_body_or_outfit {
                    let damp_outfit = if is_outfit { 0.86 } else { 1.0 };
                    for (i, p) in base_pos.iter_mut().enumerate() {
                        let v = &sm.vertices[i];
                        let (soft, [bwl, bwr, gwl, gwr]) =
                            soft_shape(*p, lm, params, is_female, is_outfit);
                        let relief = transfer.get(i).map_or(0.0, |r| r.expansion);
                        if fills {
                            ease.moved.push(-*p);
                        }
                        *p += soft + v.normal * relief;

                        if has_soft {
                            let still = *p;
                            if bwl > 1e-4 {
                                *p = apply_soft_lobe_transform(
                                    *p,
                                    breast_l,
                                    params.soft_offsets.breast_l,
                                    bwl,
                                );
                            }
                            if bwr > 1e-4 {
                                *p = apply_soft_lobe_transform(
                                    *p,
                                    breast_r,
                                    params.soft_offsets.breast_r,
                                    bwr,
                                );
                            }
                            if gwl > 1e-4 {
                                *p = apply_soft_lobe_transform(
                                    *p,
                                    lm.glute_l_anchor,
                                    params.soft_offsets.glute_l,
                                    gwl * damp_outfit,
                                );
                            }
                            if gwr > 1e-4 {
                                *p = apply_soft_lobe_transform(
                                    *p,
                                    lm.glute_r_anchor,
                                    params.soft_offsets.glute_r,
                                    gwr * damp_outfit,
                                );
                            }
                            if fills {
                                ease.swung.push(*p - still);
                            }
                        }

                        // Skin thickness & outfit ease applied cleanly along rest normal (smooth normals recomputed below!)
                        // The skin itself gets its own once the layers under it know their place.
                        if !fills {
                            let ease = if is_outfit { 0.0055 } else { 0.0 };
                            *p += v.normal * (thick_m * v.aux[0] + ease);
                        }
                    }
                }
            }

            if is_body && sm.material_id == 7 && is_female {
                relax_lower_pole(&mut base_pos, &asset.lower_pole, bust_size);
            }
            if is_body && sm.material_id == 7 {
                // The muscles under it know nothing of the way the skin evens them.
                let even = fascia::evened(params.skin_smoothness);
                let shown = transfer.iter().map(|r| r.imprint);
                for (((moved, p), v), shown) in ease
                    .moved
                    .iter_mut()
                    .zip(&base_pos)
                    .zip(&sm.vertices)
                    .zip(shown)
                {
                    *moved += *p - v.normal * (shown * even);
                }
                ease.imprint = transfer.iter().map(|r| r.imprint).collect();
                ease.growth = asset.fascia.growth(mesh, &poses);
                asset.inner.support(sm, &ease, even, &mut base_pos);
                for (p, v) in base_pos.iter_mut().zip(&sm.vertices) {
                    *p += v.normal * (thick_m * v.aux[0]);
                }
            }
            let iris_color = if iris {
                material_base_color(12, params, is_right_eye)
            } else {
                col
            };
            // Skin deformed rest positions into world space.
            let mut eval_verts = Vec::with_capacity(sm.vertices.len());
            let use_custom_bp = !base_pos.is_empty();
            for (i, v) in sm.vertices.iter().enumerate() {
                let bp = if use_custom_bp { base_pos[i] } else { v.pos };
                let normal = if iris && has_face {
                    let center = if is_right_eye { flm.eye_r } else { flm.eye_l };
                    (bp - center).normalize_or_zero()
                } else {
                    v.normal
                };
                let (wp, mut wn) = skin_pos_nor(bp, normal, v, &skin_mats);
                let nl = wn.length();
                wn = if nl > 1e-6 && nl.is_finite() {
                    wn / nl
                } else {
                    Vec3::Y
                };

                let mut v_col = col;
                if is_body && sm.material_id == 7 {
                    let mut c = asset.complexion[i];
                    if params.design.is_drawn() {
                        // Flat paint keeps only a trace of the living pigment.
                        let face = smoothstep01((v.aux[1] - 0.05) / 0.4);
                        c = c.lerp(Vec3::ONE, 0.72 + 0.28 * face);
                    }
                    for (val, tint) in v_col.iter_mut().zip(c.to_array()) {
                        *val *= tint;
                    }
                }
                if iris {
                    v_col = portrait::eye_color(
                        v,
                        sm.material_id,
                        iris_color,
                        params.portrait.petals,
                        params.motif,
                    );
                }
                if is_teeth_tongue && sm.material_id == 16 && sm.name.contains("Teeth_Lower") {
                    v_col = [0.25, 0.135, 0.145, 1.0];
                }
                if is_ink_brows {
                    let at = (v.pos.x.abs() - lm.eye_l.x.abs()) / 0.0195;
                    match sm.ink_parts[i] {
                        InkPartKind::BrowL | InkPartKind::BrowR => {
                            v_col = params.face_detail.brow_color_linear;
                            let soft = smoothstep01((-at - 0.47) / 0.76);
                            for (c, skin) in v_col[..3].iter_mut().zip(params.skin_color_linear) {
                                *c += (skin - *c) * soft * 0.24;
                            }
                        }
                        InkPartKind::UpperLashL | InkPartKind::UpperLashR => {
                            let red = smoothstep01((at - 0.52) / 0.64);
                            v_col = [
                                0.016 + 0.067 * red,
                                0.007 + 0.008 * red,
                                0.026 + 0.016 * red,
                                1.0,
                            ];
                        }
                        InkPartKind::LowerLashL | InkPartKind::LowerLashR => {
                            let fade = smoothstep01((0.88 - at) / 1.75);
                            v_col = [
                                0.086 + 0.28 * fade,
                                0.026 + 0.092 * fade,
                                0.046 + 0.087 * fade,
                                1.0,
                            ];
                            if v.aux[3] > 0.0 {
                                let blink = if v.pos.x > 0.0 {
                                    expr.blink_l
                                } else {
                                    expr.blink_r
                                };
                                let light = v.aux[3] * (1.0 - smoothstep01(blink));
                                for (c, highlight) in v_col[..3].iter_mut().zip([1.18, 0.86, 0.79])
                                {
                                    *c += (highlight - *c) * light;
                                }
                            }
                        }
                        _ => {}
                    }
                }

                let (uv, face) = match adult_face {
                    Some((visage, _)) if is_body && sm.material_id == 7 => visage.repaint(i, v.uv),
                    _ => (v.uv, v.aux[1]),
                };
                eval_verts.push(EvaluatedVertex {
                    pos: wp,
                    normal: wn,
                    uv,
                    color: v_col,
                    layer_id,
                    material_id: sm.material_id,
                    face_mask: if iris && sm.material_id != 14 {
                        if sm.material_id == 10 {
                            -1. - params.portrait.petals - 2. * (params.motif as u8 as f32)
                        } else {
                            params.portrait.petals
                        }
                    } else {
                        face
                    },
                    tension: transfer.get(i).map_or(0.0, |r| r.tension),
                    part_id: pid,
                });
            }

            if is_body_or_outfit {
                let push = |i: usize, by: Vec3| eval_verts[i].pos += by;
                asset.fascia.restore_joints(
                    mesh,
                    &base_pos,
                    &asset.bones,
                    &delta_rot,
                    h_scale,
                    push,
                );
            }
            let mut domes = Vec::new();
            if is_body && sm.material_id == 7 {
                for (_, end) in asset.ends(params.limb_presence) {
                    let (dome, bent) =
                        end.close(delta_rot[end.lead], |i| eval_verts[i as usize].pos);
                    for (i, p) in bent {
                        eval_verts[i as usize].pos = p;
                    }
                    domes.push(dome);
                }
            }

            // Tailor the collar on the posed control cage before any portrait
            // edits. Refining the jaw can otherwise pull on neighbouring neck rows.
            if is_body
                && sm.material_id == 7
                && ((is_female
                    && (params.outfit_style == CausalDeformParams::ASTRA
                        || params.wardrobe.pieces.contains(&true)))
                    || params.wardrobe.hands.iter().any(|h| h.active()))
            {
                for piece in astra::build(asset, sm, &eval_verts, &skin_mats, params, h_scale) {
                    out_submeshes.push(piece);
                }
            }

            if let Some(map) = &head_map {
                if is_body || is_eye || sm.layer == SubmeshLayer::L3FaceDetail {
                    for (vertex, rest) in eval_verts.iter_mut().zip(&sm.vertices) {
                        let weight = if is_body { map.share(rest.pos.y) } else { 1. };
                        if weight > 0. {
                            vertex.pos = vertex.pos.lerp(map.map(vertex.pos, !is_eye), weight);
                        }
                    }
                }
            }

            // What the drawing of the face does to the skin from here on, and
            // what the sliders have done to it, the layers under it take over.
            let is_skin = room.is_some() && is_body && sm.material_id == 7;
            let drawn_over = params.portrait.profile > 0.
                || form.is_plain
                || reshaped.is_some()
                || !sculpted.is_empty();
            let mapped: Vec<Vec3> = if is_skin && drawn_over {
                eval_verts.iter().map(|v| v.pos).collect()
            } else {
                Vec::new()
            };
            if is_body && sm.material_id == 7 && params.portrait.profile > 0. {
                profile::fair(
                    &mut eval_verts,
                    &asset.face_rings,
                    params.portrait.profile.min(1.),
                );
            }

            if let Some((visage, head, share)) = drawn_face {
                if is_body && sm.material_id == 7 {
                    visage.apply(&mut eval_verts, head, share);
                }
            }
            if let Some((visage, head)) = reshaped {
                if is_body && sm.material_id == 7 {
                    visage.reshape(&mut eval_verts, head, params);
                }
            }
            if is_skin {
                // The inner layers fill the head of an adult mannequin.
                let ways = eval_verts.iter().zip(&mapped).zip(&asset.inner.carry.plain);
                let ways = ways.enumerate().map(|(i, ((v, mapped), plain))| {
                    let plain = if form.is_plain { *plain } else { Vec3::ZERO };
                    let sculpted = sculpted.get(i).copied().unwrap_or_default();
                    v.pos - *mapped + form.head.transform_vector3(sculpted - plain)
                });
                let body = inner::Body {
                    skin: mesh,
                    ease,
                    form,
                    drawn: ways.collect(),
                    loads: &poses,
                    mats: &skin_mats,
                    turns: &delta_rot,
                    scale: h_scale,
                };
                filled = Some(scope.spawn(move || (asset.fill(&body, params), body.drawn)));
            }
            let finished = drawn_face.map(|(v, head, _)| (v, head)).or(adult_face);
            let looks = room.is_some() && is_body && sm.material_id == 7;
            let finished = finished.filter(|_| looks);
            if let Some((visage, head)) = finished {
                let socket =
                    couture::eyes::Socket::carve(&mut eval_verts, head, asset, params, visage);
                let eyes = couture::eyes::draw(&socket, params, &expr, drawn_blinks);
                for piece in eyes {
                    out_submeshes.push(piece);
                }
            }

            // Seam-welded smooth area-weighted normal recomputation for deformed body, adipose, muscle, outfit!
            if !will_subdiv && sm.weld_group_count > 0 && use_custom_bp {
                recompute_welded_smooth_normals(
                    &mut eval_verts,
                    &sm.indices,
                    &sm.seam_weld_groups,
                    sm.weld_group_count,
                );
            }

            let (mut final_verts, mut final_indices) = if will_subdiv {
                let f = &params.face;
                let ears = if f.ear_size.abs() + f.ear_flare.abs() + f.ear_pointed.abs() > 1e-4
                    && !sm.ear_mask.is_empty()
                {
                    asset
                        .bones
                        .iter()
                        .position(|b| b.role == BoneRole::Head)
                        .map(|i| (flm, f, skin_mats[i]))
                } else {
                    None
                };
                let relief = surface::Relief {
                    canon: &asset.canon,
                    strength: params.definition(),
                    calm: &asset.calm(params),
                };
                let indices = asset.surface.refine(
                    &mut eval_verts,
                    sm,
                    &asset.landmarks,
                    detail,
                    relief,
                    ears,
                );
                (eval_verts, indices)
            } else {
                (eval_verts, sm.indices.clone())
            };
            for dome in &domes {
                dome.polish(&mut final_verts);
            }

            let mouth =
                finished
                    .filter(|(visage, _)| visage.rim.is_found())
                    .map(|(visage, head)| {
                        let lm = &asset.landmarks;
                        let cut = asset.surface.cut(sm, lm, detail, &visage.rim);
                        final_indices.clone_from(&cut.indices);
                        let teeth = params.design.teeth;
                        visage.rim.draw(&final_verts, &cut.ring, head, teeth)
                    });

            let mut atlas = None;
            if is_body && sm.material_id == 7 {
                // Each pattern is fitted to the posed control vertices, which
                // retain their indices through both refinement passes.
                let painted = is_female && params.painted_cut();
                let model = astra::Fitting {
                    asset,
                    skin: sm,
                    posed: &final_verts,
                    mats: &skin_mats,
                    scale: 0.001 * h_scale,
                };
                let mut pieces: Vec<_> =
                    couture::tailor::ties(&model, params).into_iter().collect();
                pieces.extend(mouth);
                if painted {
                    if params.wears(atelier::Garment::Skirt) {
                        tails = couture::tailor::tail_chains(&model, params);
                    }
                    pieces.extend(asset.slip.iter().map(|panel| panel.paint(&final_verts)));
                    pieces.extend(couture::tailor::dress(&model, params));
                }
                if let Some(fitted) = linea::dress(&model, params, room.is_some()) {
                    pieces.extend(fitted.clothes);
                    atlas = fitted.patch;
                    if room.is_some() {
                        let rim = finished.map(|(v, _)| &v.rim).filter(|rim| rim.is_found());
                        final_indices =
                            asset
                                .surface
                                .open(sm, &asset.landmarks, detail, rim, &fitted.hidden);
                    }
                }
                if let Some(dressed) = couture::closet::dress(&model, params) {
                    pieces.extend(dressed.pieces);
                    tails = dressed.chains;
                    // The room for the arms is measured from the whole body.
                    if room.is_some() {
                        let rim = finished.map(|(visage, _)| &visage.rim);
                        let rim = rim.filter(|rim| rim.is_found());
                        let lm = &asset.landmarks;
                        final_indices = asset.surface.open(sm, lm, detail, rim, &dressed.covered);
                    }
                }
                for piece in pieces {
                    out_submeshes.push(piece);
                }
                let panels: &[underwear::Panel] = match params.outfit_style {
                    _ if painted => &[],
                    CausalDeformParams::BLACK_UNDERWEAR => {
                        asset.underwear.as_ref().map_or(&[], |set| set.as_slice())
                    }
                    1 | CausalDeformParams::COUTURE => asset.sportswear.as_slice(),
                    2 => {
                        let suit = asset.suit.get_or_init(|| couture::closet::suit(asset));
                        suit.as_slice()
                    }
                    _ => &[],
                };
                for panel in panels {
                    let piece = panel.fit(&final_verts, params.outfit_color_linear);
                    out_submeshes.push(piece);
                }
            }

            out_submeshes.push(EvaluatedSculptedSubmesh {
                name: sm.name.clone(),
                layer: sm.layer,
                material_id: sm.material_id,
                vertices: final_verts,
                indices: final_indices,
            });
            out_submeshes.extend(atlas);
        }

        let mut inner = bare.map(joined).unwrap_or_default();
        if let Some((pieces, drawn)) = filled.map(joined) {
            asset
                .inner
                .carry
                .along(&form, &drawn, &skin_mats, &mut inner);
            inner.extend(pieces);
        }
        inner
    });
    out_submeshes.splice(0..0, inner);

    // Hair comes last, it lies on everything else.
    if let Some(hair) = hair {
        let is_skin = |s: &&EvaluatedSculptedSubmesh| {
            s.layer == SubmeshLayer::L3Body && s.material_id == 7 && !s.name.starts_with("Drawn")
        };
        let skin = out_submeshes.iter().find(is_skin);
        let skin = skin.map_or(&[][..], |s| s.vertices.as_slice());
        let sex = if is_female { "F" } else { "M" };
        let piece = hair.lie_on(skin, format!("{sex} | Hair_Sculpted:{}", hair::PAINTED));
        out_submeshes.insert(0, piece);
    }

    EvaluatedSculptedCharacter {
        hand_focus: std::array::from_fn(|i| {
            if params.limb_presence[i] != LimbState::Full {
                return None;
            }
            let name = atelier::Digit::Middle.bone(i == 1);
            let index = asset.bones.iter().position(|b| b.name == name)?;
            let joint = &asset.bones[index];
            Some(skin_mats[index].transform_point3(joint.head_rest.lerp(joint.tail_rest, 0.28)))
        }),
        total_tris: out_submeshes.iter().map(|sm| sm.indices.len() / 3).sum(),
        total_verts: out_submeshes.iter().map(|sm| sm.vertices.len()).sum(),
        submeshes: out_submeshes,
        causal_hashes: CausalHashes {
            l1: l1_hash,
            l2: l2_hash,
            l3: l3_hash,
        },
        total_height_m,
        min_sole_y: params.motion_offset_y.max(0.0),
        eye_world_y,
        pose: PosedRig {
            mats: skin_mats,
            tails,
        },
    }
}

fn skin_position(v: &SculptedVertex, skin_mats: &[Mat4]) -> Vec3 {
    let mut p = Vec3::ZERO;
    for k in 0..4 {
        let w = v.weights[k];
        if w > 0.0 {
            let ji = (v.joints[k] as usize).min(skin_mats.len().saturating_sub(1));
            p += skin_mats[ji].transform_point3(v.pos) * w;
        }
    }
    p
}

fn skin_pos_nor(bp: Vec3, bn: Vec3, v: &SculptedVertex, skin_mats: &[Mat4]) -> (Vec3, Vec3) {
    let mut p = Vec3::ZERO;
    let mut n = Vec3::ZERO;
    let mut w_sum = 0.0;
    for k in 0..4 {
        let w = v.weights[k];
        if w > 0.0 {
            let ji = (v.joints[k] as usize).min(skin_mats.len().saturating_sub(1));
            let m = skin_mats[ji];
            p += m.transform_point3(bp) * w;
            n += m.transform_vector3(bn) * w;
            w_sum += w;
        }
    }
    if w_sum > 1e-5 {
        (p / w_sum, n / w_sum)
    } else {
        (bp, bn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Leg length at which a figure stands as high as in the file, for tests
    /// that name places by their height.
    const LEGS_OF_THE_FILE: f32 = -0.05;

    fn asset_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("characters")
            .join(name)
    }

    /// The mannequin of a file, shared by all tests.
    fn loaded(name: &str) -> &'static SculptedCharacterAsset {
        super::couture::tests::asset(name.trim_end_matches("_canon.abcs"))
    }

    #[test]
    fn femoris_belongs_to_the_leg_even_when_an_arm_is_absent() {
        let asset = loaded("female_canon.abcs");
        for (side, slot) in [(".L", 3), (".R", 4)] {
            let m = asset
                .submeshes
                .iter()
                .find(|m| m.name.contains(&format!("BicepsFemoris{side}")))
                .unwrap();
            assert_eq!((m.muscle_region, m.limb_slot), (MuscleRegion::Leg, slot));
        }
    }

    #[test]
    fn right_elbow_load_reaches_skin_without_loading_the_left_arm_or_legs() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            let mut params = CausalDeformParams::default();
            params.action.elbow[1] = 105.0;
            let ch = deform_sculpted_character(asset, &params, MeshDetailLevel::Standard);
            let peak = |material: u8, side: f32| {
                ch.submeshes
                    .iter()
                    .filter(|m| m.material_id == material)
                    .flat_map(|m| &m.vertices)
                    .filter(|v| v.pos.x * side > 0.13 && v.pos.y > 1.0)
                    .map(|v| v.tension)
                    .fold(0.0_f32, f32::max)
            };
            for id in [3, 7] {
                assert!(
                    peak(id, -1.0) > 0.36,
                    "{name} material {id}: {}",
                    peak(id, -1.0)
                );
                assert!(peak(id, 1.0) < 0.01);
            }
            assert!(ch
                .submeshes
                .iter()
                .filter(|m| m.material_id == 3)
                .flat_map(|m| &m.vertices)
                .filter(|v| v.pos.y < 0.70)
                .all(|v| v.tension < 0.01));
        }
    }

    #[test]
    fn whole_body_strength_leaves_face_and_digits_alone() {
        let asset = loaded("female_canon.abcs");
        let eval = |muscle_mass| {
            deform_sculpted_character(
                asset,
                &CausalDeformParams {
                    muscle_mass,
                    ..Default::default()
                },
                MeshDetailLevel::Standard,
            )
        };
        let base = eval(0.0);
        let strong = eval(1.0);
        let body = |ch: &EvaluatedSculptedCharacter| {
            ch.submeshes
                .iter()
                .position(|m| m.material_id == 7)
                .unwrap()
        };
        let mut fixed_delta = 0.0_f32;
        let mut active_delta = 0.0_f32;
        for (v, w) in base.submeshes[body(&base)]
            .vertices
            .iter()
            .zip(&strong.submeshes[body(&strong)].vertices)
        {
            let diff = v.pos.distance(w.pos);
            if v.pos.y > 1.51 || v.pos.y < 0.08 || v.pos.x.abs() > 0.408 {
                fixed_delta = fixed_delta.max(diff);
            } else {
                active_delta = active_delta.max(diff);
            }
        }
        assert!(fixed_delta < 0.00005, "drift {} mm", fixed_delta * 1000.0);
        assert!(active_delta > 0.003);
    }

    #[test]
    fn skin_filters_relief_and_clothes_follow_without_moving_bones_or_muscle() {
        let asset = loaded("female_canon.abcs");
        let eval = |fat, smooth, arm, chest| {
            deform_sculpted_character(
                asset,
                &CausalDeformParams {
                    body_fat: fat,
                    skin_smoothness: smooth,
                    arm_muscle: arm,
                    chest_muscle: chest,
                    outfit_style: CausalDeformParams::BLACK_UNDERWEAR,
                    ..Default::default()
                },
                MeshDetailLevel::Standard,
            )
        };
        let delta =
            |a: &EvaluatedSculptedCharacter, b: &EvaluatedSculptedCharacter, material: u8| {
                a.submeshes
                    .iter()
                    .zip(&b.submeshes)
                    .filter(|(m, _)| m.material_id == material)
                    .flat_map(|(l, r)| l.vertices.iter().zip(&r.vertices))
                    .map(|(v, w)| v.pos.distance(w.pos))
                    .fold(0.0_f32, f32::max)
            };
        let slim = eval(0.0, 0.0, 0.0, 0.0);
        let strong = eval(0.0, 0.0, 1.0, 0.0);
        let smooth = eval(0.0, 1.0, 1.0, 0.0);
        let padded = eval(0.95, 0.0, 0.0, 0.0);
        let covered = eval(0.95, 0.0, 1.0, 0.0);
        let pecs = eval(0.0, 0.0, 0.0, 1.0);
        let imprint = delta(&slim, &strong, 7);
        assert!(imprint > 0.003);
        assert!(delta(&slim, &smooth, 7) < 0.8 * imprint);
        assert!(delta(&padded, &covered, 7) < 0.6 * imprint);
        assert!(delta(&strong, &smooth, 3) < 1e-6 && delta(&strong, &covered, 3) < 1e-6);
        assert!(delta(&strong, &smooth, 6) < 1e-6);
        assert!(delta(&slim, &pecs, 0) < 1e-6);
        for material in [3, 6, 7, 19] {
            assert!(
                delta(&slim, &pecs, material) > 0.0005,
                "missing pectoral support for {material}"
            );
        }
    }

    #[test]
    fn reject_indices_outside_the_control_mesh_before_building_the_surface() {
        for (triangles, quads) in [(3u32, 0u32), (0, 1)] {
            let mut data = b"ABCS".to_vec();
            data.extend(ABCS_VERSION.to_le_bytes());
            data.push(0);
            data.extend(0u32.to_le_bytes());
            data.extend(1u32.to_le_bytes());
            data.extend([1, 0, b'X', 3, 7, 0, 0]);
            for count in [0, triangles, quads, 0, 0] {
                data.extend(count.to_le_bytes());
            }
            data.resize(data.len() + (triangles + quads * 4) as usize * 4, 0);
            assert!(
                matches!(SculptedCharacterAsset::load_from_bytes(&data),Err(AssetLoadError::InvalidIndex(name)) if name=="X")
            );
        }
    }

    #[test]
    fn mens_suit_and_pigment_stay_bound_when_the_arm_is_raised() {
        let a = loaded("male_canon.abcs");
        let eval = |angle| {
            deform_sculpted_character(
                a,
                &CausalDeformParams {
                    hair_style: 0,
                    outfit_style: 1,
                    shoulder_abduction_deg: angle,
                    leg_length: LEGS_OF_THE_FILE,
                    ..Default::default()
                },
                MeshDetailLevel::Standard,
            )
        };
        let rest = eval(0.);
        let raised = eval(62.);
        let material = |ch: &EvaluatedSculptedCharacter, id| {
            ch.submeshes
                .iter()
                .position(|sm| sm.material_id == id)
                .unwrap()
        };
        let skin = material(&rest, 7);
        let suit = material(&rest, 19);
        let cloth = &rest.submeshes[suit];
        assert!(cloth
            .vertices
            .iter()
            .any(|v| v.pos.y > 1.47 && v.pos.x > 0.08));
        assert!(cloth
            .vertices
            .iter()
            .any(|v| v.pos.y > 1.47 && v.pos.x < -0.08));
        assert!(cloth
            .vertices
            .iter()
            .all(|v| v.pos.y < 1.54 && v.face_mask <= -0.5));
        assert!(
            cloth
                .vertices
                .iter()
                .filter(|v| v.face_mask == -0.5)
                .count()
                > 100
        );
        assert!(cloth
            .vertices
            .iter()
            .all(|v| !(v.pos.y > 1.43 && v.pos.x.abs() < 0.040 && v.pos.z > 0.05)));
        let skin_rest = &rest.submeshes[skin].vertices;
        assert!(skin_rest
            .iter()
            .any(|v| v.color[1] < 0.65 && v.pos.y > 1.60));
        for index in [skin, suit] {
            let left = &rest.submeshes[index];
            let right = &raised.submeshes[index];
            assert_eq!(left.indices, right.indices);
            let mut motion = 0f32;
            for (a, b) in left.vertices.iter().zip(&right.vertices) {
                assert_eq!(a.uv, b.uv);
                assert_eq!(a.color, b.color);
                assert_eq!(a.face_mask, b.face_mask);
                motion = motion.max(a.pos.distance(b.pos));
            }
            assert!(motion > 0.001);
        }
    }

    #[test]
    fn canonical_detail_levels_refine_the_silhouette_in_distinct_steps() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let a = loaded(name);
            let mut previous = 0;
            for level in MeshDetailLevel::ALL {
                let evaluated = deform_sculpted_character(
                    a,
                    &CausalDeformParams {
                        hair_style: 0,
                        ..Default::default()
                    },
                    level,
                );
                let skin = evaluated
                    .submeshes
                    .iter()
                    .find(|m| m.material_id == 7)
                    .unwrap();
                let n = skin.indices.len() / 3;
                assert!(
                    n > previous,
                    "{name} {level:?}: {n} triangles after {previous}"
                );
                previous = n;
                assert!(skin
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < skin.vertices.len()));
                assert!(skin
                    .vertices
                    .iter()
                    .all(|v| v.pos.is_finite() && v.normal.is_normalized()));
            }
        }
    }

    #[test]
    fn running_keeps_subdivision_indices_and_local_leg_activation() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams::mira();
        let start = deform_sculpted_character(asset, &p, MeshDetailLevel::High);
        p.action.knee = [110.0, 0.0];
        p.action.thigh = [35.0, -15.0];
        p.action.elbow = [50.0, 120.0];
        let run = deform_sculpted_character(asset, &p, MeshDetailLevel::High);
        assert_eq!(start.submeshes.len(), run.submeshes.len());
        for (a, b) in start.submeshes.iter().zip(&run.submeshes) {
            assert_eq!(a.vertices.len(), b.vertices.len());
            assert!(
                a.indices == b.indices,
                "indices changed in material {}",
                a.material_id
            );
            assert!(b.vertices.iter().all(|v| v.pos.is_finite()
                && v.normal.is_finite()
                && (0.0..=1.0).contains(&v.tension)));
        }
        for id in [3, 7] {
            let max = |side: f32| {
                run.submeshes
                    .iter()
                    .filter(|m| m.material_id == id)
                    .flat_map(|m| &m.vertices)
                    .filter(|v| v.pos.x * side > 0.04 && v.pos.y < 0.84)
                    .map(|v| v.tension)
                    .fold(0.0_f32, f32::max)
            };
            assert!(
                max(1.0) > 0.23 && max(1.0) > max(-1.0) + 0.10,
                "{id} {} {}",
                max(1.0),
                max(-1.0)
            );
        }
    }

    #[test]
    fn glute_motion_is_not_applied_a_second_time_by_skinning() {
        let asset = loaded("female_canon.abcs");
        let mut params = CausalDeformParams::mira();
        let base = deform_sculpted_character(asset, &params, MeshDetailLevel::Standard);
        params.soft_offsets.glute_l.disp_m = Vec3::Y * 0.01;
        let moved = deform_sculpted_character(asset, &params, MeshDetailLevel::Standard);
        for material in [6, 7, 19] {
            let peak = base
                .submeshes
                .iter()
                .zip(&moved.submeshes)
                .filter(|(s, _)| s.material_id == material)
                .flat_map(|(m, n)| m.vertices.iter().zip(&n.vertices))
                .map(|(x, y)| x.pos.distance(y.pos))
                .fold(0.0_f32, f32::max);
            assert!(
                (0.004..0.0106).contains(&peak),
                "{material} moved {} mm",
                peak * 1000.0
            );
        }
    }

    fn body_bounds_for_y(ch: &EvaluatedSculptedCharacter, y0: f32, y1: f32) -> (f32, f32, f32) {
        let mut max_abs_x = 0.0_f32;
        let mut max_z = f32::MIN;
        let mut min_z = f32::MAX;
        for sm in &ch.submeshes {
            if sm.layer == SubmeshLayer::L3Body && sm.material_id == 7 {
                for v in &sm.vertices {
                    if v.pos.y >= y0 && v.pos.y <= y1 && v.pos.x.abs() < 0.24 {
                        max_abs_x = max_abs_x.max(v.pos.x.abs());
                        max_z = max_z.max(v.pos.z);
                        min_z = min_z.min(v.pos.z);
                    }
                }
            }
        }
        (max_abs_x, max_z, min_z)
    }

    #[test]
    fn loads_female_and_male_blender_assets_with_causal_hashes() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let path = asset_path(name);
            let asset = SculptedCharacterAsset::load_from_path(&path).unwrap();
            assert_eq!(asset.bones.len(), 85);
            assert!(asset.submeshes.len() >= 250);

            let base_p = CausalDeformParams::default();
            let base = deform_sculpted_character(&asset, &base_p, MeshDetailLevel::Standard);
            assert!(base.total_tris > 80_000);
            assert!(base.total_height_m > 1.55 && base.total_height_m < 1.95);
            assert!(base
                .submeshes
                .iter()
                .flat_map(|s| s.vertices.iter())
                .all(|v| v.pos.is_finite() && v.normal.is_finite()));

            // L1 change cascades to L1, L2, L3
            let mut l1_p = base_p.clone();
            l1_p.height_delta = 0.16;
            l1_p.limb_presence[0] = LimbState::Stump;
            let l1 = deform_sculpted_character(&asset, &l1_p, MeshDetailLevel::Standard);
            assert_ne!(l1.causal_hashes.l1, base.causal_hashes.l1);
            assert_ne!(l1.causal_hashes.l2, base.causal_hashes.l2);
            assert_ne!(l1.causal_hashes.l3, base.causal_hashes.l3);
            assert!(l1.total_height_m > base.total_height_m + 0.20);

            // L2 change preserves L1 and updates L2, L3
            let mut l2_p = base_p.clone();
            l2_p.belly_size = 1.2;
            l2_p.bust_size = 1.0;
            l2_p.glute_volume = 0.9;
            l2_p.waist_fat = 0.6;
            l2_p.chest_muscle = 0.5;
            let l2 = deform_sculpted_character(&asset, &l2_p, MeshDetailLevel::Standard);
            assert_eq!(l2.causal_hashes.l1, base.causal_hashes.l1);
            assert_ne!(l2.causal_hashes.l2, base.causal_hashes.l2);
            assert_ne!(l2.causal_hashes.l3, base.causal_hashes.l3);

            // L3 change preserves L1, L2 and updates only L3
            let mut l3_p = base_p.clone();
            l3_p.skin_thickness_mm = 5.0;
            l3_p.hair_style = 3;
            l3_p.outfit_style = 2;
            l3_p.expression_preset = FacialExpressionPreset::Happy;
            let l3 = deform_sculpted_character(&asset, &l3_p, MeshDetailLevel::Standard);
            assert_eq!(l3.causal_hashes.l1, base.causal_hashes.l1);
            assert_eq!(l3.causal_hashes.l2, base.causal_hashes.l2);
            assert_ne!(l3.causal_hashes.l3, base.causal_hashes.l3);
        }
    }

    #[test]
    fn large_silhouette_has_a_return_under_the_lower_pole() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams {
            leg_length: LEGS_OF_THE_FILE,
            ..CausalDeformParams::default()
        };
        p.set_bust(BustPreset::Large);
        let model = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        let body = model
            .submeshes
            .iter()
            .find(|sm| sm.material_id == 7)
            .unwrap();
        let rest = asset
            .submeshes
            .iter()
            .find(|sm| sm.material_id == 7)
            .unwrap();
        // Measure the central meridian on each side, before any gravity or animation.
        for sign in [-1.0, 1.0] {
            let section = |y: f32| {
                let target = Vec2::new(sign * 0.068, y);
                let (i, _) = rest
                    .vertices
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.pos.z > 0.05)
                    .min_by(|(_, a), (_, b)| {
                        let d = |v: &SculptedVertex| {
                            (Vec2::new(v.pos.x, v.pos.y) - target).length_squared()
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap();
                body.vertices[i].pos
            };
            let fold = section(1.162);
            let lower = section(1.192);
            let apex = section(1.225);
            let upper = section(1.297);
            assert!(fold.z < 0.093, "ribcage inflated at fold {fold:?}");
            assert!(
                lower.y < fold.y - 0.003,
                "no overhang {fold:?} -> {lower:?}"
            );
            assert!(lower.z > fold.z + 0.042 && lower.z < apex.z - 0.01);
            assert!(apex.y < 1.202 && apex.y > lower.y + 0.025);
            assert!(upper.z < apex.z - 0.046, "upper pole too round {upper:?}");
        }
    }

    #[test]
    fn black_set_is_two_fitted_meshes_for_each_silhouette() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams {
            outfit_style: 3,
            ..Default::default()
        };
        for preset in BustPreset::ALL {
            p.set_bust(preset);
            let model = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
            let pieces = model
                .submeshes
                .iter()
                .filter(|s| s.material_id == 19)
                .collect::<Vec<_>>();
            assert_eq!(pieces.len(), 2);
            for piece in &pieces {
                assert!(piece.indices.len() > 600);
                assert!(piece.vertices.iter().all(|v| v.pos.is_finite()
                    && v.normal.is_finite()
                    && v.color[0] < 0.05
                    && v.color[3] == 1.0));
            }
            let top = &pieces[0].vertices;
            let bottom = &pieces[1].vertices;
            assert!(top.iter().all(|v| v.pos.y > 1.06));
            assert!(top.iter().any(|v| v.pos.y > 1.36 && v.pos.z < 0.0));
            assert!(bottom.iter().all(|v| (0.79..1.03).contains(&v.pos.y)));
            let (_, front, _) = body_bounds_for_y(&model, 1.11, 1.31);
            assert!(top.iter().any(|v| v.pos.z > front + 0.001));
        }
    }

    #[test]
    fn anime_silhouettes_match_reference_depths_and_hair_covers_the_crown() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams {
            outfit_style: 1,
            ..Default::default()
        };
        for (preset, target) in BustPreset::ALL.into_iter().zip([0.095, 0.114, 0.173]) {
            p.set_bust(preset);
            assert_eq!(p.bust_preset(), Some(preset));
            let c = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
            let (_, front, _) = body_bounds_for_y(&c, 1.11, 1.31);
            assert!(
                (front - target).abs() < 0.005,
                "{preset:?} projection {front}"
            );
            let outfit = c.submeshes.iter().find(|sm| sm.material_id == 19).unwrap();
            let front_cloth = outfit
                .vertices
                .iter()
                .filter(|v| (1.11..1.31).contains(&v.pos.y))
                .map(|v| v.pos.z)
                .fold(0.0, f32::max);
            assert!(
                front_cloth > front + 0.003,
                "{preset:?} fabric {front_cloth}"
            );
        }
        p.bust_size -= 0.05;
        assert_eq!(p.bust_preset(), None);
        let c = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        let hair = c
            .submeshes
            .iter()
            .find(|sm| sm.layer == SubmeshLayer::L3HairSculpted)
            .unwrap();
        let (_, _, skull) = body_bounds_for_y(&c, 1.54, 1.64);
        let back = hair
            .vertices
            .iter()
            .filter(|v| (1.54..1.64).contains(&v.pos.y))
            .map(|v| v.pos.z)
            .fold(0.0, f32::min);
        assert!(back < skull - 0.003, "hair {back}, skull {skull}");
    }

    #[test]
    fn breast_motion_is_applied_once_with_a_fixed_sternum_and_matching_clothes() {
        let asset = loaded("female_canon.abcs");
        for outfit_style in [1, 2] {
            let mut p = CausalDeformParams {
                outfit_style,
                ..Default::default()
            };
            let base = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
            p.soft_offsets.breast_l.disp_m = Vec3::new(0.0, -0.02, 0.0);
            let moved = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
            assert_eq!(base.causal_hashes.l1, moved.causal_hashes.l1);
            let mut peaks = [0.0_f32; 3];
            for (a, b) in base.submeshes.iter().zip(&moved.submeshes) {
                let layer = match a.layer {
                    SubmeshLayer::L2Adipose => 0,
                    SubmeshLayer::L3Body => 1,
                    SubmeshLayer::L3OutfitAthletic | SubmeshLayer::L3OutfitTunic => 2,
                    _ => continue,
                };
                for (v, w) in a.vertices.iter().zip(&b.vertices) {
                    let shift = v.pos.y - w.pos.y;
                    if v.pos.x <= 0.003 || v.pos.z < 0.0 {
                        assert!(
                            shift.abs() < 0.0001,
                            "unrelated vertex {:?} moved {shift}",
                            v.pos
                        );
                    }
                    peaks[layer] = peaks[layer].max(shift);
                }
            }
            for peak in peaks {
                assert!(
                    (0.016..=0.0201).contains(&peak),
                    "expected one displacement, got {peaks:?}"
                );
            }
            assert!((peaks[1] - peaks[2]).abs() < 0.001);
        }
    }

    #[test]
    fn lip_contour_tracks_skin_across_sculpt_settings() {
        let a = loaded("female_canon.abcs");
        let lm = &a.face_landmarks;
        let mouth = a.submeshes.iter().find(|sm| sm.material_id == 15).unwrap();
        for factor in [-1.0, 1.0] {
            let f = FaceAnatomyParams {
                mouth_width: factor * 0.8,
                mouth_height: factor * 0.55,
                mouth_protrusion: factor * 0.7,
                upper_lip_fullness: factor * 0.7,
                lower_lip_fullness: factor * 0.6,
                lip_cupids_bow: factor * 0.6,
                mouth_corners: factor * 0.6,
                ..Default::default()
            };
            for v in &mouth.vertices {
                let line = evaluate_ink_face_sculpt(v.pos, InkPartKind::Mouth, 0.0, lm, &f);
                let skin = evaluate_body_face_sculpt(v.pos, 0.0, lm, &f);
                assert!(
                    line.distance(skin) < 0.0001,
                    "lip contour slip {} mm",
                    line.distance(skin) * 1000.0
                );
            }
        }
    }

    #[test]
    fn mira_sculpt_extremes_deform_only_the_selected_region_and_its_garment() {
        let asset = loaded("female_canon.abcs");
        let reference = CausalDeformParams::mira();
        let base = deform_sculpted_character(asset, &reference, MeshDetailLevel::Standard);
        // Pads of fat come and go with the sliders, all else keeps its mesh.
        let lasting = |ch: &EvaluatedSculptedCharacter| -> Vec<EvaluatedSculptedSubmesh> {
            let meshes = ch.submeshes.iter();
            let lasting = meshes.filter(|sm| sm.layer != SubmeshLayer::L2Adipose);
            lasting.cloned().collect()
        };
        let base_meshes = lasting(&base);
        for control in 0..4 {
            for value in [-1.0, 1.0] {
                let mut p = reference.clone();
                match control {
                    0 => p.bust_base_width = value,
                    1 => p.bust_lower_fullness = value,
                    2 => p.glute_upper_fullness = value,
                    _ => p.glute_fold = value,
                }
                let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
                assert_eq!(ch.causal_hashes.l1, base.causal_hashes.l1);
                assert_ne!(ch.causal_hashes.l2, base.causal_hashes.l2);
                assert_ne!(ch.causal_hashes.l3, base.causal_hashes.l3);
                let meshes = lasting(&ch);
                assert_eq!(meshes.len(), base_meshes.len());
                let mut movement = [0.0f32; 3];
                for (sm, old) in meshes.iter().zip(&base_meshes) {
                    assert_eq!(sm.vertices.len(), old.vertices.len());
                    if !matches!(sm.material_id, 7 | 19 | 20) {
                        continue;
                    }
                    assert_eq!(sm.indices, old.indices);
                    for (v, w) in sm.vertices.iter().zip(&old.vertices) {
                        assert!(v.pos.is_finite() && v.normal.is_finite());
                        let d = v.pos.distance(w.pos);
                        if sm.material_id == 7 {
                            if v.pos.y > 1.5 {
                                assert!(d < 1e-6);
                            }
                            movement[0] = movement[0].max(d);
                        } else {
                            let panel = if v.pos.y > 1.09 { 1 } else { 2 };
                            movement[panel] = movement[panel].max(d);
                        }
                    }
                }
                let (changed, fixed) = if control < 2 { (1, 2) } else { (2, 1) };
                assert!(
                    movement[0] > 0.001 && movement[changed] > 0.0005,
                    "{control} {value}: {movement:?}"
                );
                assert!(movement[fixed] < 0.0001, "{control} {value}: {movement:?}");
            }
        }
    }

    #[test]
    fn lifted_glute_profile_is_continuous_across_its_apex() {
        let asset = loaded("female_canon.abcs");
        let lm = &asset.landmarks;
        let p = CausalDeformParams {
            glute_lift: 1.0,
            glute_volume: 1.0,
            ..Default::default()
        };
        for side in [-1.0, 1.0] {
            let surface = |dy| {
                evaluate_glute_hip_field(
                    Vec3::new(
                        side * lm.glute_l_anchor.x,
                        lm.glute_l_anchor.y + 0.017 + dy,
                        -0.1,
                    ),
                    lm,
                    &p,
                    true,
                    false,
                )
                .0
            };
            let jump = surface(0.00001).distance(surface(-0.00001));
            assert!(
                jump < 0.00005,
                "depth discontinuity of {} mm",
                jump * 1000.0
            );
        }
    }

    #[test]
    fn pelvis_scale_does_not_stretch_head_and_breast_glute_sculpt_cleanly() {
        let asset = loaded("female_canon.abcs");
        let base_p = CausalDeformParams::default();
        let base = deform_sculpted_character(asset, &base_p, MeshDetailLevel::Standard);
        let (base_pelv_x, _, _) = body_bounds_for_y(&base, 0.85, 0.96);
        let (base_head_x, _, _) = body_bounds_for_y(&base, 1.50, 1.66);

        let mut wide_p = base_p.clone();
        wide_p.pelvis_width = 0.40;
        let wide = deform_sculpted_character(asset, &wide_p, MeshDetailLevel::Standard);
        let (wide_pelv_x, _, _) = body_bounds_for_y(&wide, 0.85, 0.96);
        let (wide_head_x, _, _) = body_bounds_for_y(&wide, 1.50, 1.66);
        assert!(
            wide_pelv_x > base_pelv_x + 0.012,
            "pelvis must widen ({base_pelv_x:.4} -> {wide_pelv_x:.4})"
        );
        assert!(
            (wide_head_x - base_head_x).abs() < 0.002,
            "pelvis_width must NOT inherit into head ({base_head_x} -> {wide_head_x})"
        );

        let (_, base_bust_z, _) = body_bounds_for_y(&base, 1.16, 1.28);
        let (_, _, base_glute_z) = body_bounds_for_y(&base, 0.82, 0.96);
        let mut curvy_p = base_p.clone();
        curvy_p.bust_size = 1.15;
        curvy_p.bust_fullness = 0.4;
        curvy_p.glute_volume = 1.10;
        curvy_p.glute_lift = 0.5;
        curvy_p.glute_width = 0.6;
        curvy_p.hip_roundness = 0.6;
        let curvy = deform_sculpted_character(asset, &curvy_p, MeshDetailLevel::Standard);
        let (_, curvy_bust_z, _) = body_bounds_for_y(&curvy, 1.16, 1.28);
        let (_, _, curvy_glute_z) = body_bounds_for_y(&curvy, 0.82, 0.96);
        assert_eq!(curvy.causal_hashes.l1, base.causal_hashes.l1);
        assert!(
            curvy_bust_z > base_bust_z + 0.035,
            "bust must project forward"
        );
        assert!(
            curvy_glute_z < base_glute_z - 0.030,
            "glutes must project backward"
        );
        assert!(curvy
            .submeshes
            .iter()
            .flat_map(|s| s.vertices.iter())
            .all(|v| v.pos.is_finite() && v.normal.is_finite() && v.normal.length() > 0.98));

        // Live soft-body offset visibly shifts bust vertices while keeping L1 hash unchanged.
        let mut phys_p = curvy_p;
        phys_p.soft_offsets.breast_l.disp_m = Vec3::new(0.0, -0.025, 0.015);
        phys_p.soft_offsets.breast_r.disp_m = Vec3::new(0.0, -0.025, 0.015);
        let phys = deform_sculpted_character(asset, &phys_p, MeshDetailLevel::Standard);
        assert_eq!(phys.causal_hashes.l1, base.causal_hashes.l1);
        let body_a = curvy
            .submeshes
            .iter()
            .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7)
            .unwrap();
        let body_b = phys
            .submeshes
            .iter()
            .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7)
            .unwrap();
        let max_shift = body_a
            .vertices
            .iter()
            .zip(body_b.vertices.iter())
            .map(|(a, b)| (b.pos - a.pos).length())
            .fold(0.0_f32, f32::max);
        assert!(
            max_shift > 0.015,
            "physics offset must move skin vertices, got {max_shift}"
        );
    }

    /// Orthographic visibility probe through the actual skinned triangles.
    /// Lashes and pupils share material 10, so compare the layer as well.
    #[test]
    fn mens_suit_clears_the_high_curvature_thigh_at_the_hem() {
        let asset = loaded("male_canon.abcs");
        let p = CausalDeformParams {
            outfit_style: 1,
            hair_style: 0,
            leg_length: LEGS_OF_THE_FILE,
            ..Default::default()
        };
        let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Ultra);
        for side in [-1.0, 1.0] {
            for (x, y) in [(0.077, 0.79175), (0.105, 0.7984), (0.081, 0.818)] {
                assert_eq!(
                    front_surface(&ch, Vec2::new(x * side, y)),
                    (SubmeshLayer::L3OutfitAthletic, 19),
                    "skin exposed at {x}, {y}"
                );
            }
        }
    }

    fn front_surface(ch: &EvaluatedSculptedCharacter, point: Vec2) -> (SubmeshLayer, u8) {
        let mut front = f32::NEG_INFINITY;
        let mut hit = None;
        for sm in &ch.submeshes {
            if !matches!(
                sm.layer,
                SubmeshLayer::L3Body
                    | SubmeshLayer::L3FaceDetail
                    | SubmeshLayer::L3Eyes
                    | SubmeshLayer::L3HairShort
                    | SubmeshLayer::L3HairBob
                    | SubmeshLayer::L3HairLong
                    | SubmeshLayer::L3OutfitAthletic
            ) {
                continue;
            }
            for tri in sm.indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| sm.vertices[i as usize].pos);
                let u = (b - a).truncate();
                let v = (c - a).truncate();
                let d = point - a.truncate();
                let det = u.perp_dot(v);
                if det.abs() < 1e-12 {
                    continue;
                }
                let s = d.perp_dot(v) / det;
                let t = u.perp_dot(d) / det;
                if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
                    let z = a.z + s * (b.z - a.z) + t * (c.z - a.z);
                    if z > front {
                        hit = Some((sm.layer, sm.material_id));
                        front = z;
                    }
                }
            }
        }
        hit.expect("probe missed the character")
    }

    #[test]
    fn camellia_silhouette_follows_eye_plane_and_foot_clearance() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams::camellia();
        p.toggle_drawing(true);
        let eval =
            |p: &CausalDeformParams| deform_sculpted_character(asset, p, MeshDetailLevel::Ultra);
        let ch = eval(&p);
        let boot = |id| {
            &ch.submeshes
                .iter()
                .find(|s| s.vertices.first().is_some_and(|v| v.part_id == id))
                .unwrap()
                .vertices
        };
        let floor = boot(204)
            .iter()
            .map(|v| v.pos.y)
            .fold(f32::INFINITY, f32::min);
        for (id, side) in [(204, 1.), (206, -1.)] {
            let inside = boot(id)
                .iter()
                .map(|v| v.pos.x * side)
                .fold(f32::INFINITY, f32::min);
            assert!((0.002..0.014).contains(&inside), "shoe margin {inside}");
            let bottom = boot(id)
                .iter()
                .map(|v| v.pos.y)
                .fold(f32::INFINITY, f32::min);
            assert!((bottom - floor).abs() < 0.0002);
        }
        let pupils: Vec<_> = ch
            .submeshes
            .iter()
            .filter(|m| m.material_id == 10 && m.layer == SubmeshLayer::L3Eyes)
            .map(|m| m.vertices[0].pos)
            .collect();
        assert_eq!(pupils.len(), 2);
        let y = (pupils[0].y + pupils[1].y) * 0.5;
        let h = y - floor;
        assert!((0.059..0.063).contains(&(pupils[0].distance(pupils[1]) / h)));
        let skin = &ch
            .submeshes
            .iter()
            .find(|m| m.material_id == 7)
            .unwrap()
            .vertices;
        let width = |below: f32| {
            skin.iter()
                .filter(|v| v.pos.z > 0.012 * h && ((y - v.pos.y) / h - below).abs() < 0.0025)
                .map(|v| v.pos.x.abs() / h)
                .fold(0., f32::max)
        };
        for (d, half) in [(0., 0.058), (0.020, 0.050), (0.035, 0.041), (0.050, 0.026)] {
            assert!((width(d) - half).abs() < 0.003, "{d}: {}", width(d));
        }
        let chin = skin
            .iter()
            .map(|v| v.pos)
            .filter(|v| v.y > y - h * 0.08 && v.z > h * 0.042 && v.x.abs() < h * 0.012)
            .map(|v| (y - v.y) / h)
            .fold(0., f32::max);
        assert!((0.058..0.063).contains(&chin), "chin {chin}");
        let lips = &ch
            .submeshes
            .iter()
            .find(|m| m.material_id == 15)
            .unwrap()
            .vertices;
        let z = lips.iter().map(|v| v.pos.z).fold(0., f32::max);
        let lower = skin
            .iter()
            .filter(|v| v.pos.x.abs() < 0.004 && ((y - v.pos.y) / h - 0.042).abs() < 0.002)
            .map(|v| v.pos.z)
            .fold(0., f32::max);
        assert!((z - lower).abs() < 0.006, "lip profile {z} / {lower}");
        p.portrait.oval = 0.;
        let relaxed = eval(&p);
        // The skull follows the outline of the face.
        assert_ne!(ch.causal_hashes.l1, relaxed.causal_hashes.l1);
        let original = &relaxed
            .submeshes
            .iter()
            .find(|m| m.material_id == 7)
            .unwrap()
            .vertices;
        assert!(original
            .iter()
            .zip(skin)
            .any(|(a, b)| a.pos.x.abs() - b.pos.x.abs() > 0.008));
        for (a, b) in relaxed.submeshes.iter().zip(&ch.submeshes) {
            assert_eq!(a.indices, b.indices);
            for (a, b) in a.vertices.iter().zip(&b.vertices) {
                assert!(a.pos.y > y - 0.2 || a.pos == b.pos);
            }
        }
    }

    #[test]
    fn work_that_is_shared_out_comes_back_in_order() {
        let items: Vec<u64> = (0..200).collect();
        for hands in [0, 1, 3, 64] {
            // The first ones take the longest, so the last are done before.
            let done = share_out(&items, hands, |&i| {
                let steps = (200 - i) * 40;
                (0..steps).fold(i, |sum, k| std::hint::black_box(sum ^ k ^ k))
            });
            assert_eq!(done, items, "{hands} hands");
        }
        assert!(share_out(&[] as &[u8], 4, |_| 1).is_empty());
    }

    #[test]
    fn a_suit_closes_over_the_end_of_a_limb() {
        use LimbState::{Absent, Stump};
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            // A lost arm ends where the sleeve is, or above it.
            for (limb, state) in [(0, Absent), (1, Absent), (2, Stump), (3, Absent)] {
                let mut p = CausalDeformParams {
                    hair_style: 0,
                    outfit_style: 2,
                    ..Default::default()
                };
                p.limb_presence[limb] = state;
                let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
                let skin = ch.submeshes.iter().find(|m| m.material_id == 7).unwrap();
                let (_, end) = asset.ends(p.limb_presence).next().unwrap();
                let lost: Vec<Vec3> = end.lost().map(|i| skin.vertices[i as usize].pos).collect();
                let [lo, hi] =
                    [Vec3::min, Vec3::max].map(|f| lost.iter().copied().reduce(f).unwrap());
                let middle = 0.5 * (lo + hi);
                for (x, y) in [
                    (0., 0.),
                    (0.012, 0.),
                    (-0.012, 0.),
                    (0., 0.012),
                    (0., -0.012),
                ] {
                    let seen = front_surface(&ch, middle.truncate() + Vec2::new(x, y));
                    let cloth = (SubmeshLayer::L3OutfitAthletic, 19);
                    assert_eq!(seen, cloth, "{name} {limb} at {x} {y}");
                }
                // It lies on the round end and does not hang on beyond it.
                let suit = ch.submeshes.iter().find(|m| m.material_id == 19).unwrap();
                let side = if limb % 2 == 0 { 1. } else { -1. };
                let way = if limb < 2 {
                    Vec3::X * side
                } else {
                    Vec3::NEG_Y
                };
                let reach = |points: &mut dyn Iterator<Item = Vec3>| {
                    let own = points.filter(|p| p.x * side > 0.);
                    own.map(|p| p.dot(way)).fold(f32::MIN, f32::max)
                };
                let over = reach(&mut suit.vertices.iter().map(|v| v.pos))
                    - reach(&mut lost.iter().copied());
                assert!((0.001..0.006).contains(&over), "{name} {limb}: {over}");
            }
        }
    }

    #[test]
    fn a_heading_turns_the_whole_figure_and_nothing_else() {
        let asset = loaded("female_canon.abcs");
        for mut p in [
            CausalDeformParams::mira(),
            CausalDeformParams::camellia(),
            CausalDeformParams::illustrated(couture::Scheme::Peony),
        ] {
            p.action.shoulder = [24.0, -18.0];
            p.action.knee = [20.0, 0.0];
            let eval = |p: &CausalDeformParams| {
                deform_sculpted_character(asset, p, MeshDetailLevel::Standard)
            };
            let ahead = eval(&p);
            p.action.heading = 137.0;
            let turned = eval(&p);
            let by = p.action.turn();
            assert_eq!(ahead.submeshes.len(), turned.submeshes.len());
            for (a, b) in ahead.submeshes.iter().zip(&turned.submeshes) {
                assert_eq!(a.indices, b.indices);
                for (v, w) in a.vertices.iter().zip(&b.vertices) {
                    assert!((by * v.pos).distance(w.pos) < 1e-5, "{}", a.name);
                    assert!((by * v.normal).distance(w.normal) < 1e-4, "{}", a.name);
                }
            }
            let hands = ahead.hand_focus.iter().zip(&turned.hand_focus);
            for (a, b) in hands.filter_map(|(a, b)| Some((a.as_ref()?, b.as_ref()?))) {
                assert!((by * *a).distance(*b) < 1e-5);
            }
            // The solvers see the figure where it is drawn.
            let chest = |p: &CausalDeformParams| asset.torso_pose(p).chest_rot * Vec3::Z;
            let front = chest(&CausalDeformParams {
                action: ActionPose {
                    heading: 0.0,
                    ..p.action
                },
                ..p.clone()
            });
            assert!((by * front).distance(chest(&p)) < 1e-5);
        }
    }

    #[test]
    fn stance_keeps_segment_lengths_and_taper_changes_volume_on_all_layers() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            let mut p = CausalDeformParams::default();
            let eval = |p: &CausalDeformParams| {
                deform_sculpted_character(asset, p, MeshDetailLevel::Standard)
            };
            let rest = eval(&p);
            let [left, _] = asset.standing_legs(&p);
            p.stance_in = 1.;
            let close = eval(&p);
            assert_ne!(rest.causal_hashes.l1, close.causal_hashes.l1);
            let [closed, _] = asset.standing_legs(&p);
            for (a, b) in [(left.thigh, closed.thigh), (left.shin, closed.shin)] {
                assert!((a.length() - b.length()).abs() < 0.00001);
                assert!(b.x < a.x);
            }
            p.limb_taper = 1.;
            let slim = eval(&p);
            assert_ne!(slim.causal_hashes.l1, close.causal_hashes.l1);
            for layer in [
                SubmeshLayer::L1Skeleton,
                SubmeshLayer::L2Muscle,
                SubmeshLayer::L3Body,
            ] {
                let moved = slim
                    .submeshes
                    .iter()
                    .zip(&close.submeshes)
                    .filter(|(a, _)| a.layer == layer)
                    .flat_map(|(a, b)| a.vertices.iter().zip(&b.vertices))
                    .filter(|(a, b)| a.pos.y < 0.5 && (a.pos.x - b.pos.x).abs() > 0.001)
                    .count();
                assert!(moved > 10, "{name} {layer:?}: {moved}");
            }
            p.limb_taper = 2.;
            p.stance_in = 2.;
            assert_eq!(eval(&p).causal_hashes.l1, slim.causal_hashes.l1);
        }
    }

    #[test]
    fn camellia_sportswear_follows_raised_shoulders_with_piped_armholes() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams::camellia();
        p.outfit_style = 1;
        p.wardrobe.pieces = [false; 7];
        let eval =
            |p: &CausalDeformParams| deform_sculpted_character(asset, p, MeshDetailLevel::Standard);
        let a = eval(&p);
        p.shoulder_abduction_deg = 70.;
        let b = eval(&p);
        let [rest, raised] = [&a, &b].map(|ch| {
            ch.submeshes
                .iter()
                .find(|m| m.name == "Fitted base")
                .unwrap()
        });
        assert_eq!(rest.indices, raised.indices);
        for side in [-1., 1.] {
            let rim =
                rest.vertices.iter().zip(&raised.vertices).filter(|(v, _)| {
                    v.pos.x * side > 0.06 && v.pos.y > 1.24 && v.face_mask == -0.5
                });
            assert!(
                rim.clone().count() > 30,
                "rim vertices {}",
                rim.clone().count()
            );
            assert!(rim.map(|(v, w)| v.pos.distance(w.pos)).fold(0., f32::max) > 0.003);
        }
    }

    #[test]
    fn camellia_profile_has_a_recessed_orbit_and_a_continuous_jaw() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams::camellia();
        p.toggle_drawing(true);
        let mut last_projection = 0.;
        for strength in [0., 0.5, 1.] {
            p.portrait.profile = strength;
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Ultra);
            let eye = ch
                .submeshes
                .iter()
                .find(|m| m.layer == SubmeshLayer::L3Eyes && m.material_id == 10)
                .unwrap()
                .vertices[0]
                .pos;
            let skin = &ch
                .submeshes
                .iter()
                .find(|m| m.material_id == 7)
                .unwrap()
                .vertices;
            // Sagittal distances relative to the pupil, independent of camera and framing.
            let front = |y: f32| {
                skin.iter()
                    .map(|v| v.pos)
                    .filter(|v| v.x.abs() < 0.006 && (v.y - eye.y - y).abs() < 0.004)
                    .map(|v| v.z - eye.z)
                    .fold(f32::NEG_INFINITY, f32::max)
            };
            let tip = (-40..=-19)
                .map(|mm| front(mm as f32 * 0.001))
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(tip > last_projection + 0.004, "profile {strength}: {tip}");
            last_projection = tip;
            if strength < 1. {
                continue;
            }
            let root = front(0.);
            let brow = front(0.055);
            let lip = front(-0.059);
            let chin = front(-0.086);
            assert!((0.009..0.021).contains(&root), "root {root}");
            assert!(
                brow > root + 0.006 && tip > root + 0.010,
                "brow {brow}, tip {tip}"
            );
            assert!(
                lip < tip - 0.003 && chin < lip - 0.005 && chin > 0.,
                "lip {lip}, chin {chin}"
            );
            let underside = |z: f32| {
                skin.iter()
                    .map(|v| v.pos)
                    .filter(|v| {
                        v.x.abs() < 0.008 && v.y > eye.y - 0.11 && (v.z - eye.z - z).abs() < 0.005
                    })
                    .map(|v| v.y - eye.y)
                    .fold(f32::INFINITY, f32::min)
            };
            let jaw = underside(-0.025);
            let tip_y = underside(0.005);
            assert!(
                jaw.is_finite() && jaw > tip_y + 0.002,
                "underside {jaw} / chin {tip_y}"
            );
        }
    }

    #[test]
    fn long_locks_clear_both_eyes_in_camellia_profile() {
        let asset = loaded("female_canon.abcs");
        let mut p = CausalDeformParams::camellia();
        // Only modelled eyes have pupils to measure from.
        p.toggle_drawing(true);
        let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
        let locks = &ch
            .submeshes
            .iter()
            .find(|m| m.layer == SubmeshLayer::L3HairSculpted)
            .unwrap()
            .vertices;
        for side in [-1., 1.] {
            let eye = ch
                .submeshes
                .iter()
                .find(|m| {
                    m.layer == SubmeshLayer::L3Eyes
                        && m.material_id == 10
                        && m.vertices[0].pos.x * side > 0.
                })
                .unwrap()
                .vertices[0]
                .pos;
            // In a side view the nearer temple must leave a clear line of
            // sight to the pupil, even slightly below eye level.
            let front = locks
                .iter()
                .map(|v| v.pos)
                .filter(|p| {
                    p.x * side > eye.x.abs() + 0.018 && (eye.y - 0.044..eye.y).contains(&p.y)
                })
                .map(|p| p.z)
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(
                front.is_finite() && front < eye.z - 0.008,
                "{side}: {eye:?} vs {front}"
            );
        }
    }

    #[test]
    fn profile_changes_only_the_portrait_and_preserves_gaze_and_blink() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            let mut p = CausalDeformParams::camellia();
            p.toggle_drawing(true);
            p.hair_style = 0;
            p.portrait.profile = 0.;
            let eval = |p: &CausalDeformParams| {
                deform_sculpted_character(asset, p, MeshDetailLevel::Standard)
            };
            let base = eval(&p);
            p.portrait.profile = 1.;
            let deep = eval(&p);
            // The skull follows the face, nothing below the neck does.
            assert_ne!(deep.causal_hashes.l1, base.causal_hashes.l1);
            assert_eq!(base.submeshes.len(), deep.submeshes.len());
            for (a, b) in base.submeshes.iter().zip(&deep.submeshes) {
                assert_eq!(a.indices, b.indices);
                for (v, w) in a.vertices.iter().zip(&b.vertices) {
                    if v.pos.y < base.eye_world_y - 0.23 || a.material_id == 19 {
                        assert_eq!(v.pos, w.pos);
                    }
                }
            }
            for blink in [0., 1.] {
                p.blink_weight = blink;
                p.eye_pitch_deg = 10.;
                let ch = eval(&p);
                let mut pupils = 0;
                for m in ch
                    .submeshes
                    .iter()
                    .filter(|m| m.layer == SubmeshLayer::L3Eyes && m.material_id == 10)
                {
                    let hit = front_surface(&ch, m.vertices[0].pos.truncate());
                    assert_eq!(
                        hit.0 == SubmeshLayer::L3Eyes,
                        blink == 0.,
                        "{name} {blink} {hit:?}"
                    );
                    pupils += 1;
                }
                assert_eq!(pupils, 2);
            }
        }
    }

    #[test]
    fn portrait_map_moves_the_eyes_and_mouth_together_and_leaves_the_body_alone() {
        let a = loaded("female_canon.abcs");
        let mut styled = CausalDeformParams::astra();
        styled.toggle_drawing(true);
        let mut bare = styled.clone();
        bare.portrait = Default::default();
        let [old, new] =
            [&bare, &styled].map(|p| deform_sculpted_character(a, p, MeshDetailLevel::Standard));
        // A head of another size has another skull.
        assert_ne!(old.causal_hashes.l1, new.causal_hashes.l1);
        assert_eq!(old.submeshes.len(), new.submeshes.len());
        let lip_distance = |ch: &EvaluatedSculptedCharacter| {
            let lips = &ch
                .submeshes
                .iter()
                .find(|m| m.material_id == 15)
                .unwrap()
                .vertices;
            ch.eye_world_y - lips.iter().map(|v| v.pos.y).sum::<f32>() / lips.len() as f32
        };
        assert!(lip_distance(&old) - lip_distance(&new) > 0.009);
        for (a, b) in old.submeshes.iter().zip(&new.submeshes) {
            assert_eq!(a.indices, b.indices);
            assert_eq!(a.vertices.len(), b.vertices.len());
            for (u, v) in a.vertices.iter().zip(&b.vertices) {
                if u.pos.y < 1.36 || a.material_id == 19 {
                    assert_eq!(u.pos, v.pos);
                }
            }
        }
        let pupil = new
            .submeshes
            .iter()
            .find(|m| m.material_id == 10 && m.layer == SubmeshLayer::L3Eyes)
            .unwrap();
        let center = pupil.vertices[0];
        assert!(center.color[0] > 1. && center.color[1] > 0.95);
        assert!((center.pos.y - new.eye_world_y).abs() < 0.002);
        assert!(pupil.vertices.iter().any(|v| v.color[0] < 0.1));
    }

    #[test]
    fn portrait_blink_covers_both_pupils_and_glints_even_with_vertical_gaze() {
        use FacialExpressionPreset::{Neutral, Wink};
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            for (preset, blink, pitch) in [
                (Neutral, 0., 0.),
                (Neutral, 1., -15.),
                (Neutral, 1., 15.),
                (Wink, 0., 0.),
            ] {
                let mut p = CausalDeformParams::astra();
                p.expression_preset = preset;
                p.expression_intensity = 1.;
                p.blink_weight = blink;
                p.eye_pitch_deg = pitch;
                let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
                for sm in ch.submeshes.iter().filter(|sm| {
                    sm.layer == SubmeshLayer::L3Eyes
                        && (sm.material_id == 10 || sm.material_id == 14)
                }) {
                    let center = sm.vertices[0].pos;
                    let open = blink == 0. && (preset != Wink || center.x < 0.);
                    let hit = front_surface(&ch, center.truncate());
                    assert_eq!(
                        hit.0 == SubmeshLayer::L3Eyes,
                        open,
                        "{name} {preset:?} {blink} {pitch} {center} {hit:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn all_cuts_keep_both_pupils_visible_and_ink_separate_from_cornea() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            for hair_style in 1..=3 {
                let params = CausalDeformParams {
                    hair_style,
                    ..Default::default()
                };
                let ch = deform_sculpted_character(asset, &params, MeshDetailLevel::Standard);
                for eye in [asset.face_landmarks.eye_l, asset.face_landmarks.eye_r] {
                    let hit = front_surface(&ch, Vec2::new(eye.x, ch.eye_world_y));
                    assert_eq!(hit, (SubmeshLayer::L3Eyes, 10), "{name}, cut {hair_style}");
                }
                for sm in ch.submeshes.iter().filter(|s| s.material_id == 10) {
                    assert!(sm
                        .vertices
                        .iter()
                        .all(|v| (v.face_mask < -0.5) == (sm.layer == SubmeshLayer::L3Eyes)));
                }
            }
        }
    }

    #[test]
    fn lower_lid_reflections_follow_the_open_eye_during_a_wink() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            for (preset, blink, open) in [
                (FacialExpressionPreset::Neutral, 0.0, [true, true]),
                (FacialExpressionPreset::Wink, 0.0, [false, true]),
                (FacialExpressionPreset::Neutral, 1.0, [false, false]),
            ] {
                let p = CausalDeformParams {
                    expression_preset: preset,
                    expression_intensity: 1.0,
                    blink_weight: blink,
                    ..Default::default()
                };
                let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
                let ink = ch
                    .submeshes
                    .iter()
                    .find(|s| s.layer == SubmeshLayer::L3FaceDetail && s.material_id == 10)
                    .unwrap();
                for (side, is_open) in [1.0, -1.0].into_iter().zip(open) {
                    let lights: Vec<_> = ink
                        .vertices
                        .iter()
                        .filter(|v| v.pos.x * side > 0.0 && v.color[1] > 0.54)
                        .collect();
                    assert_eq!(
                        !lights.is_empty(),
                        is_open,
                        "{name}, {preset:?}, blink {blink}, side {side}"
                    );
                    assert!(lights
                        .iter()
                        .all(|v| (v.pos.y - ch.eye_world_y).abs() < 0.022));
                }
            }
        }
    }

    #[test]
    fn eyelids_occlude_the_correct_eye_and_open_mouth_has_a_back_wall() {
        use FacialExpressionPreset::{Neutral, Surprised, Wink};
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let a = loaded(name);
            let lm = &a.face_landmarks;
            for detail in [MeshDetailLevel::Standard, MeshDetailLevel::Ultra] {
                for (preset, blink, jaw, open) in [
                    (Neutral, 0.0, 0.0, [true, true]),
                    (Neutral, 1.0, 0.0, [false, false]),
                    (Wink, 0.0, 0.0, [false, true]),
                    (Surprised, 0.0, 0.0, [true, true]),
                    (Neutral, 0.0, 1.0, [true, true]),
                ] {
                    let params = CausalDeformParams {
                        expression_preset: preset,
                        expression_intensity: 1.0,
                        blink_weight: blink,
                        jaw_open: jaw,
                        ..Default::default()
                    };
                    let ch = deform_sculpted_character(a, &params, detail);
                    for (eye, visible) in [lm.eye_l, lm.eye_r].into_iter().zip(open) {
                        let point = Vec2::new(eye.x, eye.y);
                        let (layer, _) = front_surface(&ch, point);
                        assert_eq!(
                            layer == SubmeshLayer::L3Eyes,
                            visible,
                            "{name} {detail:?} {preset:?} {blink} {point}"
                        );
                    }
                    if !open[0] {
                        // Probe the catchlight and the lid seam relative to
                        // the pupil so the probes follow the wink's head roll.
                        let center = ch
                            .submeshes
                            .iter()
                            .find(|sm| {
                                sm.layer == SubmeshLayer::L3Eyes
                                    && sm.material_id == 10
                                    && sm.vertices[0].pos.x > 0.0
                            })
                            .unwrap()
                            .vertices[0]
                            .pos
                            .truncate();
                        for offset in [
                            Vec2::new(-0.0034, 0.0022),
                            Vec2::new(-0.0131, 0.0086),
                            Vec2::new(0.009, -0.0006),
                            Vec2::new(-0.0076, -0.0037),
                        ] {
                            assert_ne!(
                                front_surface(&ch, center + offset).0,
                                SubmeshLayer::L3Eyes,
                                "{name} {detail:?} {preset:?} slit at {offset}"
                            );
                        }
                    }
                    if preset == Surprised || jaw > 0.0 {
                        if jaw > 0.0 {
                            // At full opening the rims must converge at the corners.
                            let corner = Vec2::new(0.92 * lm.mouth_half_w, lm.mouth_y - 0.0056);
                            assert_eq!(
                                front_surface(&ch, corner),
                                (SubmeshLayer::L3Body, 7),
                                "{name} {detail:?} lip corner"
                            );
                        }
                        let y = lm.mouth_y + if jaw > 0.0 { -0.003 } else { 0.001 };
                        assert_eq!(
                            front_surface(&ch, Vec2::new(0.0, y)),
                            (SubmeshLayer::L3Body, 8),
                            "{name} {detail:?} {preset:?} jaw {jaw}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn pupil_and_iris_share_seams_and_stay_on_the_cornea_at_slider_limits() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let a = loaded(name);
            let lm = &a.face_landmarks;
            for iris_size in [-1.0, 1.0] {
                let mut previous = 0.0;
                for pupil_size in [-1.0, 1.0] {
                    let mut p = CausalDeformParams::default();
                    p.face.iris_size = iris_size;
                    p.face.pupil_size = pupil_size;
                    let ch = deform_sculpted_character(a, &p, MeshDetailLevel::Standard);
                    let at = |mat: u8, r: f32| {
                        ch.submeshes
                            .iter()
                            .filter(|s| s.layer == SubmeshLayer::L3Eyes && s.material_id == mat)
                            .flat_map(|s| &s.vertices)
                            .find(|v| v.pos.x > 0.0 && v.uv.distance(Vec2::X * r) < 1e-5)
                            .unwrap()
                            .pos
                    };
                    let center = at(10, 0.0);
                    // The sole constraint shifts the entire rig vertically after skinning.
                    let eye = Vec3::new(lm.eye_l.x, ch.eye_world_y, lm.eye_l.z);
                    let mut inner = center;
                    for (inside, outside, r) in [(10, 12, 0.425), (12, 13, 0.70), (13, 11, 0.895)] {
                        let pt = at(inside, r);
                        assert!(pt.distance(at(outside, r)) < 1e-6);
                        assert!(pt.x > inner.x && pt.z > lm.eye_l.z);
                        assert!(
                            (pt.distance(eye) - lm.eye_radius - 0.00016).abs() < 1e-5,
                            "{name}: {pt} vs {eye}, radius {}",
                            lm.eye_radius
                        );
                        inner = pt;
                    }
                    let radius = at(10, 0.425).x - center.x;
                    assert!(radius > previous);
                    previous = radius;
                    assert!(at(11, 1.0).x > inner.x);
                }
            }
        }
    }

    #[test]
    fn eye_offsets_follow_the_head_once_independent_of_gaze() {
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let a = loaded(name);
            let mut p = CausalDeformParams {
                head_yaw_deg: 25.0,
                eye_yaw_deg: -16.0,
                ..Default::default()
            };
            let base = deform_sculpted_character(a, &p, MeshDetailLevel::Standard);
            p.face.eye_spacing = 0.8;
            p.face.eye_height = 0.4;
            p.face.eye_depth = -0.4;
            let posed = deform_sculpted_character(a, &p, MeshDetailLevel::Standard);
            let mut count = 0;
            for (old, new) in base.submeshes.iter().zip(&posed.submeshes) {
                if old.material_id != 9 {
                    continue;
                }
                let side = a
                    .submeshes
                    .iter()
                    .filter(|s| s.material_id == 9)
                    .nth(count)
                    .unwrap()
                    .rest_centroid
                    .x
                    .signum();
                let expected = Quat::from_rotation_y(25f32.to_radians())
                    * Vec3::new(side * 0.004, 0.0022, -0.0022);
                let actual = new.vertices[0].pos - old.vertices[0].pos;
                assert!(
                    actual.distance(expected) < 0.00001,
                    "{name} eye {side}: {actual} vs {expected}"
                );
                count += 1;
            }
            assert_eq!(count, 2);
        }
    }

    #[test]
    fn all_expression_presets_deform_cleanly_and_wink_is_asymmetric() {
        let asset = loaded("female_canon.abcs");
        let base = deform_sculpted_character(
            asset,
            &CausalDeformParams::default(),
            MeshDetailLevel::Standard,
        );
        let base_ink = base
            .submeshes
            .iter()
            .find(|s| s.layer == SubmeshLayer::L3FaceDetail && s.material_id == 10)
            .unwrap();

        for preset in FacialExpressionPreset::ALL {
            let p = CausalDeformParams {
                expression_preset: preset,
                expression_intensity: 1.0,
                ..CausalDeformParams::default()
            };
            let ev = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
            assert_eq!(ev.causal_hashes.l1, base.causal_hashes.l1);
            assert_eq!(ev.causal_hashes.l2, base.causal_hashes.l2);
            assert!(ev
                .submeshes
                .iter()
                .flat_map(|s| s.vertices.iter())
                .all(|v| v.pos.is_finite() && v.normal.is_finite()));

            if preset == FacialExpressionPreset::Wink {
                let ink_src = asset
                    .submeshes
                    .iter()
                    .find(|s| s.layer == SubmeshLayer::L3FaceDetail && s.material_id == 10)
                    .unwrap();
                let ink = ev
                    .submeshes
                    .iter()
                    .find(|s| s.layer == SubmeshLayer::L3FaceDetail && s.material_id == 10)
                    .unwrap();
                // Subtract rigid head roll using each side's brow centroid, then assert upper lid
                // closes on L only while lower lashes stay anchored (never drop!).
                let mean_dy = |kind: InkPartKind| -> f32 {
                    let mut sum = 0.0_f32;
                    let mut cnt = 0.0_f32;
                    for ((a, b), &k) in base_ink
                        .vertices
                        .iter()
                        .zip(ink.vertices.iter())
                        .zip(ink_src.ink_parts.iter())
                    {
                        if k == kind {
                            sum += b.pos.y - a.pos.y;
                            cnt += 1.0;
                        }
                    }
                    sum / cnt.max(1.0)
                };
                let brow_l_dy = mean_dy(InkPartKind::BrowL);
                let brow_r_dy = mean_dy(InkPartKind::BrowR);
                let left_up_dy = (mean_dy(InkPartKind::UpperLashL) - brow_l_dy).abs();
                let right_up_dy = (mean_dy(InkPartKind::UpperLashR) - brow_r_dy).abs();
                let left_lo_dy = mean_dy(InkPartKind::LowerLashL) - brow_l_dy;
                assert!(
                    left_up_dy > 0.010 && left_up_dy > right_up_dy * 3.0,
                    "wink must close L upper lash only (L={left_up_dy}, R={right_up_dy})"
                );
                assert!(
                    left_lo_dy > -0.005,
                    "lower lash must not drop downward during wink (got {left_lo_dy})"
                );
            }
        }
    }

    #[test]
    fn face_landmarks_ink_classification_and_all_sculpts_work_on_both_genders() {
        use crate::face_sculpt::apply_face_archetype_preset;
        use studio_schema::FaceArchetypePreset;

        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = loaded(name);
            let uvs = &asset.face_uv_anchors;
            assert!(
                (uvs.uv_sym_v - 0.483).abs() < 0.015,
                "{name}: unexpected uv_sym_v {}",
                uvs.uv_sym_v
            );
            assert!(
                (uvs.uv_nose_tip_u - 0.875).abs() < 0.025,
                "{name}: unexpected uv_nose_tip_u {}",
                uvs.uv_nose_tip_u
            );
            assert!(
                (uvs.uv_mouth_u - 0.903).abs() < 0.012,
                "{name}: unexpected uv_mouth_u {}",
                uvs.uv_mouth_u
            );

            // Verify 6-component Expression ink classification
            let ink = asset
                .submeshes
                .iter()
                .find(|s| s.layer == SubmeshLayer::L3FaceDetail && s.material_id == 10)
                .unwrap();
            for expected in [
                InkPartKind::BrowL,
                InkPartKind::BrowR,
                InkPartKind::UpperLashL,
                InkPartKind::UpperLashR,
                InkPartKind::LowerLashL,
                InkPartKind::LowerLashR,
            ] {
                assert!(
                    ink.ink_parts.contains(&expected),
                    "{name}: missing ink component {expected:?}"
                );
            }

            let base_p = CausalDeformParams::default();
            let base = deform_sculpted_character(asset, &base_p, MeshDetailLevel::Standard);
            assert!(base.eye_world_y > 1.40 && base.eye_world_y < 1.70);

            // A preset with another form of the face changes the skull under
            // it, and with the skull every layer over it.
            let body = |ch: &EvaluatedSculptedCharacter| {
                let skin = ch
                    .submeshes
                    .iter()
                    .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7);
                skin.unwrap()
                    .vertices
                    .iter()
                    .map(|v| v.pos)
                    .collect::<Vec<_>>()
            };
            let plain = body(&base);
            for preset in FaceArchetypePreset::ALL {
                let mut p = base_p.clone();
                apply_face_archetype_preset(preset, &mut p);
                let ev = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
                let canon = preset == FaceArchetypePreset::Canon;
                let [own, hashes] = [base.causal_hashes, ev.causal_hashes];
                for (a, b) in [
                    (own.l1, hashes.l1),
                    (own.l2, hashes.l2),
                    (own.l3, hashes.l3),
                ] {
                    assert_eq!(a == b, canon, "{name} {preset:?}");
                }
                // A face preset, including Anime Doll, leaves the chest editable
                // and the body below the neck in place.
                let fixed = p.resolved().bust_size != base_p.bust_size;
                assert!(!fixed, "{name} {preset:?}");
                let below = base.eye_world_y - 0.25;
                let moved = plain
                    .iter()
                    .zip(body(&ev))
                    .filter(|(a, _)| a.y < below)
                    .map(|(a, b)| a.distance(b))
                    .fold(0.0_f32, f32::max);
                assert!(moved <= 1e-5, "{name} {preset:?}: {moved}");
                assert!(ev
                    .submeshes
                    .iter()
                    .flat_map(|s| s.vertices.iter())
                    .all(|v| v.pos.is_finite()
                        && v.normal.is_finite()
                        && v.normal.length() > 0.98));
            }

            // Targeted nose projection, bridge curve, tip upturn, alar width, and elf ear displacement checks
            let mut nose_p = base_p.clone();
            nose_p.face.nose_projection = 1.2;
            nose_p.face.nose_bridge_height = 0.8;
            nose_p.face.nose_width = 0.8;
            nose_p.face.ear_pointed = 1.0;
            let n_ev = deform_sculpted_character(asset, &nose_p, MeshDetailLevel::Standard);
            let body_a = base
                .submeshes
                .iter()
                .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7)
                .unwrap();
            let body_b = n_ev
                .submeshes
                .iter()
                .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7)
                .unwrap();
            let max_nose_dz = body_a
                .vertices
                .iter()
                .zip(&body_b.vertices)
                .filter(|(a, _)| a.pos.z > 0.08 && a.pos.x.abs() < 0.025 && a.pos.y > 1.49)
                .map(|(a, b)| b.pos.z - a.pos.z)
                .fold(0.0_f32, f32::max);
            let body_src = asset
                .submeshes
                .iter()
                .find(|s| s.layer == SubmeshLayer::L3Body && s.material_id == 7)
                .unwrap();
            let eye_y = asset.landmarks.eye_l.y;
            let ear_nz_cnt = body_src.ear_mask.iter().filter(|&&w| w > 0.0).count();
            assert!(
                ear_nz_cnt >= 200,
                "{name}: expected >= 200 ear mask verts, got {ear_nz_cnt}"
            );
            assert!(
                body_src
                    .vertices
                    .iter()
                    .zip(&body_src.ear_mask)
                    .all(|(v, &w)| w == 0.0 || v.pos.y < eye_y + 0.0095),
                "{name}: ear_mask must not touch parietal skull above ear"
            );

            let max_ear_tip_disp = body_a
                .vertices
                .iter()
                .zip(&body_b.vertices)
                .zip(&body_src.ear_mask)
                .filter(|(_, &w)| w > 0.9)
                .map(|((a, b), _)| (b.pos - a.pos).length())
                .fold(0.0_f32, f32::max);
            let max_skull_behind_disp = body_a
                .vertices
                .iter()
                .zip(&body_b.vertices)
                .filter(|(a, _)| a.pos.z < -0.032 && a.pos.y > 1.50 && a.pos.x.abs() > 0.065)
                .map(|(a, b)| (b.pos - a.pos).length())
                .fold(0.0_f32, f32::max);
            let max_skull_above_disp = body_a
                .vertices
                .iter()
                .zip(&body_b.vertices)
                .filter(|(a, _)| a.pos.y > base.eye_world_y + 0.010 && a.pos.x.abs() > 0.065)
                .map(|(a, b)| (b.pos - a.pos).length())
                .fold(0.0_f32, f32::max);
            assert!(
                max_nose_dz > 0.012,
                "{name}: nose_projection must advance tip ({max_nose_dz})"
            );
            assert!(
                max_ear_tip_disp > 0.015,
                "{name}: ear_pointed must pull ear tip outward ({max_ear_tip_disp})"
            );
            assert!(
                max_skull_behind_disp < 0.0001,
                "{name}: ear_pointed must not move parietal skull behind ear ({max_skull_behind_disp})"
            );
            assert!(
                max_skull_above_disp < 0.0001,
                "{name}: ear_pointed must not move parietal skull above ear ({max_skull_above_disp})"
            );
        }
    }
}
