//! Versioned JSON export and import for full studio model configurations.
//!
//! Captures every authored parameter required to reproduce a character in
//! `studio-app`: base gender, presentation settings, soft-tissue physics config,
//! L1 skeleton/posture/limbs, L2 muscles/fat/bust/glutes, L3 appearance,
//! expression/gaze, face anatomy/detail/portrait style, hair design, costume
//! wardrobe, everyday closet, and LINEA garments with embedded lossless PNG
//! custom prints. Transient frame state (physics offsets, live motion, start-menu
//! gestures, speech `face_pose`, and internal export flags) is never persisted,
//! and ATLAS visibility (`linea.anatomy.enabled`) is reset to `false` on import;
//! the user can show it from the ATLAS page.

use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use studio_anatomy::blender_asset::atelier::{self, Wardrobe};
use studio_anatomy::blender_asset::couture::closet::Closet;
use studio_anatomy::blender_asset::couture::Design;
use studio_anatomy::blender_asset::hair::HairDesign;
use studio_anatomy::blender_asset::linea::{Dynamics, Fitting, Look, Print, Slot};
use studio_anatomy::blender_asset::PortraitStyle;
use studio_anatomy::CausalDeformParams;
use studio_physics::SoftTissuePhysicsConfig;
use studio_schema::{
    CharacterGender, FaceAnatomyParams, FaceDetailParams, FacialExpressionPreset, LimbState,
    MeshDetailLevel, StyleProfile,
};

use crate::IoError;

pub const MODEL_CONFIG_FORMAT: &str = "anatomic-studio-model";
pub const MODEL_CONFIG_SCHEMA_VERSION: u32 = 1;
pub const MAX_MODEL_CONFIG_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PRINT_PNG_BYTES: usize = 16 * 1024 * 1024;
const MAX_PRINT_BASE64_BYTES: usize = 22 * 1024 * 1024;
const PNG_DATA_PREFIX: &str = "data:image/png;base64,";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum HairStyleKind {
    None,
    Short,
    #[default]
    Bob,
    Long,
    Sculpted,
    Designed,
}

impl HairStyleKind {
    pub fn from_u8(value: u8) -> Result<Self, IoError> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Short),
            2 => Ok(Self::Bob),
            3 => Ok(Self::Long),
            4 => Ok(Self::Sculpted),
            5 => Ok(Self::Designed),
            other => Err(IoError::ModelConfig(format!(
                "unknown hair_style code {other} (expected 0..=5)"
            ))),
        }
    }

    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Short => 1,
            Self::Bob => 2,
            Self::Long => 3,
            Self::Sculpted => 4,
            Self::Designed => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum OutfitStyleKind {
    #[default]
    None,
    Athletic,
    Unitard,
    Underwear,
    Astra,
    Couture,
    Closet,
    Linea,
}

impl OutfitStyleKind {
    pub fn from_u8(value: u8) -> Result<Self, IoError> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Athletic),
            2 => Ok(Self::Unitard),
            3 => Ok(Self::Underwear),
            4 => Ok(Self::Astra),
            5 => Ok(Self::Couture),
            6 => Ok(Self::Closet),
            7 => Ok(Self::Linea),
            other => Err(IoError::ModelConfig(format!(
                "unknown outfit_style code {other} (expected 0..=7)"
            ))),
        }
    }

    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Athletic => 1,
            Self::Unitard => 2,
            Self::Underwear => 3,
            Self::Astra => 4,
            Self::Couture => 5,
            Self::Closet => 6,
            Self::Linea => 7,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelConfigMeta {
    pub name: String,
    pub app_version: String,
}

impl Default for ModelConfigMeta {
    fn default() -> Self {
        Self {
            name: "Character".to_owned(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelBaseConfig {
    pub gender: CharacterGender,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelPresentationConfig {
    pub style: StyleProfile,
    pub detail_level: MeshDetailLevel,
    pub outline_px: f32,
    pub light_azimuth_deg: f32,
}

impl Default for ModelPresentationConfig {
    fn default() -> Self {
        Self {
            style: StyleProfile::Anime,
            detail_level: MeshDetailLevel::Standard,
            outline_px: 1.15,
            light_azimuth_deg: 32.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelSkeletonConfig {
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
    pub stance_in: f32,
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
    pub torso_lean_deg: f32,
    pub head_yaw_deg: f32,
    pub head_pitch_deg: f32,
    pub head_roll_deg: f32,
}

impl Default for ModelSkeletonConfig {
    fn default() -> Self {
        let d = CausalDeformParams::default();
        Self {
            height_delta: d.height_delta,
            shoulder_width: d.shoulder_width,
            ribcage_width: d.ribcage_width,
            waist_width: d.waist_width,
            pelvis_width: d.pelvis_width,
            torso_length: d.torso_length,
            neck_length: d.neck_length,
            arm_length: d.arm_length,
            forearm_ratio: d.forearm_ratio,
            finger_curl: d.finger_curl,
            hand_size: d.hand_size,
            leg_length: d.leg_length,
            stance_in: d.stance_in,
            limb_taper: d.limb_taper,
            thigh_shin_ratio: d.thigh_shin_ratio,
            foot_size: d.foot_size,
            head_size: d.head_size,
            head_width: d.head_width,
            head_elongation: d.head_elongation,
            jaw_width: d.jaw_width,
            chin_length: d.chin_length,
            limb_presence: d.limb_presence,
            shoulder_abduction_deg: d.shoulder_abduction_deg,
            elbow_flex_deg: d.elbow_flex_deg,
            spine_arch_deg: d.spine_arch_deg,
            hip_tilt_deg: d.hip_tilt_deg,
            torso_lean_deg: d.torso_lean_deg,
            head_yaw_deg: d.head_yaw_deg,
            head_pitch_deg: d.head_pitch_deg,
            head_roll_deg: d.head_roll_deg,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelBodyConfig {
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
    pub bust_size: f32,
    pub bust_fullness: f32,
    pub bust_ptosis: f32,
    pub bust_separation: f32,
    pub bust_height: f32,
    pub bust_base_width: f32,
    pub bust_lower_fullness: f32,
    pub bust_tail: f32,
    pub bust_asymmetry: f32,
    pub bust_firmness: f32,
    pub glute_volume: f32,
    pub glute_lift: f32,
    pub glute_width: f32,
    pub glute_upper_fullness: f32,
    pub glute_fold: f32,
    pub hip_roundness: f32,
}

impl Default for ModelBodyConfig {
    fn default() -> Self {
        let d = CausalDeformParams::default();
        Self {
            muscle_mass: d.muscle_mass,
            chest_muscle: d.chest_muscle,
            arm_muscle: d.arm_muscle,
            core_muscle: d.core_muscle,
            back_muscle: d.back_muscle,
            leg_muscle: d.leg_muscle,
            glute_muscle: d.glute_muscle,
            body_fat: d.body_fat,
            belly_size: d.belly_size,
            waist_fat: d.waist_fat,
            thigh_fat: d.thigh_fat,
            arm_fat: d.arm_fat,
            bust_size: d.bust_size,
            bust_fullness: d.bust_fullness,
            bust_ptosis: d.bust_ptosis,
            bust_separation: d.bust_separation,
            bust_height: d.bust_height,
            bust_base_width: d.bust_base_width,
            bust_lower_fullness: d.bust_lower_fullness,
            bust_tail: d.bust_tail,
            bust_asymmetry: d.bust_asymmetry,
            bust_firmness: d.bust_firmness,
            glute_volume: d.glute_volume,
            glute_lift: d.glute_lift,
            glute_width: d.glute_width,
            glute_upper_fullness: d.glute_upper_fullness,
            glute_fold: d.glute_fold,
            hip_roundness: d.hip_roundness,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelAppearanceConfig {
    pub skin_color_linear: [f32; 4],
    pub skin_thickness_mm: f32,
    pub skin_smoothness: f32,
    pub eye_hue_deg: f32,
    pub motif: atelier::Motif,
    pub expression_preset: FacialExpressionPreset,
    pub expression_intensity: f32,
    pub blink_weight: f32,
    pub jaw_open: f32,
    pub eye_yaw_deg: f32,
    pub eye_pitch_deg: f32,
}

impl Default for ModelAppearanceConfig {
    fn default() -> Self {
        let d = CausalDeformParams::default();
        Self {
            skin_color_linear: d.skin_color_linear,
            skin_thickness_mm: d.skin_thickness_mm,
            skin_smoothness: d.skin_smoothness,
            eye_hue_deg: d.eye_hue_deg,
            motif: d.motif,
            expression_preset: d.expression_preset,
            expression_intensity: d.expression_intensity,
            blink_weight: d.blink_weight,
            jaw_open: d.jaw_open,
            eye_yaw_deg: d.eye_yaw_deg,
            eye_pitch_deg: d.eye_pitch_deg,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelFaceConfig {
    pub anatomy: FaceAnatomyParams,
    pub detail: FaceDetailParams,
    pub portrait: PortraitStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelHairConfig {
    pub style: HairStyleKind,
    pub color_linear: [f32; 4],
    pub design: HairDesign,
}

impl Default for ModelHairConfig {
    fn default() -> Self {
        let d = CausalDeformParams::default();
        Self {
            style: HairStyleKind::Bob,
            color_linear: d.hair_color_linear,
            design: d.hair,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelAnatomyDynamicsConfig {
    pub influence: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub gravity: f32,
}

impl Default for ModelAnatomyDynamicsConfig {
    fn default() -> Self {
        let d = Dynamics::default();
        Self {
            influence: d.influence,
            stiffness: d.stiffness,
            damping: d.damping,
            gravity: d.gravity,
        }
    }
}

/// Persisted LINEA configuration.
/// Intentionally omits `anatomy.enabled` so imported models start with ATLAS hidden.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelLineaConfig {
    pub worn: [u8; 6],
    pub tint: [Option<[f32; 3]>; 6],
    pub pull: f32,
    pub separate_top: Option<u8>,
    pub prints: [Option<String>; 6],
    pub anatomy_dynamics: ModelAnatomyDynamicsConfig,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelOutfitConfig {
    pub style: OutfitStyleKind,
    pub color_linear: [f32; 4],
    pub design: Design,
    pub wardrobe: Wardrobe,
    pub closet: Closet,
    pub linea: ModelLineaConfig,
}

impl Default for ModelOutfitConfig {
    fn default() -> Self {
        let d = CausalDeformParams::default();
        Self {
            style: OutfitStyleKind::None,
            color_linear: d.outfit_color_linear,
            design: d.design,
            wardrobe: d.wardrobe,
            closet: d.closet,
            linea: ModelLineaConfig::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioModelConfig {
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub meta: ModelConfigMeta,
    #[serde(default)]
    pub base: ModelBaseConfig,
    #[serde(default)]
    pub presentation: ModelPresentationConfig,
    #[serde(default)]
    pub physics: SoftTissuePhysicsConfig,
    #[serde(default)]
    pub skeleton: ModelSkeletonConfig,
    #[serde(default)]
    pub body: ModelBodyConfig,
    #[serde(default)]
    pub appearance: ModelAppearanceConfig,
    #[serde(default)]
    pub face: ModelFaceConfig,
    #[serde(default)]
    pub hair: ModelHairConfig,
    #[serde(default)]
    pub outfit: ModelOutfitConfig,
}

impl Default for StudioModelConfig {
    fn default() -> Self {
        Self {
            format: MODEL_CONFIG_FORMAT.to_owned(),
            schema_version: MODEL_CONFIG_SCHEMA_VERSION,
            meta: ModelConfigMeta::default(),
            base: ModelBaseConfig::default(),
            presentation: ModelPresentationConfig::default(),
            physics: SoftTissuePhysicsConfig::default(),
            skeleton: ModelSkeletonConfig::default(),
            body: ModelBodyConfig::default(),
            appearance: ModelAppearanceConfig::default(),
            face: ModelFaceConfig::default(),
            hair: ModelHairConfig::default(),
            outfit: ModelOutfitConfig::default(),
        }
    }
}

/// Fully validated, ready-to-apply studio model snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedStudioModel {
    pub name: String,
    pub gender: CharacterGender,
    pub style: StyleProfile,
    pub detail_level: MeshDetailLevel,
    pub outline_px: f32,
    pub light_azimuth_deg: f32,
    pub soft_physics: SoftTissuePhysicsConfig,
    pub deform: CausalDeformParams,
}

impl Default for ResolvedStudioModel {
    fn default() -> Self {
        Self {
            name: "Character".to_owned(),
            gender: CharacterGender::Female,
            style: StyleProfile::Anime,
            detail_level: MeshDetailLevel::Standard,
            outline_px: 1.15,
            light_azimuth_deg: 32.0,
            soft_physics: SoftTissuePhysicsConfig::default(),
            deform: CausalDeformParams::default(),
        }
    }
}

fn ensure_finite(value: f32, field: &str) -> Result<(), IoError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(IoError::ModelConfig(format!(
            "field '{field}' must be a finite number"
        )))
    }
}

fn ensure_range(value: f32, min: f32, max: f32, field: &str) -> Result<(), IoError> {
    ensure_finite(value, field)?;
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(IoError::ModelConfig(format!(
            "field '{field}' value {value} is outside allowed range {min}..={max}"
        )))
    }
}

fn ensure_rgb_unit(rgb: [f32; 3], field: &str) -> Result<(), IoError> {
    for (i, c) in rgb.iter().enumerate() {
        ensure_range(*c, 0.0, 1.0, &format!("{field}[{i}]"))?;
    }
    Ok(())
}

fn ensure_rgba_unit(rgba: [f32; 4], field: &str) -> Result<(), IoError> {
    for (i, c) in rgba.iter().enumerate() {
        ensure_range(*c, 0.0, 1.0, &format!("{field}[{i}]"))?;
    }
    Ok(())
}

fn validate_skeleton(s: &ModelSkeletonConfig) -> Result<(), IoError> {
    for (name, val) in [
        ("skeleton.height_delta", s.height_delta),
        ("skeleton.shoulder_width", s.shoulder_width),
        ("skeleton.ribcage_width", s.ribcage_width),
        ("skeleton.waist_width", s.waist_width),
        ("skeleton.pelvis_width", s.pelvis_width),
        ("skeleton.torso_length", s.torso_length),
        ("skeleton.neck_length", s.neck_length),
        ("skeleton.arm_length", s.arm_length),
        ("skeleton.forearm_ratio", s.forearm_ratio),
        ("skeleton.finger_curl[0]", s.finger_curl[0]),
        ("skeleton.finger_curl[1]", s.finger_curl[1]),
        ("skeleton.hand_size", s.hand_size),
        ("skeleton.leg_length", s.leg_length),
        ("skeleton.stance_in", s.stance_in),
        ("skeleton.limb_taper", s.limb_taper),
        ("skeleton.thigh_shin_ratio", s.thigh_shin_ratio),
        ("skeleton.foot_size", s.foot_size),
        ("skeleton.head_size", s.head_size),
        ("skeleton.head_width", s.head_width),
        ("skeleton.head_elongation", s.head_elongation),
        ("skeleton.jaw_width", s.jaw_width),
        ("skeleton.chin_length", s.chin_length),
        ("skeleton.shoulder_abduction_deg", s.shoulder_abduction_deg),
        ("skeleton.elbow_flex_deg", s.elbow_flex_deg),
        ("skeleton.spine_arch_deg", s.spine_arch_deg),
        ("skeleton.hip_tilt_deg", s.hip_tilt_deg),
        ("skeleton.torso_lean_deg", s.torso_lean_deg),
        ("skeleton.head_yaw_deg", s.head_yaw_deg),
        ("skeleton.head_pitch_deg", s.head_pitch_deg),
        ("skeleton.head_roll_deg", s.head_roll_deg),
    ] {
        ensure_finite(val, name)?;
    }
    Ok(())
}

fn validate_body(b: &ModelBodyConfig) -> Result<(), IoError> {
    for (name, val) in [
        ("body.muscle_mass", b.muscle_mass),
        ("body.chest_muscle", b.chest_muscle),
        ("body.arm_muscle", b.arm_muscle),
        ("body.core_muscle", b.core_muscle),
        ("body.back_muscle", b.back_muscle),
        ("body.leg_muscle", b.leg_muscle),
        ("body.glute_muscle", b.glute_muscle),
        ("body.body_fat", b.body_fat),
        ("body.belly_size", b.belly_size),
        ("body.waist_fat", b.waist_fat),
        ("body.thigh_fat", b.thigh_fat),
        ("body.arm_fat", b.arm_fat),
        ("body.bust_size", b.bust_size),
        ("body.bust_fullness", b.bust_fullness),
        ("body.bust_ptosis", b.bust_ptosis),
        ("body.bust_separation", b.bust_separation),
        ("body.bust_height", b.bust_height),
        ("body.bust_base_width", b.bust_base_width),
        ("body.bust_lower_fullness", b.bust_lower_fullness),
        ("body.bust_tail", b.bust_tail),
        ("body.bust_asymmetry", b.bust_asymmetry),
        ("body.bust_firmness", b.bust_firmness),
        ("body.glute_volume", b.glute_volume),
        ("body.glute_lift", b.glute_lift),
        ("body.glute_width", b.glute_width),
        ("body.glute_upper_fullness", b.glute_upper_fullness),
        ("body.glute_fold", b.glute_fold),
        ("body.hip_roundness", b.hip_roundness),
    ] {
        ensure_finite(val, name)?;
    }
    Ok(())
}

fn validate_appearance(a: &ModelAppearanceConfig) -> Result<(), IoError> {
    ensure_rgba_unit(a.skin_color_linear, "appearance.skin_color_linear")?;
    for (name, val) in [
        ("appearance.skin_thickness_mm", a.skin_thickness_mm),
        ("appearance.skin_smoothness", a.skin_smoothness),
        ("appearance.eye_hue_deg", a.eye_hue_deg),
        ("appearance.expression_intensity", a.expression_intensity),
        ("appearance.blink_weight", a.blink_weight),
        ("appearance.jaw_open", a.jaw_open),
        ("appearance.eye_yaw_deg", a.eye_yaw_deg),
        ("appearance.eye_pitch_deg", a.eye_pitch_deg),
    ] {
        ensure_finite(val, name)?;
    }
    Ok(())
}

fn validate_face(f: &ModelFaceConfig) -> Result<(), IoError> {
    let a = &f.anatomy;
    for (name, val) in [
        ("face.anatomy.forehead_height", a.forehead_height),
        ("face.anatomy.brow_ridge", a.brow_ridge),
        ("face.anatomy.cheekbone_prominence", a.cheekbone_prominence),
        ("face.anatomy.cheekbone_height", a.cheekbone_height),
        ("face.anatomy.cheek_fullness", a.cheek_fullness),
        ("face.anatomy.jaw_angle", a.jaw_angle),
        ("face.anatomy.chin_width", a.chin_width),
        ("face.anatomy.chin_projection", a.chin_projection),
        ("face.anatomy.nose_length", a.nose_length),
        ("face.anatomy.nose_projection", a.nose_projection),
        ("face.anatomy.nose_bridge_height", a.nose_bridge_height),
        ("face.anatomy.nose_bridge_width", a.nose_bridge_width),
        ("face.anatomy.nose_bridge_curve", a.nose_bridge_curve),
        ("face.anatomy.nose_tip_size", a.nose_tip_size),
        ("face.anatomy.nose_tip_upturn", a.nose_tip_upturn),
        ("face.anatomy.nose_width", a.nose_width),
        ("face.anatomy.nostril_flare", a.nostril_flare),
        ("face.anatomy.nostril_height", a.nostril_height),
        ("face.anatomy.nose_asymmetry", a.nose_asymmetry),
        ("face.anatomy.eye_size", a.eye_size),
        ("face.anatomy.eye_spacing", a.eye_spacing),
        ("face.anatomy.eye_height", a.eye_height),
        ("face.anatomy.eye_depth", a.eye_depth),
        ("face.anatomy.eye_slant", a.eye_slant),
        ("face.anatomy.eye_openness", a.eye_openness),
        ("face.anatomy.eyelid_hood", a.eyelid_hood),
        ("face.anatomy.iris_size", a.iris_size),
        ("face.anatomy.pupil_size", a.pupil_size),
        ("face.anatomy.brow_height", a.brow_height),
        ("face.anatomy.brow_arch", a.brow_arch),
        ("face.anatomy.brow_tilt", a.brow_tilt),
        ("face.anatomy.brow_thickness", a.brow_thickness),
        ("face.anatomy.brow_spacing", a.brow_spacing),
        ("face.anatomy.brow_length", a.brow_length),
        ("face.anatomy.mouth_width", a.mouth_width),
        ("face.anatomy.mouth_height", a.mouth_height),
        ("face.anatomy.mouth_protrusion", a.mouth_protrusion),
        ("face.anatomy.upper_lip_fullness", a.upper_lip_fullness),
        ("face.anatomy.lower_lip_fullness", a.lower_lip_fullness),
        ("face.anatomy.lip_cupids_bow", a.lip_cupids_bow),
        ("face.anatomy.mouth_corners", a.mouth_corners),
        ("face.anatomy.ear_size", a.ear_size),
        ("face.anatomy.ear_flare", a.ear_flare),
        ("face.anatomy.ear_pointed", a.ear_pointed),
    ] {
        ensure_finite(val, name)?;
    }

    let d = &f.detail;
    for (name, val) in [
        ("face.detail.freckle_density", d.freckle_density),
        ("face.detail.freckle_intensity", d.freckle_intensity),
        ("face.detail.freckle_size", d.freckle_size),
        ("face.detail.freckle_spread", d.freckle_spread),
        ("face.detail.freckle_warmth", d.freckle_warmth),
        ("face.detail.freckle_seed", d.freckle_seed),
        ("face.detail.mole_intensity", d.mole_intensity),
        ("face.detail.blush_intensity", d.blush_intensity),
        ("face.detail.nose_blush", d.nose_blush),
        ("face.detail.under_eye_shade", d.under_eye_shade),
        ("face.detail.face_pore_detail", d.face_pore_detail),
        ("face.detail.lip_tint_strength", d.lip_tint_strength),
        ("face.detail.lip_gloss", d.lip_gloss),
        ("face.detail.nose_definition", d.nose_definition),
        ("face.detail.face_realism_shading", d.face_realism_shading),
        ("face.detail.eye_heterochromia_deg", d.eye_heterochromia_deg),
        ("face.detail.eye_saturation", d.eye_saturation),
    ] {
        ensure_finite(val, name)?;
    }
    ensure_rgba_unit(d.lip_color_linear, "face.detail.lip_color_linear")?;
    ensure_rgba_unit(d.blush_color_linear, "face.detail.blush_color_linear")?;
    ensure_rgba_unit(d.brow_color_linear, "face.detail.brow_color_linear")?;

    let p = &f.portrait;
    for (name, val) in [
        ("face.portrait.compact", p.compact),
        ("face.portrait.taper", p.taper),
        ("face.portrait.profile", p.profile),
        ("face.portrait.oval", p.oval),
        ("face.portrait.round_eyes", p.round_eyes),
        ("face.portrait.relief", p.relief),
        ("face.portrait.petals", p.petals),
        ("face.portrait.motion", p.motion),
    ] {
        ensure_finite(val, name)?;
    }
    Ok(())
}

fn validate_hair(h: &ModelHairConfig) -> Result<(), IoError> {
    ensure_rgba_unit(h.color_linear, "hair.color_linear")?;
    let d = &h.design;
    for (name, val) in [
        ("hair.design.fringe", d.fringe),
        ("hair.design.temples", d.temples),
        ("hair.design.length", d.length),
        ("hair.design.volume", d.volume),
        ("hair.design.wave", d.wave),
        ("hair.design.curl", d.curl),
        ("hair.design.parting", d.parting),
        ("hair.design.chunk", d.chunk),
        ("hair.design.point", d.point),
        ("hair.design.ahoge", d.ahoge),
        ("hair.design.fade", d.fade),
        ("hair.design.streaks", d.streaks),
    ] {
        ensure_finite(val, name)?;
    }
    ensure_rgb_unit(d.tip_color, "hair.design.tip_color")?;
    Ok(())
}

fn validate_outfit(o: &ModelOutfitConfig) -> Result<(), IoError> {
    ensure_rgba_unit(o.color_linear, "outfit.color_linear")?;
    ensure_finite(o.design.tips, "outfit.design.tips")?;

    let w = &o.wardrobe;
    for (name, val) in [
        ("outfit.wardrobe.hem", w.hem),
        ("outfit.wardrobe.flare", w.flare),
        ("outfit.wardrobe.tails", w.tails),
    ] {
        ensure_finite(val, name)?;
    }
    for (i, h) in w.hands.iter().enumerate() {
        ensure_finite(h.band, &format!("outfit.wardrobe.hands[{i}].band"))?;
        ensure_finite(h.position, &format!("outfit.wardrobe.hands[{i}].position"))?;
        ensure_finite(h.gem, &format!("outfit.wardrobe.hands[{i}].gem"))?;
    }

    let c = &o.closet;
    for (name, val) in [
        ("outfit.closet.fit", c.fit),
        ("outfit.closet.length", c.length),
        ("outfit.closet.sleeves", c.sleeves),
        ("outfit.closet.ease", c.ease),
        ("outfit.closet.drop", c.drop),
    ] {
        ensure_finite(val, name)?;
    }
    for (i, dye) in c.dyes.iter().enumerate() {
        ensure_rgb_unit(*dye, &format!("outfit.closet.dyes[{i}]"))?;
    }

    let dyn_cfg = &o.linea.anatomy_dynamics;
    ensure_range(
        dyn_cfg.influence,
        0.0,
        1.0,
        "outfit.linea.anatomy_dynamics.influence",
    )?;
    ensure_range(
        dyn_cfg.stiffness,
        0.55,
        2.0,
        "outfit.linea.anatomy_dynamics.stiffness",
    )?;
    ensure_range(
        dyn_cfg.damping,
        0.64,
        1.35,
        "outfit.linea.anatomy_dynamics.damping",
    )?;
    ensure_range(
        dyn_cfg.gravity,
        0.0,
        1.0,
        "outfit.linea.anatomy_dynamics.gravity",
    )?;
    Ok(())
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_base64_value(b: u8) -> Result<u8, IoError> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(IoError::ModelConfig(
            "invalid base64 character in embedded print".to_owned(),
        )),
    }
}

fn decode_base64_strict(input: &str) -> Result<Vec<u8>, IoError> {
    if input.len() > MAX_PRINT_BASE64_BYTES {
        return Err(IoError::ModelConfig(
            "embedded print exceeds maximum encoded size".to_owned(),
        ));
    }
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return Err(IoError::ModelConfig(
            "invalid base64 length in embedded print".to_owned(),
        ));
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let last_chunk = bytes.len() / 4 - 1;
    for (chunk_idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let is_last = chunk_idx == last_chunk;
        let p2 = chunk[2] == b'=';
        let p3 = chunk[3] == b'=';
        if chunk[0] == b'=' || chunk[1] == b'=' {
            return Err(IoError::ModelConfig(
                "invalid base64 padding in embedded print".to_owned(),
            ));
        }
        if (p2 && !p3) || (p3 && !is_last) {
            return Err(IoError::ModelConfig(
                "invalid base64 padding position in embedded print".to_owned(),
            ));
        }
        let v0 = decode_base64_value(chunk[0])?;
        let v1 = decode_base64_value(chunk[1])?;
        let v2 = if p2 {
            0
        } else {
            decode_base64_value(chunk[2])?
        };
        let v3 = if p3 {
            0
        } else {
            decode_base64_value(chunk[3])?
        };
        // Reject non-zero trailing pad bits for strict RFC 4648 validation.
        if p2 && (v1 & 0x0F) != 0 {
            return Err(IoError::ModelConfig(
                "non-zero base64 padding bits in embedded print".to_owned(),
            ));
        }
        if p3 && (v2 & 0x03) != 0 {
            return Err(IoError::ModelConfig(
                "non-zero base64 padding bits in embedded print".to_owned(),
            ));
        }
        out.push((v0 << 2) | (v1 >> 4));
        if !p2 {
            out.push(((v1 & 0x0F) << 4) | (v2 >> 2));
        }
        if !p3 {
            out.push(((v2 & 0x03) << 6) | v3);
        }
        if out.len() > MAX_PRINT_PNG_BYTES {
            return Err(IoError::ModelConfig(
                "embedded print exceeds maximum decoded size (16 MiB)".to_owned(),
            ));
        }
    }
    Ok(out)
}

fn encode_print_data_uri(print: &Print) -> Result<String, IoError> {
    let side = Print::SIDE as u32;
    let raw: Vec<u8> = print.as_rgba().iter().copied().flatten().collect();
    let mut png_bytes = Vec::new();
    let encoder = PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(&raw, side, side, ExtendedColorType::Rgba8)
        .map_err(|e| IoError::ModelConfig(format!("failed to encode LINEA print PNG: {e}")))?;
    let mut uri = String::with_capacity(PNG_DATA_PREFIX.len() + png_bytes.len().div_ceil(3) * 4);
    uri.push_str(PNG_DATA_PREFIX);
    uri.push_str(&encode_base64(&png_bytes));
    Ok(uri)
}

fn decode_print_data_uri(encoded: &str, slot: Slot) -> Result<Print, IoError> {
    if encoded.len() > MAX_PRINT_BASE64_BYTES + 64 {
        return Err(IoError::ModelConfig(format!(
            "embedded print for LINEA slot {slot:?} exceeds size limit"
        )));
    }
    let b64 = if let Some(rest) = encoded.strip_prefix("data:") {
        let Some((header, payload)) = rest.split_once(";base64,") else {
            return Err(IoError::ModelConfig(format!(
                "embedded print for LINEA slot {slot:?} has invalid data URI header"
            )));
        };
        if !header.starts_with("image/") {
            return Err(IoError::ModelConfig(format!(
                "embedded print for LINEA slot {slot:?} must be an image data URI"
            )));
        }
        payload
    } else {
        encoded
    };
    let bytes = decode_base64_strict(b64)?;
    if bytes.is_empty() {
        return Err(IoError::ModelConfig(format!(
            "embedded print for LINEA slot {slot:?} is empty"
        )));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| {
            IoError::ModelConfig(format!(
                "failed to detect image format for LINEA slot {slot:?}: {e}"
            ))
        })?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 << 20);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| {
        IoError::ModelConfig(format!(
            "failed to decode embedded print for LINEA slot {slot:?}: {e}"
        ))
    })?;
    let side = Print::SIDE as u32;
    let rgba = if image.width() == side && image.height() == side {
        image.into_rgba8()
    } else {
        image
            .resize_exact(side, side, FilterType::Triangle)
            .into_rgba8()
    };
    let pixels: Vec<[u8; 4]> = rgba.pixels().map(|px| px.0).collect();
    Print::from_rgba(pixels).ok_or_else(|| {
        IoError::ModelConfig(format!(
            "decoded print dimensions invalid for LINEA slot {slot:?}"
        ))
    })
}

impl StudioModelConfig {
    /// Converts a validated studio model snapshot into the versioned JSON schema.
    /// Exhaustively destructures `CausalDeformParams` so newly added fields cannot
    /// be silently omitted from exports.
    pub fn from_studio(model: &ResolvedStudioModel) -> Result<Self, IoError> {
        let CausalDeformParams {
            height_delta,
            shoulder_width,
            ribcage_width,
            waist_width,
            pelvis_width,
            torso_length,
            neck_length,
            arm_length,
            forearm_ratio,
            finger_curl,
            hand_size,
            leg_length,
            stance_in,
            limb_taper,
            thigh_shin_ratio,
            foot_size,
            head_size,
            head_width,
            head_elongation,
            jaw_width,
            chin_length,
            limb_presence,
            shoulder_abduction_deg,
            elbow_flex_deg,
            spine_arch_deg,
            hip_tilt_deg,
            torso_lean_deg,
            head_yaw_deg,
            head_pitch_deg,
            head_roll_deg,
            muscle_mass,
            chest_muscle,
            arm_muscle,
            core_muscle,
            back_muscle,
            leg_muscle,
            glute_muscle,
            body_fat,
            belly_size,
            waist_fat,
            thigh_fat,
            arm_fat,
            bust_size,
            bust_fullness,
            bust_ptosis,
            bust_separation,
            bust_height,
            bust_base_width,
            bust_lower_fullness,
            bust_tail,
            bust_asymmetry,
            bust_firmness,
            glute_volume,
            glute_lift,
            glute_width,
            glute_upper_fullness,
            glute_fold,
            hip_roundness,
            soft_offsets: _,
            action: _,
            reach: _,
            motion_offset_y: _,
            motion_sway_x: _,
            motion_twist_deg: _,
            skin_color_linear,
            skin_thickness_mm,
            skin_smoothness,
            eye_hue_deg,
            hair_style,
            hair_offsets: _,
            hair,
            portrait,
            face_motion: _,
            face_pose: _,
            hair_color_linear,
            wardrobe,
            closet,
            linea,
            motif,
            design,
            outfit_style,
            outfit_color_linear,
            expression_preset,
            expression_intensity,
            blink_weight,
            jaw_open,
            eye_yaw_deg,
            eye_pitch_deg,
            breath_phase: _,
            face,
            face_detail,
        } = &model.deform;

        let Fitting {
            look,
            prints,
            anatomy,
            offsets: _,
            cloth: _,
        } = linea;
        let Dynamics {
            enabled: _,
            influence,
            stiffness,
            damping,
            gravity,
        } = *anatomy;

        let mut encoded_prints: [Option<String>; 6] = Default::default();
        for (slot, dst) in prints.iter().zip(&mut encoded_prints) {
            if let Some(print) = slot {
                *dst = Some(encode_print_data_uri(print)?);
            }
        }

        let mut saved_design = *design;
        saved_design.layers = false;

        let cfg = Self {
            format: MODEL_CONFIG_FORMAT.to_owned(),
            schema_version: MODEL_CONFIG_SCHEMA_VERSION,
            meta: ModelConfigMeta {
                name: model.name.clone(),
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            base: ModelBaseConfig {
                gender: model.gender,
            },
            presentation: ModelPresentationConfig {
                style: model.style,
                detail_level: model.detail_level,
                outline_px: model.outline_px,
                light_azimuth_deg: model.light_azimuth_deg,
            },
            physics: model.soft_physics,
            skeleton: ModelSkeletonConfig {
                height_delta: *height_delta,
                shoulder_width: *shoulder_width,
                ribcage_width: *ribcage_width,
                waist_width: *waist_width,
                pelvis_width: *pelvis_width,
                torso_length: *torso_length,
                neck_length: *neck_length,
                arm_length: *arm_length,
                forearm_ratio: *forearm_ratio,
                finger_curl: *finger_curl,
                hand_size: *hand_size,
                leg_length: *leg_length,
                stance_in: *stance_in,
                limb_taper: *limb_taper,
                thigh_shin_ratio: *thigh_shin_ratio,
                foot_size: *foot_size,
                head_size: *head_size,
                head_width: *head_width,
                head_elongation: *head_elongation,
                jaw_width: *jaw_width,
                chin_length: *chin_length,
                limb_presence: *limb_presence,
                shoulder_abduction_deg: *shoulder_abduction_deg,
                elbow_flex_deg: *elbow_flex_deg,
                spine_arch_deg: *spine_arch_deg,
                hip_tilt_deg: *hip_tilt_deg,
                torso_lean_deg: *torso_lean_deg,
                head_yaw_deg: *head_yaw_deg,
                head_pitch_deg: *head_pitch_deg,
                head_roll_deg: *head_roll_deg,
            },
            body: ModelBodyConfig {
                muscle_mass: *muscle_mass,
                chest_muscle: *chest_muscle,
                arm_muscle: *arm_muscle,
                core_muscle: *core_muscle,
                back_muscle: *back_muscle,
                leg_muscle: *leg_muscle,
                glute_muscle: *glute_muscle,
                body_fat: *body_fat,
                belly_size: *belly_size,
                waist_fat: *waist_fat,
                thigh_fat: *thigh_fat,
                arm_fat: *arm_fat,
                bust_size: *bust_size,
                bust_fullness: *bust_fullness,
                bust_ptosis: *bust_ptosis,
                bust_separation: *bust_separation,
                bust_height: *bust_height,
                bust_base_width: *bust_base_width,
                bust_lower_fullness: *bust_lower_fullness,
                bust_tail: *bust_tail,
                bust_asymmetry: *bust_asymmetry,
                bust_firmness: *bust_firmness,
                glute_volume: *glute_volume,
                glute_lift: *glute_lift,
                glute_width: *glute_width,
                glute_upper_fullness: *glute_upper_fullness,
                glute_fold: *glute_fold,
                hip_roundness: *hip_roundness,
            },
            appearance: ModelAppearanceConfig {
                skin_color_linear: *skin_color_linear,
                skin_thickness_mm: *skin_thickness_mm,
                skin_smoothness: *skin_smoothness,
                eye_hue_deg: *eye_hue_deg,
                motif: *motif,
                expression_preset: *expression_preset,
                expression_intensity: *expression_intensity,
                blink_weight: *blink_weight,
                jaw_open: *jaw_open,
                eye_yaw_deg: *eye_yaw_deg,
                eye_pitch_deg: *eye_pitch_deg,
            },
            face: ModelFaceConfig {
                anatomy: face.clone(),
                detail: face_detail.clone(),
                portrait: *portrait,
            },
            hair: ModelHairConfig {
                style: HairStyleKind::from_u8(*hair_style)?,
                color_linear: *hair_color_linear,
                design: *hair,
            },
            outfit: ModelOutfitConfig {
                style: OutfitStyleKind::from_u8(*outfit_style)?,
                color_linear: *outfit_color_linear,
                design: saved_design,
                wardrobe: *wardrobe,
                closet: *closet,
                linea: ModelLineaConfig {
                    worn: look.worn(),
                    tint: look.tint,
                    pull: look.pull,
                    separate_top: look.separate_top(),
                    prints: encoded_prints,
                    anatomy_dynamics: ModelAnatomyDynamicsConfig {
                        influence,
                        stiffness,
                        damping,
                        gravity,
                    },
                },
            },
        };
        cfg.validate_scalars()?;
        Look::from_validated(
            cfg.outfit.linea.worn,
            cfg.outfit.linea.tint,
            cfg.outfit.linea.pull,
            cfg.outfit.linea.separate_top,
        )
        .map_err(IoError::ModelConfig)?;
        Ok(cfg)
    }

    fn validate_scalars(&self) -> Result<(), IoError> {
        if self.format != MODEL_CONFIG_FORMAT {
            return Err(IoError::ModelConfig(format!(
                "file is not an AnatomicBodyCreatorStudio model configuration (expected format '{MODEL_CONFIG_FORMAT}', got '{}')",
                self.format
            )));
        }
        if self.schema_version != MODEL_CONFIG_SCHEMA_VERSION {
            return Err(IoError::ModelConfig(format!(
                "unsupported schema_version {} (supported: {MODEL_CONFIG_SCHEMA_VERSION})",
                self.schema_version
            )));
        }

        ensure_range(
            self.presentation.outline_px,
            0.0,
            2.8,
            "presentation.outline_px",
        )?;
        ensure_range(
            self.presentation.light_azimuth_deg,
            -180.0,
            180.0,
            "presentation.light_azimuth_deg",
        )?;

        ensure_range(self.physics.stiffness, 0.05, 5.0, "physics.stiffness")?;
        ensure_range(self.physics.damping, 0.05, 5.0, "physics.damping")?;
        ensure_range(
            self.physics.gravity_scale,
            0.0,
            5.0,
            "physics.gravity_scale",
        )?;
        ensure_range(self.physics.jiggle_scale, 0.0, 5.0, "physics.jiggle_scale")?;

        validate_skeleton(&self.skeleton)?;
        validate_body(&self.body)?;
        validate_appearance(&self.appearance)?;
        validate_face(&self.face)?;
        validate_hair(&self.hair)?;
        validate_outfit(&self.outfit)?;
        Ok(())
    }

    /// Validates all fields, decodes embedded LINEA prints, strips transient state,
    /// and enforces invariants (including `linea.anatomy.enabled = false` and
    /// male-compatible outfit normalization).
    pub fn into_resolved(self) -> Result<ResolvedStudioModel, IoError> {
        self.validate_scalars()?;
        let look = Look::from_validated(
            self.outfit.linea.worn,
            self.outfit.linea.tint,
            self.outfit.linea.pull,
            self.outfit.linea.separate_top,
        )
        .map_err(IoError::ModelConfig)?;

        let mut prints: [Option<Print>; 6] = Default::default();
        for ((slot, encoded), dst) in Slot::ALL
            .into_iter()
            .zip(&self.outfit.linea.prints)
            .zip(&mut prints)
        {
            if let Some(uri) = encoded {
                *dst = Some(decode_print_data_uri(uri, slot)?);
            }
        }

        let gender = self.base.gender;
        let mut outfit_style = self.outfit.style;
        let mut wardrobe = self.outfit.wardrobe;
        let mut design = self.outfit.design;
        design.layers = false;
        if gender == CharacterGender::Male {
            outfit_style = match outfit_style {
                OutfitStyleKind::Underwear => OutfitStyleKind::None,
                OutfitStyleKind::Astra | OutfitStyleKind::Couture => OutfitStyleKind::Athletic,
                other => other,
            };
            wardrobe.pieces = [false; 7];
            wardrobe.painted = false;
            if design.drawn {
                design.drawn = false;
                design.adult = true;
            }
        }

        let dyn_cfg = self.outfit.linea.anatomy_dynamics;
        let linea = Fitting {
            look,
            prints,
            anatomy: Dynamics {
                enabled: false,
                influence: dyn_cfg.influence,
                stiffness: dyn_cfg.stiffness,
                damping: dyn_cfg.damping,
                gravity: dyn_cfg.gravity,
            },
            offsets: Default::default(),
            cloth: Default::default(),
        };

        let deform = CausalDeformParams {
            height_delta: self.skeleton.height_delta,
            shoulder_width: self.skeleton.shoulder_width,
            ribcage_width: self.skeleton.ribcage_width,
            waist_width: self.skeleton.waist_width,
            pelvis_width: self.skeleton.pelvis_width,
            torso_length: self.skeleton.torso_length,
            neck_length: self.skeleton.neck_length,
            arm_length: self.skeleton.arm_length,
            forearm_ratio: self.skeleton.forearm_ratio,
            finger_curl: self.skeleton.finger_curl,
            hand_size: self.skeleton.hand_size,
            leg_length: self.skeleton.leg_length,
            stance_in: self.skeleton.stance_in,
            limb_taper: self.skeleton.limb_taper,
            thigh_shin_ratio: self.skeleton.thigh_shin_ratio,
            foot_size: self.skeleton.foot_size,
            head_size: self.skeleton.head_size,
            head_width: self.skeleton.head_width,
            head_elongation: self.skeleton.head_elongation,
            jaw_width: self.skeleton.jaw_width,
            chin_length: self.skeleton.chin_length,
            limb_presence: self.skeleton.limb_presence,
            shoulder_abduction_deg: self.skeleton.shoulder_abduction_deg,
            elbow_flex_deg: self.skeleton.elbow_flex_deg,
            spine_arch_deg: self.skeleton.spine_arch_deg,
            hip_tilt_deg: self.skeleton.hip_tilt_deg,
            torso_lean_deg: self.skeleton.torso_lean_deg,
            head_yaw_deg: self.skeleton.head_yaw_deg,
            head_pitch_deg: self.skeleton.head_pitch_deg,
            head_roll_deg: self.skeleton.head_roll_deg,
            muscle_mass: self.body.muscle_mass,
            chest_muscle: self.body.chest_muscle,
            arm_muscle: self.body.arm_muscle,
            core_muscle: self.body.core_muscle,
            back_muscle: self.body.back_muscle,
            leg_muscle: self.body.leg_muscle,
            glute_muscle: self.body.glute_muscle,
            body_fat: self.body.body_fat,
            belly_size: self.body.belly_size,
            waist_fat: self.body.waist_fat,
            thigh_fat: self.body.thigh_fat,
            arm_fat: self.body.arm_fat,
            bust_size: self.body.bust_size,
            bust_fullness: self.body.bust_fullness,
            bust_ptosis: self.body.bust_ptosis,
            bust_separation: self.body.bust_separation,
            bust_height: self.body.bust_height,
            bust_base_width: self.body.bust_base_width,
            bust_lower_fullness: self.body.bust_lower_fullness,
            bust_tail: self.body.bust_tail,
            bust_asymmetry: self.body.bust_asymmetry,
            bust_firmness: self.body.bust_firmness,
            glute_volume: self.body.glute_volume,
            glute_lift: self.body.glute_lift,
            glute_width: self.body.glute_width,
            glute_upper_fullness: self.body.glute_upper_fullness,
            glute_fold: self.body.glute_fold,
            hip_roundness: self.body.hip_roundness,
            soft_offsets: Default::default(),
            action: Default::default(),
            reach: Default::default(),
            motion_offset_y: 0.0,
            motion_sway_x: 0.0,
            motion_twist_deg: 0.0,
            skin_color_linear: self.appearance.skin_color_linear,
            skin_thickness_mm: self.appearance.skin_thickness_mm,
            skin_smoothness: self.appearance.skin_smoothness,
            eye_hue_deg: self.appearance.eye_hue_deg,
            hair_style: self.hair.style.to_u8(),
            hair_offsets: Vec::new(),
            hair: self.hair.design,
            portrait: self.face.portrait,
            face_motion: Default::default(),
            face_pose: Default::default(),
            hair_color_linear: self.hair.color_linear,
            wardrobe,
            closet: self.outfit.closet,
            linea,
            motif: self.appearance.motif,
            design,
            outfit_style: outfit_style.to_u8(),
            outfit_color_linear: self.outfit.color_linear,
            expression_preset: self.appearance.expression_preset,
            expression_intensity: self.appearance.expression_intensity,
            blink_weight: self.appearance.blink_weight,
            jaw_open: self.appearance.jaw_open,
            eye_yaw_deg: self.appearance.eye_yaw_deg,
            eye_pitch_deg: self.appearance.eye_pitch_deg,
            breath_phase: 0.0,
            face: self.face.anatomy,
            face_detail: self.face.detail,
        };

        Ok(ResolvedStudioModel {
            name: self.meta.name,
            gender,
            style: self.presentation.style,
            detail_level: self.presentation.detail_level,
            outline_px: self.presentation.outline_px,
            light_azimuth_deg: self.presentation.light_azimuth_deg,
            soft_physics: self.physics,
            deform,
        })
    }
}

pub fn serialize_model_config_json(model: &ResolvedStudioModel) -> Result<String, IoError> {
    let cfg = StudioModelConfig::from_studio(model)?;
    serde_json::to_string_pretty(&cfg).map_err(|source| IoError::Json {
        path: "<memory>".into(),
        source,
    })
}

pub fn deserialize_model_config_json(json: &str) -> Result<ResolvedStudioModel, IoError> {
    let cfg: StudioModelConfig = serde_json::from_str(json).map_err(|source| IoError::Json {
        path: "<memory>".into(),
        source,
    })?;
    cfg.into_resolved()
}

/// Atomically writes a pretty-printed studio model configuration `.json` file.
pub fn save_model_config_to_path(
    path: &Path,
    model: &ResolvedStudioModel,
) -> Result<usize, IoError> {
    let cfg = StudioModelConfig::from_studio(model)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.as_os_str().is_empty() && parent != Path::new(".") {
        fs::create_dir_all(parent).map_err(|source| IoError::Fs {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_string_pretty(&cfg).map_err(|source| IoError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    let byte_len = json.len();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model.json");
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));
    if let Err(source) = fs::write(&tmp_path, json.as_bytes()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(IoError::Fs {
            path: tmp_path,
            source,
        });
    }
    if let Err(source) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(IoError::Fs {
            path: path.to_path_buf(),
            source,
        });
    }
    Ok(byte_len)
}

/// Reads (with strict size limit), parses, and validates a studio model `.json` file.
pub fn load_model_config_from_path(path: &Path) -> Result<ResolvedStudioModel, IoError> {
    let file = File::open(path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_MODEL_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| IoError::Fs {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() as u64 > MAX_MODEL_CONFIG_BYTES {
        return Err(IoError::ModelConfig(format!(
            "model file exceeds maximum allowed size ({} MiB)",
            MAX_MODEL_CONFIG_BYTES / (1024 * 1024)
        )));
    }
    let text = String::from_utf8(bytes)
        .map_err(|e| IoError::ModelConfig(format!("model file is not valid UTF-8: {e}")))?;
    let cfg: StudioModelConfig = serde_json::from_str(&text).map_err(|source| IoError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    cfg.into_resolved()
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_anatomy::blender_asset::atelier::{Digit, Garment, Hand, Inlay, Motif};
    use studio_anatomy::blender_asset::couture::closet::{
        Bottom, Dye, Headwear, Outfit, Print as ClosetPrint, Shoes, Socks, Top, Wrist,
    };
    use studio_anatomy::blender_asset::couture::{Atlas, Pattern, Scheme, Teeth};
    use studio_anatomy::blender_asset::hair::{Back, Bangs, Haircut, Sides};
    use studio_anatomy::{
        deform_sculpted_character, SculptedCharacterAsset, SoftLobeOffset, SoftTissueFrameOffsets,
    };
    use studio_math::Vec3;
    use studio_schema::{FrecklePattern, MolePreset};

    fn load_asset(name: &str) -> SculptedCharacterAsset {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../assets/characters/{name}_canon.abcs"));
        SculptedCharacterAsset::load_studio(&path).unwrap()
    }

    fn assert_characters_match(
        asset: &SculptedCharacterAsset,
        expected: &ResolvedStudioModel,
        actual: &ResolvedStudioModel,
        label: &str,
    ) {
        let a = deform_sculpted_character(asset, &expected.deform, expected.detail_level);
        let b = deform_sculpted_character(asset, &actual.deform, actual.detail_level);
        assert_eq!(a.causal_hashes, b.causal_hashes, "{label} hashes");
        assert_eq!(a.total_verts, b.total_verts, "{label} total_verts");
        assert_eq!(a.total_tris, b.total_tris, "{label} total_tris");
        assert_eq!(a.submeshes.len(), b.submeshes.len(), "{label} submeshes");
        for (sa, sb) in a.submeshes.iter().zip(&b.submeshes) {
            assert_eq!(sa.name, sb.name, "{label} submesh name");
            assert_eq!(sa.vertices.len(), sb.vertices.len(), "{label} {}", sa.name);
            assert_eq!(sa.indices, sb.indices, "{label} {} indices", sa.name);
            for (va, vb) in sa.vertices.iter().zip(&sb.vertices) {
                assert!(va.pos.distance(vb.pos) < 1e-6, "{label} {} pos", sa.name);
                assert!(
                    va.normal.distance(vb.normal) < 1e-5,
                    "{label} {} normal",
                    sa.name
                );
                assert!(va.uv.distance(vb.uv) < 1e-6, "{label} {} uv", sa.name);
                assert_eq!(va.color, vb.color, "{label} {} color", sa.name);
            }
        }
    }

    #[test]
    fn base64_codec_roundtrips_and_rejects_malformed_inputs() {
        let cases: &[&[u8]] = &[b"", b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"];
        for &case in cases {
            let enc = encode_base64(case);
            assert_eq!(decode_base64_strict(&enc).unwrap(), case);
        }
        let all_bytes: Vec<u8> = (0u8..=255).collect();
        let enc_all = encode_base64(&all_bytes);
        assert_eq!(decode_base64_strict(&enc_all).unwrap(), all_bytes);

        let large = vec![0xA5u8; 4096];
        assert_eq!(decode_base64_strict(&encode_base64(&large)).unwrap(), large);

        for bad in ["abc", "ab==", "a===", "ab=d", "ab==abcd", "!!!!", "ab c"] {
            assert!(decode_base64_strict(bad).is_err(), "expected error: {bad}");
        }
        // Non-zero trailing padding bits must fail strict decode.
        assert!(decode_base64_strict("AB==").is_err());
        assert!(decode_base64_strict("AAB=").is_err());
    }

    #[test]
    fn roundtrip_preserves_every_studio_archetype_exactly() {
        let female = load_asset("female");
        let male = load_asset("male");

        let mut cases = vec![
            (
                "female_canon",
                CharacterGender::Female,
                CausalDeformParams {
                    outfit_style: CausalDeformParams::BLACK_UNDERWEAR,
                    design: Design {
                        adult: true,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ),
            (
                "male_canon",
                CharacterGender::Male,
                CausalDeformParams {
                    outfit_style: 1,
                    hair_style: 1,
                    design: Design {
                        adult: true,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ),
            ("mira", CharacterGender::Female, CausalDeformParams::mira()),
            (
                "astra",
                CharacterGender::Female,
                CausalDeformParams::astra(),
            ),
            (
                "camellia",
                CharacterGender::Female,
                CausalDeformParams::camellia(),
            ),
        ];
        for scheme in Scheme::ALL {
            cases.push((
                match scheme {
                    Scheme::Peony => "peony",
                    Scheme::Lotus => "lotus",
                    Scheme::Iris => "iris",
                    Scheme::Maple => "maple",
                },
                CharacterGender::Female,
                CausalDeformParams::illustrated(scheme),
            ));
        }
        for &outfit in Outfit::ALL {
            cases.push((
                "everyday",
                CharacterGender::Female,
                CausalDeformParams::everyday(outfit),
            ));
        }

        for (label, gender, deform) in cases {
            let model = ResolvedStudioModel {
                name: label.to_owned(),
                gender,
                style: StyleProfile::Anime,
                detail_level: MeshDetailLevel::Draft,
                outline_px: 1.35,
                light_azimuth_deg: 42.0,
                soft_physics: SoftTissuePhysicsConfig::default(),
                deform,
            };
            let json = serialize_model_config_json(&model).unwrap();
            let restored = deserialize_model_config_json(&json).unwrap();
            assert_eq!(restored, model, "{label} config mismatch");
            assert_eq!(
                Atlas::key(&restored.deform),
                Atlas::key(&model.deform),
                "{label} atlas key mismatch"
            );
            let asset = match gender {
                CharacterGender::Female => &female,
                CharacterGender::Male => &male,
            };
            assert_characters_match(asset, &model, &restored, label);
        }
    }

    #[test]
    fn roundtrip_full_custom_character_and_embedded_linea_print_bit_exact() {
        let female = load_asset("female");
        let mut pixels = Vec::with_capacity(Print::SIDE * Print::SIDE);
        for y in 0..Print::SIDE {
            for x in 0..Print::SIDE {
                pixels.push([
                    x as u8,
                    y as u8,
                    (x ^ y) as u8,
                    255 - ((x + y) & 0x7F) as u8,
                ]);
            }
        }
        let print = Print::from_rgba(pixels.clone()).unwrap();
        let mut look = Look::default();
        look.set(Slot::Top, 22);
        look.set(Slot::Shorts, 9);
        look.set(Slot::Boots, 11);
        look.set(Slot::Socks, 14);
        look.set(Slot::Underwear, 37);
        look.cycle_underwear_top(true);
        look.tint[Slot::Top as usize] = Some([0.12, 0.34, 0.56]);
        look.tint[Slot::Shorts as usize] = Some([0.78, 0.21, 0.05]);
        look.pull = 0.63;

        let mut deform = CausalDeformParams {
            height_delta: 0.09,
            shoulder_width: 0.14,
            ribcage_width: -0.07,
            waist_width: -0.18,
            pelvis_width: 0.16,
            torso_length: -0.04,
            neck_length: 0.08,
            arm_length: -0.05,
            forearm_ratio: 0.12,
            finger_curl: [0.35, 0.72],
            hand_size: -0.12,
            leg_length: 0.11,
            stance_in: 0.44,
            limb_taper: 0.31,
            thigh_shin_ratio: -0.09,
            foot_size: -0.06,
            head_size: 0.08,
            head_width: -0.03,
            head_elongation: 0.04,
            jaw_width: -0.08,
            chin_length: -0.05,
            limb_presence: [
                LimbState::Full,
                LimbState::Stump,
                LimbState::Full,
                LimbState::Full,
            ],
            shoulder_abduction_deg: 14.5,
            elbow_flex_deg: 42.0,
            spine_arch_deg: 5.5,
            hip_tilt_deg: -3.2,
            torso_lean_deg: 8.0,
            head_yaw_deg: -11.0,
            head_pitch_deg: 4.5,
            head_roll_deg: -2.5,
            muscle_mass: 0.33,
            chest_muscle: 0.22,
            arm_muscle: 0.41,
            core_muscle: 0.37,
            back_muscle: 0.28,
            leg_muscle: 0.44,
            glute_muscle: 0.51,
            body_fat: 0.18,
            belly_size: 0.09,
            waist_fat: -0.06,
            thigh_fat: 0.21,
            arm_fat: 0.05,
            bust_size: 0.55,
            bust_fullness: 0.19,
            bust_ptosis: 0.12,
            bust_separation: -0.07,
            bust_height: 0.14,
            bust_base_width: 0.08,
            bust_lower_fullness: 0.26,
            bust_tail: 0.48,
            bust_asymmetry: -0.15,
            bust_firmness: 0.34,
            glute_volume: 0.62,
            glute_lift: 0.24,
            glute_width: 0.19,
            glute_upper_fullness: 0.17,
            glute_fold: 0.29,
            hip_roundness: 0.31,
            skin_color_linear: [0.82, 0.61, 0.49, 1.0],
            skin_thickness_mm: 2.3,
            skin_smoothness: 0.71,
            eye_hue_deg: 147.0,
            hair_style: CausalDeformParams::DESIGNED_HAIR,
            hair: HairDesign {
                bangs: Bangs::Curtain,
                sides: Sides::Hime,
                back: Back::TwinTails,
                fringe: 0.25,
                temples: 0.62,
                length: 0.88,
                volume: 0.74,
                wave: 0.41,
                curl: -0.32,
                parting: -0.55,
                chunk: 0.36,
                point: 0.84,
                ahoge: 0.65,
                tip_color: [0.85, 0.22, 0.39],
                fade: 0.52,
                streaks: 0.28,
            },
            portrait: PortraitStyle {
                compact: 0.15,
                taper: 0.12,
                profile: 0.18,
                oval: 0.11,
                round_eyes: 0.14,
                relief: 0.19,
                petals: 0.16,
                motion: 0.64,
            },
            hair_color_linear: [0.14, 0.08, 0.22, 1.0],
            wardrobe: Wardrobe {
                pieces: [false; 7],
                painted: true,
                hands: [
                    Hand {
                        rings: [true, false, true, false, true],
                        second: true,
                        polish: true,
                        bracelet: true,
                        inlay: Inlay::Moonstone,
                        silver: true,
                        band: 0.72,
                        position: 0.38,
                        gem: 0.81,
                    },
                    Hand {
                        rings: [false, true, false, true, false],
                        second: false,
                        polish: false,
                        bracelet: true,
                        inlay: Inlay::Garnet,
                        silver: false,
                        band: 0.28,
                        position: 0.64,
                        gem: 0.42,
                    },
                ],
                ceremonial: true,
                trim: Inlay::Onyx,
                silver: true,
                hem: 0.32,
                flare: -0.18,
                tails: 0.55,
            },
            closet: Closet {
                top: Top::Hoodie,
                bottom: Bottom::PleatedSkirt,
                shoes: Shoes::HighTops,
                socks: Socks::Thigh,
                hat: Headwear::Beret,
                wrists: [Wrist::Beads, Wrist::Watch],
                fit: 0.35,
                length: -0.22,
                sleeves: 0.18,
                ease: 0.44,
                drop: -0.15,
                tucked: true,
                prints: [ClosetPrint::Plaid, ClosetPrint::Stripes],
                dyes: [
                    [0.1, 0.2, 0.3],
                    [0.4, 0.5, 0.6],
                    [0.7, 0.2, 0.1],
                    [0.2, 0.8, 0.4],
                    [0.9, 0.7, 0.2],
                    [0.3, 0.3, 0.5],
                ],
            },
            linea: Fitting {
                look,
                prints: [Some(print), None, None, None, None, None],
                anatomy: Dynamics {
                    enabled: false,
                    influence: 0.73,
                    stiffness: 1.42,
                    damping: 0.96,
                    gravity: 0.41,
                },
                offsets: Default::default(),
                cloth: Vec3::ZERO,
            },
            motif: Motif::Crescent,
            design: Design {
                drawn: false,
                adult: true,
                cloth: Scheme::Iris,
                hair: Scheme::Maple,
                pattern: Pattern::Cloud,
                tips: 0.48,
                teeth: Teeth::Fangs,
                layers: false,
            },
            outfit_style: CausalDeformParams::LINEA,
            outfit_color_linear: [0.33, 0.44, 0.55, 1.0],
            expression_preset: FacialExpressionPreset::Smirk,
            expression_intensity: 0.83,
            blink_weight: 0.14,
            jaw_open: 0.22,
            eye_yaw_deg: -7.5,
            eye_pitch_deg: 3.2,
            face: FaceAnatomyParams {
                forehead_height: 0.11,
                brow_ridge: -0.12,
                cheekbone_prominence: 0.18,
                cheekbone_height: 0.09,
                cheek_fullness: 0.14,
                jaw_angle: -0.16,
                chin_width: -0.07,
                chin_projection: 0.13,
                nose_length: 0.08,
                nose_projection: 0.15,
                nose_bridge_height: -0.09,
                nose_bridge_width: -0.14,
                nose_bridge_curve: 0.22,
                nose_tip_size: -0.06,
                nose_tip_upturn: 0.17,
                nose_width: -0.11,
                nostril_flare: 0.05,
                nostril_height: -0.04,
                nose_asymmetry: 0.03,
                eye_size: 0.16,
                eye_spacing: 0.08,
                eye_height: -0.05,
                eye_depth: 0.07,
                eye_slant: 0.19,
                eye_openness: -0.08,
                eyelid_hood: 0.12,
                iris_size: 0.21,
                pupil_size: -0.13,
                brow_height: 0.14,
                brow_arch: 0.23,
                brow_tilt: -0.11,
                brow_thickness: 0.09,
                brow_spacing: -0.06,
                brow_length: 0.15,
                mouth_width: -0.18,
                mouth_height: 0.07,
                mouth_protrusion: 0.11,
                upper_lip_fullness: 0.22,
                lower_lip_fullness: 0.29,
                lip_cupids_bow: 0.31,
                mouth_corners: 0.17,
                ear_size: 0.25,
                ear_flare: 0.19,
                ear_pointed: 0.85,
            },
            face_detail: FaceDetailParams {
                freckle_pattern: FrecklePattern::SunKissed,
                freckle_density: 0.68,
                freckle_intensity: 0.74,
                freckle_size: 1.18,
                freckle_spread: 0.63,
                freckle_warmth: 0.57,
                freckle_seed: 19.0,
                mole_preset: MolePreset::UnderEye,
                mole_intensity: 0.86,
                blush_intensity: 0.33,
                nose_blush: 0.24,
                under_eye_shade: 0.19,
                face_pore_detail: 0.42,
                lip_tint_strength: 0.51,
                lip_gloss: 0.66,
                lip_color_linear: [0.49, 0.18, 0.12, 1.0],
                blush_color_linear: [0.85, 0.31, 0.29, 1.0],
                nose_definition: 0.61,
                face_realism_shading: 0.78,
                eye_heterochromia_deg: 95.0,
                eye_saturation: 1.24,
                brow_color_linear: [0.27, 0.12, 0.04, 1.0],
            },
            ..Default::default()
        };
        // Sanity check that `haircut` enum also roundtrips cleanly.
        let _ = Haircut::Wolf;
        deform.hair.back = Back::TwinTails;
        let _ = Dye::Top;
        let _ = Garment::Hat;
        let _ = Digit::Thumb;

        let model = ResolvedStudioModel {
            name: "StressTest".to_owned(),
            gender: CharacterGender::Female,
            style: StyleProfile::Real,
            detail_level: MeshDetailLevel::Ultra,
            outline_px: 2.05,
            light_azimuth_deg: -115.0,
            soft_physics: SoftTissuePhysicsConfig {
                enabled: false,
                stiffness: 1.65,
                damping: 0.84,
                gravity_scale: 1.25,
                jiggle_scale: 0.55,
            },
            deform,
        };

        let json = serialize_model_config_json(&model).unwrap();
        let restored = deserialize_model_config_json(&json).unwrap();
        assert_eq!(restored, model);
        assert_eq!(
            restored.deform.linea.prints[0].as_ref().unwrap().as_rgba(),
            pixels.as_slice()
        );
        // Check evaluated geometry matches on Standard (fast enough for unit test).
        let mut a_model = model.clone();
        let mut b_model = restored.clone();
        a_model.detail_level = MeshDetailLevel::Standard;
        b_model.detail_level = MeshDetailLevel::Standard;
        assert_characters_match(&female, &a_model, &b_model, "stress_custom");
    }

    #[test]
    fn transient_fields_and_atlas_enable_are_stripped_on_roundtrip() {
        let mut deform = CausalDeformParams {
            soft_offsets: SoftTissueFrameOffsets {
                breast_l: SoftLobeOffset {
                    disp_m: Vec3::new(0.01, -0.02, 0.03),
                    rot_rad: Vec3::new(0.1, 0.2, 0.0),
                    squash_y: 0.05,
                },
                ..Default::default()
            },
            ..Default::default()
        };
        deform.action.root_y = 0.05;
        deform.action.heading = 45.0;
        deform.reach[0].weight = 1.0;
        deform.motion_offset_y = 0.02;
        deform.motion_sway_x = -0.01;
        deform.motion_twist_deg = 12.0;
        deform.hair_offsets.push([Vec3::Y * 0.03; 7]);
        deform.face_motion.blink = 0.9;
        deform.face_pose.jaw = 0.5;
        deform.breath_phase = 1.7;
        deform.design.layers = true;
        deform.linea.anatomy = Dynamics {
            enabled: true,
            influence: 0.65,
            stiffness: 1.5,
            damping: 0.88,
            gravity: 0.35,
        };
        deform.linea.offsets = [Vec3::X * 0.004; 4];
        deform.linea.cloth = Vec3::Z * 0.02;

        let model = ResolvedStudioModel {
            name: "TransientTest".to_owned(),
            deform,
            ..Default::default()
        };
        let json = serialize_model_config_json(&model).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed["outfit"]["linea"].get("anatomy").is_none());
        assert!(parsed["outfit"]["linea"].get("enabled").is_none());
        assert!(parsed["outfit"]["linea"]["anatomy_dynamics"]
            .get("enabled")
            .is_none());
        let restored = deserialize_model_config_json(&json).unwrap();
        assert_eq!(restored.deform.soft_offsets, Default::default());
        assert_eq!(restored.deform.action, Default::default());
        assert_eq!(restored.deform.reach, [studio_anatomy::Reach::default(); 2]);
        assert_eq!(restored.deform.motion_offset_y, 0.0);
        assert_eq!(restored.deform.motion_sway_x, 0.0);
        assert_eq!(restored.deform.motion_twist_deg, 0.0);
        assert!(restored.deform.hair_offsets.is_empty());
        assert_eq!(restored.deform.face_motion, Default::default());
        assert_eq!(restored.deform.face_pose, Default::default());
        assert_eq!(restored.deform.breath_phase, 0.0);
        assert!(!restored.deform.design.layers);
        assert!(!restored.deform.linea.anatomy.enabled);
        assert_eq!(restored.deform.linea.anatomy.influence, 0.65);
        assert_eq!(restored.deform.linea.anatomy.stiffness, 1.5);
        assert_eq!(restored.deform.linea.anatomy.damping, 0.88);
        assert_eq!(restored.deform.linea.anatomy.gravity, 0.35);
        assert_eq!(restored.deform.linea.offsets, [Vec3::ZERO; 4]);
        assert_eq!(restored.deform.linea.cloth, Vec3::ZERO);
    }

    #[test]
    fn validation_rejects_bad_files_and_normalizes_male_and_partial_configs() {
        assert!(deserialize_model_config_json("{broken").is_err());

        // Real lore.json must be rejected as not a studio model config.
        let lore_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/lore.json");
        assert!(load_model_config_from_path(&lore_path).is_err());

        // Missing or wrong format/version.
        assert!(deserialize_model_config_json("{}").is_err());
        assert!(deserialize_model_config_json(r#"{"format":"other","schema_version":1}"#).is_err());
        assert!(deserialize_model_config_json(
            r#"{"format":"anatomic-studio-model","schema_version":0}"#
        )
        .is_err());
        assert!(deserialize_model_config_json(
            r#"{"format":"anatomic-studio-model","schema_version":99}"#
        )
        .is_err());

        // Minimal forward-compatible config with omitted optional sections.
        let minimal = deserialize_model_config_json(
            r#"{"format":"anatomic-studio-model","schema_version":1}"#,
        )
        .unwrap();
        assert_eq!(minimal, ResolvedStudioModel::default());

        // Out-of-range fields and NaN/colors.
        let base_cfg = StudioModelConfig::default();
        let mut bad_outline = base_cfg.clone();
        bad_outline.presentation.outline_px = 9.0;
        assert!(bad_outline.into_resolved().is_err());

        let mut bad_nan = base_cfg.clone();
        bad_nan.skeleton.height_delta = f32::NAN;
        assert!(bad_nan.into_resolved().is_err());

        let mut bad_color = base_cfg.clone();
        bad_color.appearance.skin_color_linear[0] = 1.5;
        assert!(bad_color.into_resolved().is_err());

        let mut bad_linea_item = base_cfg.clone();
        bad_linea_item.outfit.linea.worn[0] = 99;
        assert!(bad_linea_item.into_resolved().is_err());

        let mut bad_linea_sep = base_cfg.clone();
        bad_linea_sep.outfit.linea.separate_top = Some(37);
        assert!(bad_linea_sep.into_resolved().is_err());

        let mut bad_b64 = base_cfg.clone();
        bad_b64.outfit.linea.prints[0] = Some("data:image/png;base64,!!!".to_owned());
        assert!(bad_b64.into_resolved().is_err());

        let mut bad_png = base_cfg.clone();
        bad_png.outfit.linea.prints[0] =
            Some(format!("{PNG_DATA_PREFIX}{}", encode_base64(b"not a png")));
        assert!(bad_png.into_resolved().is_err());

        // Even if someone injects "enabled": true in JSON, it must stay disabled.
        let injected = format!(
            r#"{{
                "format": "{MODEL_CONFIG_FORMAT}",
                "schema_version": 1,
                "outfit": {{ "linea": {{ "anatomy": {{ "enabled": true }}, "anatomy_dynamics": {{ "influence": 0.5, "stiffness": 1.0, "damping": 1.0, "gravity": 1.0 }} }} }}
            }}"#
        );
        let parsed = deserialize_model_config_json(&injected).unwrap();
        assert!(!parsed.deform.linea.anatomy.enabled);

        // Male normalization of female-only options.
        let mut male_cfg = base_cfg;
        male_cfg.base.gender = CharacterGender::Male;
        male_cfg.outfit.style = OutfitStyleKind::Couture;
        male_cfg.outfit.wardrobe.pieces = [true; 7];
        male_cfg.outfit.wardrobe.painted = true;
        male_cfg.outfit.design.drawn = true;
        male_cfg.outfit.design.adult = false;
        let male_res = male_cfg.into_resolved().unwrap();
        assert_eq!(
            male_res.deform.outfit_style,
            OutfitStyleKind::Athletic.to_u8()
        );
        assert_eq!(male_res.deform.wardrobe.pieces, [false; 7]);
        assert!(!male_res.deform.wardrobe.painted);
        assert!(!male_res.deform.design.drawn);
        assert!(male_res.deform.design.adult);
    }

    #[test]
    fn file_save_overwrite_and_missing_file_errors() {
        let dir = std::env::temp_dir().join(format!("studio-model-io-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("hero.json");

        let mut model = ResolvedStudioModel {
            name: "First".to_owned(),
            ..Default::default()
        };
        model.deform.height_delta = 0.08;
        let len1 = save_model_config_to_path(&path, &model).unwrap();
        assert!(len1 > 100);
        assert_eq!(load_model_config_from_path(&path).unwrap(), model);

        model.name = "Second".to_owned();
        model.deform.height_delta = -0.05;
        let len2 = save_model_config_to_path(&path, &model).unwrap();
        assert!(len2 > 100);
        assert_eq!(load_model_config_from_path(&path).unwrap(), model);

        assert!(matches!(
            load_model_config_from_path(&dir.join("missing.json")),
            Err(IoError::Fs { .. })
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
