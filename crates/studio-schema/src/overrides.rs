use serde::{Deserialize, Serialize};

use crate::studio::{
    AaMode, AccentConfig, CameraPresetId, CharacterGender, DraftingSliceLevel, HairstylePreset,
    LimbState, MeshDetailLevel, OutfitPreset, QualityPreset, StudioThemeMode, StyleProfile,
    UxStage, ViewportBackgroundConfig,
};
use crate::testbench::StageId;

/// Controls whether `studio-app` runs as the full studio pipeline or isolates a specific MVP stage.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum StageIsolationMode {
    #[default]
    FullStudio,
    Stage(StageId),
}

impl StageIsolationMode {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::FullStudio => "Полная студия",
            Self::Stage(StageId::M0) => "Изоляция: M0 (Фундамент)",
            Self::Stage(StageId::M1) => "Изоляция: M1 (Скелет / ROM)",
            Self::Stage(StageId::M2) => "Изоляция: M2 (2D-чертёж)",
            Self::Stage(StageId::M3) => "Изоляция: M3 (Мышцы / XPBD)",
            Self::Stage(StageId::M4) => "Изоляция: M4 (Кожа / Peeler)",
            Self::Stage(StageId::M5) => "Изоляция: M5 (Anime NPR)",
            Self::Stage(StageId::M6) => "Изоляция: M6 (Волосы / Экспорт)",
            Self::Stage(StageId::M7) => "Изоляция: M7 (PyO3 / E2E)",
        }
    }

    #[must_use]
    pub const fn stage_id(self) -> StageId {
        match self {
            Self::FullStudio => StageId::M7,
            Self::Stage(id) => id,
        }
    }
}

const fn default_true() -> bool {
    true
}
const fn default_one() -> f32 {
    1.0
}
const fn default_hip_width_m() -> f32 {
    0.34
}
const fn default_leg_length_ratio() -> f32 {
    0.495
}
const fn default_skin_thickness() -> f32 {
    2.0
}
const fn default_skin_smoothness() -> f32 {
    0.80
}
const fn default_eye_hue() -> f32 {
    195.0
}
const fn default_fov_deg() -> f32 {
    38.0
}
const fn default_exposure() -> f32 {
    1.05
}
fn default_skin_tone() -> String {
    "#F0D8CA".to_owned()
}
fn default_hair_color() -> String {
    "#28334A".to_owned()
}
fn default_outfit_color() -> String {
    "#366A78".to_owned()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridOverride {
    pub spacing_m: f32,
    pub line_width_px: f32,
    pub scan_pulse: f32,
    pub show_reference_frame: bool,
    pub show_m2_quad_guides: bool,
    #[serde(default = "default_true")]
    pub show_grid: bool,
}

impl Default for GridOverride {
    fn default() -> Self {
        Self {
            spacing_m: 0.5,
            line_width_px: 1.25,
            scan_pulse: 0.45,
            show_reference_frame: true,
            show_m2_quad_guides: false,
            show_grid: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigOverride {
    pub style: StyleProfile,
    pub height_m: f32,
    pub head_ratio: f32,
    pub shoulder_width_m: f32,
    pub test_pose: String,
    pub rom_clamping: bool,
    #[serde(default = "default_waist_m")]
    pub waist_m: f32,
    #[serde(default)]
    pub shoulder_abduction_deg: f32,
    #[serde(default = "default_elbow_flex_deg")]
    pub elbow_flex_deg: f32,
    #[serde(default)]
    pub forearm_twist_deg: f32,
    #[serde(default)]
    pub knee_flex_deg: f32,
    #[serde(default)]
    pub gender: CharacterGender,
    #[serde(default = "default_hip_width_m")]
    pub hip_width_m: f32,
    #[serde(default = "default_one")]
    pub arm_length_ratio: f32,
    #[serde(default = "default_leg_length_ratio")]
    pub leg_length_ratio: f32,
    #[serde(default = "default_one")]
    pub head_width_scale: f32,
    #[serde(default = "default_one")]
    pub jaw_width_scale: f32,
    #[serde(default = "default_one")]
    pub foot_size_scale: f32,
    #[serde(default)]
    pub limb_arm_l: LimbState,
    #[serde(default)]
    pub limb_arm_r: LimbState,
    #[serde(default)]
    pub limb_leg_l: LimbState,
    #[serde(default)]
    pub limb_leg_r: LimbState,
}

const fn default_waist_m() -> f32 {
    0.64
}
const fn default_elbow_flex_deg() -> f32 {
    18.0
}

impl Default for RigOverride {
    fn default() -> Self {
        Self {
            style: StyleProfile::Anime,
            height_m: 1.65,
            head_ratio: 7.0,
            shoulder_width_m: 0.38,
            test_pose: "A-Pose".to_owned(),
            rom_clamping: true,
            waist_m: default_waist_m(),
            shoulder_abduction_deg: 0.0,
            elbow_flex_deg: default_elbow_flex_deg(),
            forearm_twist_deg: 0.0,
            knee_flex_deg: 0.0,
            gender: CharacterGender::Female,
            hip_width_m: default_hip_width_m(),
            arm_length_ratio: default_one(),
            leg_length_ratio: default_leg_length_ratio(),
            head_width_scale: default_one(),
            jaw_width_scale: default_one(),
            foot_size_scale: default_one(),
            limb_arm_l: LimbState::Full,
            limb_arm_r: LimbState::Full,
            limb_leg_l: LimbState::Full,
            limb_leg_r: LimbState::Full,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnatomyOverride {
    pub muscle_volume_scale: f32,
    pub xpbd_enabled: bool,
    pub layer_peeler: f32,
    pub show_xray_skeleton: bool,
    pub show_tension_map: bool,
    #[serde(default)]
    pub belly_size: f32,
    #[serde(default)]
    pub bust_size: f32,
    #[serde(default)]
    pub glute_volume: f32,
    #[serde(default)]
    pub body_fat: f32,
    #[serde(default = "default_skin_tone")]
    pub skin_tone_hex: String,
    #[serde(default = "default_skin_thickness")]
    pub skin_thickness_mm: f32,
    #[serde(default = "default_skin_smoothness")]
    pub skin_smoothness: f32,
    #[serde(default = "default_eye_hue")]
    pub eye_hue_deg: f32,
    #[serde(default = "default_hair_color")]
    pub hair_color_hex: String,
    #[serde(default = "default_outfit_color")]
    pub outfit_color_hex: String,
}

impl Default for AnatomyOverride {
    fn default() -> Self {
        Self {
            muscle_volume_scale: 1.0,
            xpbd_enabled: true,
            layer_peeler: 1.0,
            show_xray_skeleton: false,
            show_tension_map: false,
            belly_size: 0.0,
            bust_size: 0.0,
            glute_volume: 0.0,
            body_fat: 0.0,
            skin_tone_hex: default_skin_tone(),
            skin_thickness_mm: default_skin_thickness(),
            skin_smoothness: default_skin_smoothness(),
            eye_hue_deg: default_eye_hue(),
            hair_color_hex: default_hair_color(),
            outfit_color_hex: default_outfit_color(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderOverride {
    pub quality: QualityPreset,
    pub aa_mode: AaMode,
    pub light_azimuth_deg: f32,
    pub outline_width_px: f32,
    #[serde(default)]
    pub detail_level: MeshDetailLevel,
    #[serde(default = "default_fov_deg")]
    pub fov_deg: f32,
    #[serde(default = "default_one")]
    pub parallax_strength: f32,
    #[serde(default = "default_exposure")]
    pub exposure: f32,
    #[serde(default = "default_true")]
    pub show_perf_hud: bool,
}

impl Default for RenderOverride {
    fn default() -> Self {
        Self {
            quality: QualityPreset::High,
            aa_mode: AaMode::Smaa1x,
            light_azimuth_deg: 35.0,
            outline_width_px: 1.25,
            detail_level: MeshDetailLevel::Standard,
            fov_deg: default_fov_deg(),
            parallax_strength: default_one(),
            exposure: default_exposure(),
            show_perf_hud: true,
        }
    }
}

/// Complete input-data override bundle injected from `studio-testbench` into `studio-app`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioOverrideBundle {
    pub schema_version: u32,
    pub preset_name: String,
    pub isolation: StageIsolationMode,
    pub theme: StudioThemeMode,
    pub camera_preset: CameraPresetId,
    pub grid: GridOverride,
    pub rig: RigOverride,
    pub anatomy: AnatomyOverride,
    pub render: RenderOverride,
    #[serde(default)]
    pub accent: AccentConfig,
    #[serde(default)]
    pub background: ViewportBackgroundConfig,
    #[serde(default)]
    pub ux_stage: UxStage,
    #[serde(default)]
    pub drafting_slice: DraftingSliceLevel,
    #[serde(default)]
    pub hairstyle: HairstylePreset,
    #[serde(default)]
    pub outfit: OutfitPreset,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default)]
    pub reference_image_path: Option<String>,
    #[serde(default = "default_ref_opacity")]
    pub reference_opacity: f32,
}

const fn default_ref_opacity() -> f32 {
    0.25
}

impl Default for StudioOverrideBundle {
    fn default() -> Self {
        Self::for_stage(StageId::M0)
    }
}

impl StudioOverrideBundle {
    #[must_use]
    pub fn for_stage(stage: StageId) -> Self {
        let mut b = Self {
            schema_version: 1,
            preset_name: format!("{}_default", stage.as_str().to_ascii_lowercase()),
            isolation: StageIsolationMode::Stage(stage),
            theme: StudioThemeMode::Dark,
            camera_preset: CameraPresetId::ThreeQuarter,
            grid: GridOverride::default(),
            rig: RigOverride::default(),
            anatomy: AnatomyOverride::default(),
            render: RenderOverride::default(),
            accent: AccentConfig::default(),
            background: ViewportBackgroundConfig::default(),
            ux_stage: UxStage::Look5,
            drafting_slice: DraftingSliceLevel::Shoulders,
            hairstyle: HairstylePreset::LongStraight,
            outfit: OutfitPreset::StudioTunicShorts,
            reduced_motion: false,
            reference_image_path: None,
            reference_opacity: default_ref_opacity(),
        };
        match stage {
            StageId::M0 => {
                b.preset_name = "m0_baseline".to_owned();
                b.grid.scan_pulse = 0.55;
                b.ux_stage = UxStage::Look5;
            }
            StageId::M1 => {
                b.preset_name = "m1_rig_isolation".to_owned();
                b.camera_preset = CameraPresetId::Front;
                b.rig.test_pose = "Shoulder-Abduction-120".to_owned();
                b.rig.shoulder_abduction_deg = 120.0;
                b.anatomy.show_xray_skeleton = true;
                b.anatomy.layer_peeler = 0.14;
                b.grid.scan_pulse = 0.0;
                b.ux_stage = UxStage::Skeleton2;
            }
            StageId::M2 => {
                b.preset_name = "m2_drafting_board".to_owned();
                b.theme = StudioThemeMode::Light;
                b.camera_preset = CameraPresetId::Front;
                b.grid.spacing_m = 0.25;
                b.grid.scan_pulse = 0.0;
                b.grid.show_m2_quad_guides = true;
                b.ux_stage = UxStage::Drafting1;
            }
            StageId::M3 => {
                b.preset_name = "m3_muscles_xpbd".to_owned();
                b.rig.test_pose = "Elbow-Flex-110".to_owned();
                b.rig.elbow_flex_deg = 110.0;
                b.anatomy.muscle_volume_scale = 1.15;
                b.anatomy.xpbd_enabled = true;
                b.anatomy.show_tension_map = true;
                b.anatomy.layer_peeler = 0.48;
                b.grid.scan_pulse = 0.2;
                b.ux_stage = UxStage::Muscles3;
            }
            StageId::M4 => {
                b.preset_name = "m4_skin_layer_peeler".to_owned();
                b.anatomy.layer_peeler = 0.72;
                b.grid.scan_pulse = 0.7;
                b.ux_stage = UxStage::Skin4;
            }
            StageId::M5 => {
                b.preset_name = "m5_anime_npr".to_owned();
                b.camera_preset = CameraPresetId::Face;
                b.render.aa_mode = AaMode::Smaa1x;
                b.render.outline_width_px = 1.5;
                b.grid.scan_pulse = 0.0;
                b.ux_stage = UxStage::Look5;
            }
            StageId::M6 => {
                b.preset_name = "m6_export_roundtrip".to_owned();
                b.camera_preset = CameraPresetId::ThreeQuarter;
                b.rig.test_pose = "T-Pose".to_owned();
                b.grid.scan_pulse = 0.0;
                b.ux_stage = UxStage::Look5;
            }
            StageId::M7 => {
                b.preset_name = "m7_python_bridge".to_owned();
                b.isolation = StageIsolationMode::FullStudio;
                b.grid.scan_pulse = 0.25;
                b.ux_stage = UxStage::Look5;
            }
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_bundle_roundtrips_ron_for_all_stages() {
        for stage in StageId::ALL {
            let bundle = StudioOverrideBundle::for_stage(stage);
            let encoded = ron::to_string(&bundle).unwrap();
            let decoded: StudioOverrideBundle = ron::from_str(&encoded).unwrap();
            assert_eq!(decoded, bundle);
        }
    }
}
