use studio_anatomy::CausalDeformParams;
use studio_math::{GpuVertex, Mat4, Quat, Vec3, Vec4};
use studio_rhi::{DiegeticPanelQuad, OverlayTextureUpdate};
use studio_schema::{
    AaMode, AccentPreset, AppScreen, BustPreset, CameraPresetId, CharacterGender,
    FaceAnatomyParams, FaceArchetypePreset, FaceDetailParams, FacialExpressionPreset,
    FrecklePattern, LimbState, MeshDetailLevel, MolePreset, PhysicsMotionMode, QualityPreset,
    SettingsTab, StudioThemeMode, StyleProfile, UiLanguage, UxStage, ViewStageMode,
    WorkspaceLayerTab,
};

use crate::canvas::{Canvas2D, CanvasFont, StudioFontSet};

mod atelier;
use studio_anatomy::blender_asset::atelier::{Digit, Garment, Inlay, Motif, Wardrobe};
use studio_anatomy::blender_asset::couture::closet::{Closet, Dye, Outfit};
use studio_anatomy::blender_asset::couture::{Design, Pattern, Scheme, Teeth};
use studio_anatomy::blender_asset::hair::{Back, Bangs, HairDesign, Haircut, Sides};
mod developer;
pub mod fitting;
mod gallery;
mod sculpt;
mod styling;
pub use styling::{Channel, ClosetMeasure, HairMeasure, Item, Tint, CLOSET_PAGE, HAIR_PAGE};

const TEX_MAIN: u64 = 100;
const TEX_LEFT: u64 = 101;
const TEX_RIGHT: u64 = 102;
const TEX_TOP: u64 = 103;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SliderId {
    Fitting(fitting::Measure),
    HeightDelta,
    ShoulderWidth,
    RibcageWidth,
    WaistWidth,
    PelvisWidth,
    TorsoLength,
    NeckLength,
    ArmLength,
    ForearmRatio,
    HandSize,
    LegLength,
    StanceIn,
    LimbTaper,
    ThighShinRatio,
    HeadSize,
    HeadWidth,
    HeadElongation,
    JawWidth,
    ChinLength,
    FootSize,
    ShoulderAbd,
    ElbowFlex,
    SpineArch,
    HipTilt,
    TorsoLean,
    HeadYaw,
    HeadPitch,
    MuscleMass,
    ChestMuscle,
    ArmMuscle,
    CoreMuscle,
    BackMuscle,
    LegMuscle,
    GluteMuscle,
    BellySize,
    WaistFat,
    ThighFat,
    ArmFat,
    BustSize,
    BustFullness,
    BustPtosis,
    BustSeparation,
    BustHeight,
    BustBaseWidth,
    BustLowerFullness,
    BustTail,
    BustAsymmetry,
    BustFirmness,
    GluteVolume,
    GluteLift,
    GluteWidth,
    GluteUpperFullness,
    GluteFold,
    HipRoundness,
    BodyFat,
    SkinThickness,
    SkinSmoothness,
    EyeHue,
    ExprIntensity,
    BlinkWeight,
    JawOpen,
    EyeYaw,
    EyePitch,
    // Face anatomy (44)
    ForeheadHeight,
    BrowRidge,
    CheekboneProminence,
    CheekboneHeight,
    CheekFullness,
    JawAngle,
    ChinWidth,
    ChinProjection,
    NoseLength,
    NoseProjection,
    NoseBridgeHeight,
    NoseBridgeWidth,
    NoseBridgeCurve,
    NoseTipSize,
    NoseTipUpturn,
    NoseWidth,
    NostrilFlare,
    NostrilHeight,
    NoseAsymmetry,
    EyeSize,
    EyeSpacing,
    EyeHeight,
    EyeDepth,
    EyeSlant,
    EyeOpenness,
    EyelidHood,
    IrisSize,
    PupilSize,
    BrowHeight,
    BrowArch,
    BrowTilt,
    BrowThickness,
    BrowSpacing,
    BrowLength,
    MouthWidth,
    MouthHeight,
    MouthProtrusion,
    UpperLipFullness,
    LowerLipFullness,
    LipCupidsBow,
    MouthCorners,
    EarSize,
    EarFlare,
    EarPointed,
    // Face detail shader (17)
    FreckleDensity,
    FreckleIntensity,
    FreckleSize,
    FreckleSpread,
    FreckleWarmth,
    FreckleSeed,
    MoleIntensity,
    BlushIntensity,
    NoseBlush,
    UnderEyeShade,
    FacePoreDetail,
    LipTintStrength,
    LipGloss,
    NoseDefinition,
    FaceRealismShading,
    PortraitCompact,
    PortraitProfile,
    PortraitOval,
    PortraitTaper,
    PortraitRoundEyes,
    PortraitRelief,
    PortraitPetals,
    Hem,
    Flare,
    Tails,
    HairTips,
    FingerCurl,
    BandWidth,
    BandPosition,
    GemSize,
    PortraitMotion,
    EyeHeterochromia,
    EyeSaturation,
    SoftStiffness,
    SoftDamping,
    SoftGravity,
    SoftJiggle,
    LayerPeeler,
    Divider,
    OutlinePx,
    LightAzimuth,
    Hair(HairMeasure),
    Closet(ClosetMeasure),
    Tint(Tint, Channel),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionPreset {
    Canon,
    Mira,
    SoftGlutes,
    AthleticGlutes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiAction {
    Fitting(fitting::Choice),
    Navigate(AppScreen),
    SelectSettingsTab(SettingsTab),
    SelectWorkspaceTab(WorkspaceLayerTab),
    SelectSubTab(u8),
    SetTheme(StudioThemeMode),
    SetAccent(AccentPreset),
    SetLanguage(UiLanguage),
    SetQuality(QualityPreset),
    SetAaMode(AaMode),
    SetStyle(StyleProfile),
    SetDetail(MeshDetailLevel),
    SetViewMode(ViewStageMode),
    ToggleShadows,
    ToggleSsao,
    ToggleSsr,
    ToggleBloom,
    ToggleDof,
    ToggleOidn,
    ToggleNormalMaps,
    ToggleAutoExposure,
    ToggleDust,
    SelectCameraPreset(CameraPresetId),
    ToggleGrid,
    ToggleXray,
    SelectLayer(UxStage),
    ToggleTension,
    SelectGender(CharacterGender),
    SetLimb(usize, LimbState),
    SetHairStyle(u8),
    SetOutfitStyle(u8),
    SetSkinPreset(u8),
    SetHairColorPreset(u8),
    SetOutfitColorPreset(u8),
    SetExpression(FacialExpressionPreset),
    SetFrecklePattern(FrecklePattern),
    SetMolePreset(MolePreset),
    SetFacePreset(FaceArchetypePreset),
    SetLipColorPreset(u8),
    SetBrowColorPreset(u8),
    FocusFaceCamera(u8),
    ResetFace,
    MiraFace,
    CamelliaFace,
    CamelliaBody,
    CamelliaHands,
    EditHand(bool),
    FocusHand,
    ToggleRing(Digit),
    TogglePhalanx,
    TogglePolish,
    ToggleCeremonial,
    ToggleBracelet,
    CopyHand,
    ClearHand,
    SetMotif(Motif),
    SetInlay {
        hand: bool,
        gem: Inlay,
    },
    SetMetal {
        hand: bool,
        silver: bool,
    },
    ToggleGarment(Garment),
    Illustrate(Scheme),
    /// A complete character in everyday clothes.
    Meet(Outfit),
    ToggleDrawnFace,
    TogglePaintedCut,
    SetScheme {
        hair: bool,
        scheme: Scheme,
    },
    SetPattern(Pattern),
    SetTeeth(Teeth),
    SetHaircut(Haircut),
    SetBangs(Bangs),
    SetSides(Sides),
    SetBack(Back),
    ChooseOutfit(Outfit),
    Wear(Item),
    ToggleTucked,
    /// The colour that ready dyes and the three sliders change.
    EditTint(Tint),
    /// One of the ready dyes by its number.
    SetTint(Tint, u8),
    ExportAssembly,
    AstraFace,
    SetRegion(RegionPreset),
    FocusSculpt(u8),
    SetBust(BustPreset),
    PauseScene,
    StepScene,
    RestartScene,
    SlowScene,
    LeaveScene,
    ToggleSoftPhysics,
    SetPhysicsMotion(PhysicsMotionMode),
    TriggerPhysicsImpulse,
    ApplyPreset(&'static str),
    ResetCharacter,
    ShowLore(bool),
    ExportModelConfig,
    ImportModelConfig,
    ExportGlb,
    ExportVrm,
    SetSlider(SliderId, f32, f32), // (id, min, max)
}

#[derive(Clone, Copy, Debug)]
pub struct HitRegion {
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub action: UiAction,
    pub is_slider: bool,
}

#[derive(Clone, Debug)]
pub struct InteractivePanel {
    pub id: u32,
    pub texture_id: u64,
    pub model: Mat4,
    pub hits: Vec<HitRegion>,
}

/// Complete read-only UI snapshot rendered onto 3D diegetic angled panels inside DX12.
#[derive(Clone, Debug)]
pub struct DiegeticSnapshot {
    pub screen: AppScreen,
    pub show_lore: bool,
    pub settings_tab: SettingsTab,
    pub workspace_tab: WorkspaceLayerTab,
    pub workspace_sub_tab: u8,
    pub view_mode: ViewStageMode,
    pub theme: StudioThemeMode,
    pub accent: AccentPreset,
    pub language: UiLanguage,
    pub quality: QualityPreset,
    pub aa_mode: AaMode,
    pub style: StyleProfile,
    pub detail: MeshDetailLevel,
    pub shadows_enabled: bool,
    pub ssao_enabled: bool,
    pub ssr_enabled: bool,
    pub bloom_enabled: bool,
    pub dof_enabled: bool,
    pub oidn_enabled: bool,
    pub normal_maps_enabled: bool,
    pub auto_exposure_enabled: bool,
    pub dust_enabled: bool,
    pub render_res: [u32; 2],
    pub shadow_res: u32,
    pub show_grid: bool,
    pub show_xray: bool,
    pub show_tension: bool,
    pub activation: [u8; 2],
    pub gender: CharacterGender,
    pub limb_presence: [LimbState; 4],
    pub height_delta: f32,
    pub shoulder_width: f32,
    pub ribcage_width: f32,
    pub waist_width: f32,
    pub pelvis_width: f32,
    pub torso_length: f32,
    pub neck_length: f32,
    pub arm_length: f32,
    pub forearm_ratio: f32,
    pub hand_size: f32,
    pub leg_length: f32,
    pub stance_in: f32,
    pub limb_taper: f32,
    pub thigh_shin_ratio: f32,
    pub head_size: f32,
    pub head_width: f32,
    pub head_elongation: f32,
    pub jaw_width: f32,
    pub chin_length: f32,
    pub foot_size: f32,
    pub shoulder_abd_deg: f32,
    pub elbow_flex_deg: f32,
    pub spine_arch_deg: f32,
    pub hip_tilt_deg: f32,
    pub torso_lean_deg: f32,
    pub head_yaw_deg: f32,
    pub head_pitch_deg: f32,
    pub muscle_mass: f32,
    pub chest_muscle: f32,
    pub arm_muscle: f32,
    pub core_muscle: f32,
    pub back_muscle: f32,
    pub leg_muscle: f32,
    pub glute_muscle: f32,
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
    pub body_fat: f32,
    pub skin_thickness_mm: f32,
    pub skin_smoothness: f32,
    pub eye_hue_deg: f32,
    pub expression_preset: FacialExpressionPreset,
    pub expression_intensity: f32,
    pub blink_weight: f32,
    pub jaw_open: f32,
    pub eye_yaw_deg: f32,
    pub eye_pitch_deg: f32,
    pub face: FaceAnatomyParams,
    pub face_detail: FaceDetailParams,
    pub finger_curl: [f32; 2],
    pub right_hand: bool,
    pub wardrobe: Wardrobe,
    pub motif: Motif,
    pub design: Design,
    /// The worn design, or the last one under a bare head and sculpted locks.
    pub hair: HairDesign,
    /// Linear, like every colour of a design.
    pub hair_color: [f32; 3],
    pub closet: Closet,
    pub fitting: fitting::State,
    /// The designer mixes the colour of the ends instead of the main one.
    pub edit_tips: bool,
    /// The colour of the closet that is being mixed.
    pub edit_dye: Dye,
    pub portrait: studio_anatomy::blender_asset::PortraitStyle,
    pub lip_color_preset: u8,
    pub brow_color_preset: u8,
    pub soft_physics_enabled: bool,
    pub physics_motion: PhysicsMotionMode,
    pub bust_preset: Option<BustPreset>,
    pub paused: bool,
    pub slow: bool,
    pub tissue_mm: [f32; 2],
    /// Largest guide tip displacement from its bind position in head space.
    pub hair_tip_mm: f32,
    pub soft_stiffness: f32,
    pub soft_damping: f32,
    pub soft_gravity: f32,
    pub soft_jiggle: f32,
    pub hair_style: u8,
    pub outfit_style: u8,
    pub skin_preset: u8,
    pub hair_preset: u8,
    pub outfit_preset: u8,
    pub peeler: f32,
    pub divider: f32,
    pub outline_px: f32,
    pub light_azimuth_deg: f32,
    pub hash_l1: u32,
    pub hash_l2: u32,
    pub hash_l3: u32,
    pub height_m: f32,
    pub tri_count: usize,
    pub fps: f32,
    pub frame_ms: f32,
    pub low_1_fps: u32,
    pub fps_history: Vec<u32>,
    pub adapter_name: String,
    pub last_picked: String,
    pub status_line: String,
    pub hovered_hit: Option<(u32, usize)>,
    pub elapsed_sec: f32,
}

#[derive(Clone, Debug, Default)]
pub struct DiegeticSceneFrame {
    pub quads: Vec<DiegeticPanelQuad>,
    pub panels: Vec<InteractivePanel>,
    pub solid_vertices: Vec<GpuVertex>,
    pub solid_indices: Vec<u32>,
    pub texture_updates: Vec<OverlayTextureUpdate>,
}

const fn tr<'a>(lang: UiLanguage, ru: &'a str, en: &'a str) -> &'a str {
    match lang {
        UiLanguage::Ru => ru,
        UiLanguage::En => en,
    }
}

struct Palette3D {
    card_top: [u8; 4],
    card_bot: [u8; 4],
    border: [u8; 4],
    btn_bg: [u8; 4],
    btn_hover: [u8; 4],
    btn_active: [u8; 4],
    track: [u8; 4],
    text: [u8; 4],
    muted: [u8; 4],
    accent: [u8; 4],
    accent_ink: [u8; 4],
    housing_lin: [f32; 4],
    bevel_lin: [f32; 4],
    accent_lin: [f32; 4],
}

fn hex_to_rgba8(hex: &str, alpha: u8) -> [u8; 4] {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(45);
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(128);
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(95);
        [r, g, b, alpha]
    } else {
        [45, 130, 96, alpha]
    }
}

/// The same colour on a control that is switched off.
fn faded([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    [r, g, b, (f32::from(a) * 0.42) as u8]
}

fn rgba8_to_lin(c: [u8; 4]) -> [f32; 4] {
    let f = |v: u8| (f32::from(v) / 255.0).powf(2.2);
    [f(c[0]), f(c[1]), f(c[2]), f32::from(c[3]) / 255.0]
}

fn make_palette(theme: StudioThemeMode, accent_preset: AccentPreset) -> Palette3D {
    let is_light = theme == StudioThemeMode::Light;
    let accent = hex_to_rgba8(accent_preset.hex_for_theme(theme), 255);
    let lum = 0.2126 * f32::from(accent[0])
        + 0.7152 * f32::from(accent[1])
        + 0.0722 * f32::from(accent[2]);
    let accent_ink = if lum > 155.0 {
        [14, 18, 22, 255]
    } else {
        [248, 250, 252, 255]
    };
    let accent_lin = rgba8_to_lin(accent);
    if is_light {
        Palette3D {
            card_top: [244, 246, 249, 232],
            card_bot: [228, 232, 238, 236],
            border: [22, 28, 36, 52],
            btn_bg: [255, 255, 255, 196],
            btn_hover: [232, 238, 245, 236],
            btn_active: accent,
            track: [18, 24, 32, 42],
            text: [20, 24, 30, 255],
            muted: [78, 86, 98, 255],
            accent,
            accent_ink,
            housing_lin: [0.62, 0.66, 0.72, 1.0],
            bevel_lin: [0.80, 0.83, 0.88, 1.0],
            accent_lin,
        }
    } else {
        Palette3D {
            card_top: [20, 24, 30, 228],
            card_bot: [11, 14, 19, 236],
            border: [240, 244, 248, 46],
            btn_bg: [34, 40, 50, 196],
            btn_hover: [52, 62, 76, 236],
            btn_active: accent,
            track: [245, 248, 252, 42],
            text: [244, 246, 249, 255],
            muted: [152, 162, 176, 255],
            accent,
            accent_ink,
            housing_lin: [0.045, 0.052, 0.068, 1.0],
            bevel_lin: [0.16, 0.19, 0.23, 1.0],
            accent_lin,
        }
    }
}

fn push_box(
    verts: &mut Vec<GpuVertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    center: Vec3,
    half: Vec3,
    color: [f32; 4],
) {
    let corners = [
        // +Z front
        (
            [
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(-1.0, 1.0, 1.0),
            ],
            Vec3::Z,
        ),
        // -Z back
        (
            [
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(-1.0, 1.0, -1.0),
                Vec3::new(1.0, 1.0, -1.0),
            ],
            Vec3::NEG_Z,
        ),
        // +X right
        (
            [
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(1.0, 1.0, -1.0),
                Vec3::new(1.0, 1.0, 1.0),
            ],
            Vec3::X,
        ),
        // -X left
        (
            [
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(-1.0, 1.0, 1.0),
                Vec3::new(-1.0, 1.0, -1.0),
            ],
            Vec3::NEG_X,
        ),
        // +Y top
        (
            [
                Vec3::new(-1.0, 1.0, 1.0),
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(1.0, 1.0, -1.0),
                Vec3::new(-1.0, 1.0, -1.0),
            ],
            Vec3::Y,
        ),
        // -Y bottom
        (
            [
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(-1.0, -1.0, 1.0),
            ],
            Vec3::NEG_Y,
        ),
    ];
    for (quad, n_loc) in corners {
        let base = verts.len() as u32;
        let wn = model.transform_vector3(n_loc).normalize_or_zero();
        for p in quad {
            let lp = center + p * half;
            let wp = model.transform_point3(lp);
            verts.push(GpuVertex {
                position: [wp.x, wp.y, wp.z, 0.0],
                normal: [wn.x, wn.y, wn.z, 0.0],
                uv_layer: [0.5, 0.5, 0.0, 0.0],
                color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn push_panel_housing(
    verts: &mut Vec<GpuVertex>,
    indices: &mut Vec<u32>,
    model_quad: Mat4,
    pal: &Palette3D,
    spine_right: bool,
    spine_left: bool,
) {
    // Panel sits in local [-0.5..0.5] × [-0.5..0.5] at z=0. Housing sits behind it with beveled frame rim.
    push_box(
        verts,
        indices,
        model_quad,
        Vec3::new(0.0, 0.0, -0.020),
        Vec3::new(0.518, 0.516, 0.015),
        pal.housing_lin,
    );
    // Subtle metallic trim bars top/bottom/sides
    push_box(
        verts,
        indices,
        model_quad,
        Vec3::new(0.0, 0.514, -0.008),
        Vec3::new(0.522, 0.010, 0.016),
        pal.bevel_lin,
    );
    push_box(
        verts,
        indices,
        model_quad,
        Vec3::new(0.0, -0.514, -0.008),
        Vec3::new(0.522, 0.010, 0.016),
        pal.bevel_lin,
    );
    if spine_right {
        push_box(
            verts,
            indices,
            model_quad,
            Vec3::new(0.520, 0.0, 0.002),
            Vec3::new(0.014, 0.48, 0.016),
            pal.accent_lin,
        );
    }
    if spine_left {
        push_box(
            verts,
            indices,
            model_quad,
            Vec3::new(-0.520, 0.0, 0.002),
            Vec3::new(0.014, 0.48, 0.016),
            pal.accent_lin,
        );
    }
}

/// Knob of a slider: its place on the panel and its size.
#[derive(Clone, Copy)]
struct Knob {
    uv: [f32; 2],
    size: f32,
}

fn push_knobs(
    frame: &mut DiegeticSceneFrame,
    model_quad: Mat4,
    knobs: impl IntoIterator<Item = Knob>,
    color: [f32; 4],
) {
    for Knob { uv: [u, v], size } in knobs {
        push_box(
            &mut frame.solid_vertices,
            &mut frame.solid_indices,
            model_quad,
            Vec3::new(u - 0.5, 0.5 - v, 0.010),
            Vec3::new(0.022 * size, 0.014 * size, 0.010),
            color,
        );
    }
}

fn panel_model(pos: Vec3, yaw_deg: f32, pitch_deg: f32, w_m: f32, h_m: f32) -> Mat4 {
    let rot =
        Quat::from_rotation_y(yaw_deg.to_radians()) * Quat::from_rotation_x(pitch_deg.to_radians());
    Mat4::from_scale_rotation_translation(Vec3::new(w_m, h_m, 1.0), rot, pos)
}

struct CamPanelSpec {
    dist: f32,
    offset_xy: [f32; 2],
    yaw_rel_deg: f32,
    pitch_rel_deg: f32,
    size_m: [f32; 2],
}

fn panel_model_cam_rel(cam_pos: Vec3, cam_target: Vec3, spec: CamPanelSpec) -> Mat4 {
    let CamPanelSpec {
        dist,
        offset_xy,
        yaw_rel_deg,
        pitch_rel_deg,
        size_m: [w_m, h_m],
    } = spec;
    let forward = (cam_target - cam_pos).normalize_or_zero();
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    let up = right.cross(forward).normalize_or_zero();
    // Scale housing, controls and their distance together along the camera
    // rays. Close-ups keep the same screen layout and raycast coordinates.
    let scale = (cam_pos.distance(cam_target) * 0.55 / dist).clamp(0.08, 1.0);
    let center = cam_pos + (forward * dist + right * offset_xy[0] + up * offset_xy[1]) * scale;
    // Panel +Z faces back toward camera (`-forward`), with optional inward yaw/pitch angle.
    let basis = Mat4::from_cols(
        Vec4::from((right, 0.0)),
        Vec4::from((up, 0.0)),
        Vec4::from((-forward, 0.0)),
        Vec4::W,
    );
    let base_q = Quat::from_mat4(&basis);
    let rot = base_q
        * Quat::from_rotation_y(yaw_rel_deg.to_radians())
        * Quat::from_rotation_x(pitch_rel_deg.to_radians());
    Mat4::from_scale_rotation_translation(Vec3::new(w_m, h_m, 1.0) * scale, rot, center)
}

/// Exact ray-to-3D-panel intersection. Returns `(t_dist, [u, v])` with top-left UV `[0..1]`.
#[must_use]
pub fn ray_intersect_panel(
    ray_origin: Vec3,
    ray_dir: Vec3,
    model: Mat4,
) -> Option<(f32, [f32; 2])> {
    let inv = model.inverse();
    let lo = inv.transform_point3(ray_origin);
    let ld = inv.transform_vector3(ray_dir);
    if ld.z.abs() < 1e-6 {
        return None;
    }
    let t = -lo.z / ld.z;
    if t <= 0.0 {
        return None;
    }
    let p = lo + ld * t;
    if p.x < -0.5 || p.x > 0.5 || p.y < -0.5 || p.y > 0.5 {
        return None;
    }
    Some((t, [p.x + 0.5, 0.5 - p.y]))
}

struct PanelBuilder<'a> {
    id: u32,
    tex_id: u64,
    width: u32,
    height: u32,
    canvas: Option<Canvas2D>,
    fonts: &'a StudioFontSet,
    pal: &'a Palette3D,
    hits: Vec<HitRegion>,
    hovered_idx: Option<usize>,
    knobs: Vec<Knob>,
}

impl<'a> PanelBuilder<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: u32,
        tex_id: u64,
        w: u32,
        h: u32,
        fonts: &'a StudioFontSet,
        pal: &'a Palette3D,
        hovered_hit: Option<(u32, usize)>,
        render_pixels: bool,
    ) -> Self {
        let canvas = render_pixels.then(|| {
            let mut c = Canvas2D::new(w, h);
            c.clear([0, 0, 0, 0]);
            c.fill_rounded_rect_vgrad(
                [2.0, 2.0, w as f32 - 4.0, h as f32 - 4.0],
                18.0,
                pal.card_top,
                pal.card_bot,
            );
            c.stroke_rounded_rect(
                [2.0, 2.0, w as f32 - 4.0, h as f32 - 4.0],
                18.0,
                2.0,
                pal.border,
            );
            c
        });
        let hovered_idx = hovered_hit.and_then(|(pid, idx)| (pid == id).then_some(idx));
        Self {
            id,
            tex_id,
            width: w,
            height: h,
            canvas,
            fonts,
            pal,
            hits: Vec::new(),
            hovered_idx,
            knobs: Vec::new(),
        }
    }

    #[inline]
    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: [u8; 4]) {
        if let Some(c) = &mut self.canvas {
            c.fill_rounded_rect(x, y, w, h, r, col);
        }
    }

    #[inline]
    fn text(&mut self, pos: [f32; 2], size: f32, font: CanvasFont, txt: &str, col: [u8; 4]) {
        if let Some(c) = &mut self.canvas {
            c.draw_text(self.fonts, pos, size, font, txt, col);
        }
    }

    #[inline]
    fn text_c(&mut self, center: [f32; 2], size: f32, font: CanvasFont, txt: &str, col: [u8; 4]) {
        if let Some(c) = &mut self.canvas {
            c.draw_text_centered(self.fonts, center, size, font, txt, col);
        }
    }

    #[inline]
    fn text_r(
        &mut self,
        right_top: [f32; 2],
        size: f32,
        font: CanvasFont,
        txt: &str,
        col: [u8; 4],
    ) {
        if let Some(c) = &mut self.canvas {
            c.draw_text_right(self.fonts, right_top, size, font, txt, col);
        }
    }

    #[inline]
    fn sparkline(&mut self, rect: [f32; 4], samples: &[u32], accent: [u8; 4], grid_col: [u8; 4]) {
        if let Some(c) = &mut self.canvas {
            draw_fps_sparkline(c, rect, samples, accent, grid_col);
        }
    }

    fn push_hit(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        action: UiAction,
        is_slider: bool,
    ) -> bool {
        let cw = self.width as f32;
        let ch = self.height as f32;
        let idx = self.hits.len();
        self.hits.push(HitRegion {
            uv_min: [x / cw, y / ch],
            uv_max: [(x + w) / cw, (y + h) / ch],
            action,
            is_slider,
        });
        self.hovered_idx == Some(idx)
    }

    fn button(&mut self, rect: [f32; 4], label: &str, active: bool, action: UiAction) {
        let [x, y, w, h] = rect;
        let hov = self.push_hit(x, y, w, h, action, false);
        let Some(c) = &mut self.canvas else {
            return;
        };
        let bg = if active {
            self.pal.btn_active
        } else if hov {
            self.pal.btn_hover
        } else {
            self.pal.btn_bg
        };
        let fg = if active {
            self.pal.accent_ink
        } else {
            self.pal.text
        };
        c.fill_rounded_rect(x, y, w, h, 10.0, bg);
        if active || hov {
            c.stroke_rounded_rect(
                [x, y, w, h],
                10.0,
                1.8,
                if active {
                    self.pal.accent
                } else {
                    self.pal.border
                },
            );
        }
        // A long word in a narrow button gets smaller letters.
        let size = (h * 0.42).clamp(13.0, 22.0);
        let long = Canvas2D::measure_text(self.fonts, size, CanvasFont::Bold, label);
        c.draw_text_centered(
            self.fonts,
            [x + w * 0.5, y + h * 0.5 + 1.0],
            size * ((w - 8.0) / long.max(1.0)).min(1.0),
            CanvasFont::Bold,
            label,
            fg,
        );
    }

    /// A button for something that what is worn now does not have.
    fn button_off(&mut self, [x, y, w, h]: [f32; 4], label: &str) {
        let Some(c) = &mut self.canvas else {
            return;
        };
        c.fill_rounded_rect(x, y, w, h, 10.0, faded(self.pal.btn_bg));
        let size = (h * 0.42).clamp(13.0, 22.0);
        let long = Canvas2D::measure_text(self.fonts, size, CanvasFont::Bold, label);
        c.draw_text_centered(
            self.fonts,
            [x + w * 0.5, y + h * 0.5 + 1.0],
            size * ((w - 8.0) / long.max(1.0)).min(1.0),
            CanvasFont::Bold,
            label,
            faded(self.pal.text),
        );
    }

    fn menu_item(
        &mut self,
        rect: [f32; 4],
        title: &str,
        sub: &str,
        primary: bool,
        action: UiAction,
    ) {
        let [x, y, w, h] = rect;
        let hov = self.push_hit(x, y, w, h, action, false);
        let Some(c) = &mut self.canvas else {
            return;
        };
        let bg = if primary {
            if hov {
                brighten(self.pal.accent, 22)
            } else {
                self.pal.accent
            }
        } else if hov {
            self.pal.btn_hover
        } else {
            self.pal.btn_bg
        };
        let fg = if primary {
            self.pal.accent_ink
        } else {
            self.pal.text
        };
        let sub_fg = if primary {
            [
                self.pal.accent_ink[0],
                self.pal.accent_ink[1],
                self.pal.accent_ink[2],
                210,
            ]
        } else {
            self.pal.muted
        };
        c.fill_rounded_rect(x, y, w, h, 12.0, bg);
        if !primary {
            c.fill_rounded_rect(
                x + 10.0,
                y + 12.0,
                5.0,
                h - 24.0,
                2.5,
                if hov {
                    self.pal.accent
                } else {
                    self.pal.border
                },
            );
        }
        c.draw_text(
            self.fonts,
            [x + 26.0, y + 11.0],
            22.0,
            CanvasFont::Bold,
            title,
            fg,
        );
        if !sub.is_empty() {
            c.draw_text(
                self.fonts,
                [x + 26.0, y + 39.0],
                13.5,
                CanvasFont::Regular,
                sub,
                sub_fg,
            );
        }
        if hov {
            c.stroke_rounded_rect([x, y, w, h], 12.0, 2.2, self.pal.accent);
        }
    }

    fn slider(
        &mut self,
        pos_w: [f32; 3],
        label: &str,
        val: f32,
        range: [f32; 2],
        val_fmt: String,
        id: SliderId,
    ) {
        let [x, y, w] = pos_w;
        let [min, max] = range;
        let track_y = y + 26.0;
        let track_h = 9.0;
        let hov = self.push_hit(
            x,
            y + 14.0,
            w,
            30.0,
            UiAction::SetSlider(id, min, max),
            true,
        );
        let t = ((val - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
        let kx = x + w * t;
        let ky = track_y + track_h * 0.5;
        self.knobs.push(Knob {
            uv: [kx / self.width as f32, ky / self.height as f32],
            size: 1.0,
        });
        let Some(c) = &mut self.canvas else {
            return;
        };
        c.draw_text(
            self.fonts,
            [x, y],
            16.0,
            CanvasFont::Regular,
            label,
            self.pal.text,
        );
        c.draw_text_right(
            self.fonts,
            [x + w, y],
            14.5,
            CanvasFont::Mono,
            &val_fmt,
            if hov { self.pal.accent } else { self.pal.muted },
        );
        c.fill_rounded_rect(x, track_y, w, track_h, 4.5, self.pal.track);
        c.fill_rounded_rect(x, track_y, (w * t).max(6.0), track_h, 4.5, self.pal.accent);
        c.fill_circle(kx, ky, if hov { 9.5 } else { 7.5 }, [248, 250, 252, 255]);
        c.fill_circle(kx, ky, 4.0, self.pal.accent);
    }

    fn slider_compact(
        &mut self,
        pos_w: [f32; 3],
        label: &str,
        val: f32,
        range: [f32; 2],
        val_fmt: String,
        id: SliderId,
    ) {
        let [x, y, w] = pos_w;
        let [min, max] = range;
        let track_y = y + 21.0;
        let track_h = 8.0;
        let hov = self.push_hit(
            x,
            y + 11.0,
            w,
            26.0,
            UiAction::SetSlider(id, min, max),
            true,
        );
        let t = ((val - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
        let kx = x + w * t;
        let ky = track_y + track_h * 0.5;
        self.knobs.push(Knob {
            uv: [kx / self.width as f32, ky / self.height as f32],
            size: 0.66,
        });
        let Some(c) = &mut self.canvas else {
            return;
        };
        c.draw_text(
            self.fonts,
            [x, y],
            14.5,
            CanvasFont::Regular,
            label,
            self.pal.text,
        );
        c.draw_text_right(
            self.fonts,
            [x + w, y],
            13.0,
            CanvasFont::Mono,
            &val_fmt,
            if hov { self.pal.accent } else { self.pal.muted },
        );
        c.fill_rounded_rect(x, track_y, w, track_h, 4.0, self.pal.track);
        c.fill_rounded_rect(x, track_y, (w * t).max(5.0), track_h, 4.0, self.pal.accent);
        c.fill_circle(kx, ky, if hov { 8.0 } else { 6.5 }, [248, 250, 252, 255]);
        c.fill_circle(kx, ky, 3.4, self.pal.accent);
    }

    /// A slider that has nothing to change now, and what is missing for it.
    fn slider_off(&mut self, [x, y, w]: [f32; 3], label: &str, why: &str) {
        let Some(c) = &mut self.canvas else {
            return;
        };
        let (ink, note) = (faded(self.pal.text), self.pal.muted);
        c.draw_text(self.fonts, [x, y], 14.5, CanvasFont::Regular, label, ink);
        let end = [x + w, y + 1.0];
        c.draw_text_right(self.fonts, end, 12.5, CanvasFont::Regular, why, note);
        let track = faded(self.pal.track);
        c.fill_rounded_rect(x, y + 21.0, w, 8.0, 4.0, track);
    }

    /// Paints the track of a compact slider with the colours it leads to.
    fn ramp(&mut self, [x, y, w]: [f32; 3], color: impl Fn(f32) -> [u8; 4]) {
        const STEPS: usize = 56;
        let Some(c) = &mut self.canvas else {
            return;
        };
        let step = w / STEPS as f32;
        for i in 0..STEPS {
            let shade = color((i as f32 + 0.5) / STEPS as f32);
            c.fill_rect(x + i as f32 * step, y + 21.0, step + 0.6, 8.0, shade);
        }
    }

    fn swatch(&mut self, x: f32, y: f32, sz: f32, col: [u8; 4], active: bool, action: UiAction) {
        let hov = self.push_hit(x, y, sz, sz, action, false);
        let Some(c) = &mut self.canvas else {
            return;
        };
        c.fill_rounded_rect(x, y, sz, sz, 7.0, col);
        if active || hov {
            c.stroke_rounded_rect(
                [x - 2.0, y - 2.0, sz + 4.0, sz + 4.0],
                8.0,
                2.5,
                if active {
                    self.pal.text
                } else {
                    self.pal.accent
                },
            );
        }
    }

    fn finish(
        self,
        model: Mat4,
        glow: bool,
    ) -> (
        DiegeticPanelQuad,
        InteractivePanel,
        Option<OverlayTextureUpdate>,
        Vec<Knob>,
    ) {
        let quad = DiegeticPanelQuad {
            model: model.to_cols_array_2d(),
            texture_id: self.tex_id,
            tint: [1.0, 1.0, 1.0, 1.0],
            hover_glow: if glow || self.hovered_idx.is_some() {
                1.0
            } else {
                0.0
            },
            panel_id: self.id,
        };
        let ip = InteractivePanel {
            id: self.id,
            texture_id: self.tex_id,
            model,
            hits: self.hits,
        };
        let up = self.canvas.map(|c| OverlayTextureUpdate {
            texture_id: self.tex_id,
            width: c.width,
            height: c.height,
            rgba8: c.pixels,
        });
        (quad, ip, up, self.knobs)
    }
}

fn brighten(c: [u8; 4], add: u8) -> [u8; 4] {
    [
        c[0].saturating_add(add),
        c[1].saturating_add(add),
        c[2].saturating_add(add),
        c[3],
    ]
}

fn draw_fps_sparkline(
    canvas: &mut Canvas2D,
    rect: [f32; 4],
    samples: &[u32],
    accent: [u8; 4],
    grid_col: [u8; 4],
) {
    let [x, y, w, h] = rect;
    canvas.fill_rounded_rect(x, y, w, h, 4.0, [0, 0, 0, 56]);
    canvas.draw_line(
        x + 2.0,
        y + h * 0.5,
        x + w - 2.0,
        y + h * 0.5,
        1.0,
        grid_col,
    );
    if samples.len() < 2 {
        return;
    }
    let max_val = samples.iter().copied().max().unwrap_or(60).max(60) as f32;
    for i in 1..samples.len() {
        let x0 = x + 3.0 + ((i - 1) as f32 / (samples.len() - 1) as f32) * (w - 6.0);
        let x1 = x + 3.0 + (i as f32 / (samples.len() - 1) as f32) * (w - 6.0);
        let y0 = y + h - 3.0 - ((samples[i - 1] as f32 / max_val).clamp(0.0, 1.0)) * (h - 6.0);
        let y1 = y + h - 3.0 - ((samples[i] as f32 / max_val).clamp(0.0, 1.0)) * (h - 6.0);
        canvas.draw_line(x0, y0, x1, y1, 2.0, accent);
    }
}

const SKIN_SWATCHES: [[u8; 4]; 5] = [
    [244, 224, 210, 255],
    [232, 198, 174, 255],
    [206, 158, 128, 255],
    [164, 110, 82, 255],
    [108, 70, 52, 255],
];
const HAIR_SWATCHES: [[u8; 4]; 5] = [
    [28, 34, 52, 255],
    [68, 42, 34, 255],
    [192, 148, 92, 255],
    [142, 48, 58, 255],
    [208, 216, 232, 255],
];
const OUTFIT_SWATCHES: [[u8; 4]; 5] = [
    [40, 88, 108, 255],
    [46, 52, 66, 255],
    [142, 54, 62, 255],
    [48, 116, 86, 255],
    [214, 206, 194, 255],
];
const LIP_SWATCHES: [[u8; 4]; 5] = [
    [212, 134, 138, 255],
    [194, 92, 98, 255],
    [164, 52, 64, 255],
    [186, 118, 96, 255],
    [122, 42, 68, 255],
];
const BROW_SWATCHES: [[u8; 4]; 5] = [
    [34, 28, 38, 255],
    [76, 50, 38, 255],
    [142, 96, 58, 255],
    [156, 72, 46, 255],
    [184, 188, 198, 255],
];

pub const DIRTY_MAIN: u8 = 1 << 0;
pub const DIRTY_LEFT: u8 = 1 << 1;
pub const DIRTY_RIGHT: u8 = 1 << 2;
pub const DIRTY_TOP: u8 = 1 << 3;
pub const DIRTY_ALL: u8 = 0xFF;

#[inline]
fn fnv_mix(h: &mut u64, v: u64) {
    *h ^= v;
    *h = h.wrapping_mul(1_099_511_628_211);
}

/// Computes independent content fingerprints for `[TEX_MAIN, TEX_LEFT, TEX_RIGHT, TEX_TOP]`.
/// Live FPS/sparkline telemetry only hashes into `TEX_RIGHT` and `TEX_TOP`, never `TEX_MAIN` or `TEX_LEFT`.
#[must_use]
pub fn compute_diegetic_fingerprints(s: &DiegeticSnapshot) -> [u64; 4] {
    const SEED: u64 = 14_695_981_039_346_656_037;
    let mut main_h = SEED;
    let mut left_h = SEED;
    let mut right_h = SEED;
    let mut top_h = SEED;

    // Common screen/theme/accent/language state
    for h in [&mut main_h, &mut left_h, &mut right_h, &mut top_h] {
        fnv_mix(h, s.screen as u64);
        fnv_mix(h, s.theme as u64);
        fnv_mix(h, s.accent as u64);
        fnv_mix(h, s.language as u64);
    }

    if s.screen == AppScreen::Developer {
        for v in [
            s.physics_motion as u64,
            u64::from(s.paused),
            u64::from(s.slow),
            u64::from(s.hair_style),
            s.bust_preset.map_or(0, |p| p as u64 + 1),
        ] {
            fnv_mix(&mut left_h, v);
        }
        fnv_mix(&mut right_h, u64::from(s.soft_physics_enabled));
        for v in [
            s.soft_jiggle,
            s.soft_stiffness,
            s.soft_gravity,
            s.soft_damping,
            s.tissue_mm[0],
            s.tissue_mm[1],
            s.hair_tip_mm,
        ] {
            fnv_mix(&mut right_h, u64::from(v.to_bits()));
        }
        match s.hovered_hit {
            Some((1, i)) => fnv_mix(&mut left_h, i as u64),
            Some((2, i)) => fnv_mix(&mut right_h, i as u64),
            _ => {}
        }
        return [main_h, left_h, right_h, top_h];
    }

    // TEX_MAIN (StartMenu, Settings, Presets, About)
    if s.screen == AppScreen::Presets {
        fnv_mix(&mut main_h, u64::from(s.show_lore));
    }
    if matches!(s.screen, AppScreen::Settings | AppScreen::Presets) {
        for b in s.status_line.bytes() {
            fnv_mix(&mut main_h, u64::from(b));
        }
    }
    fnv_mix(&mut main_h, s.settings_tab as u64);
    fnv_mix(&mut main_h, s.view_mode as u64);
    fnv_mix(&mut main_h, s.quality as u64);
    fnv_mix(&mut main_h, s.aa_mode as u64);
    fnv_mix(&mut main_h, s.style as u64);
    fnv_mix(&mut main_h, s.detail as u64);
    fnv_mix(&mut main_h, u64::from(s.shadows_enabled));
    fnv_mix(&mut main_h, u64::from(s.ssao_enabled));
    fnv_mix(&mut main_h, u64::from(s.ssr_enabled));
    fnv_mix(&mut main_h, u64::from(s.bloom_enabled));
    fnv_mix(&mut main_h, u64::from(s.dof_enabled));
    fnv_mix(&mut main_h, u64::from(s.oidn_enabled));
    fnv_mix(&mut main_h, u64::from(s.normal_maps_enabled));
    fnv_mix(&mut main_h, u64::from(s.auto_exposure_enabled));
    fnv_mix(&mut main_h, u64::from(s.dust_enabled));
    fnv_mix(
        &mut main_h,
        u64::from(s.render_res[0]) << 32 | u64::from(s.render_res[1]),
    );
    fnv_mix(&mut main_h, u64::from(s.shadow_res));
    fnv_mix(&mut main_h, u64::from(s.show_grid));
    fnv_mix(&mut main_h, s.gender as u64);
    fnv_mix(&mut main_h, u64::from(s.outline_px.to_bits()));
    fnv_mix(&mut main_h, u64::from(s.light_azimuth_deg.to_bits()));
    fnv_mix(&mut main_h, u64::from(s.hash_l1));
    fnv_mix(&mut main_h, u64::from(s.hash_l2));
    fnv_mix(&mut main_h, u64::from(s.hash_l3));
    fnv_mix(&mut main_h, s.tri_count as u64);
    for b in s.adapter_name.bytes() {
        fnv_mix(&mut main_h, u64::from(b));
    }
    if let Some((1, hi)) = s.hovered_hit {
        fnv_mix(&mut main_h, (hi as u64) | (1 << 63));
    }

    // TEX_LEFT (Workspace causal inspector L1/L2/L3/Physics + NewCharacter female plaque)
    fnv_mix(&mut left_h, s.workspace_tab as u64);
    fnv_mix(&mut left_h, u64::from(s.workspace_sub_tab));
    fnv_mix(&mut left_h, u64::from(s.wardrobe.hash(0x811c9dc5)));
    fnv_mix(&mut left_h, s.motif as u64);
    for v in s
        .design
        .values()
        .into_iter()
        .chain(s.hair.values())
        .chain(s.hair_color)
        .chain(s.closet.values())
        .chain([f32::from(s.edit_tips), f32::from(s.edit_dye as u8)])
    {
        fnv_mix(&mut left_h, u64::from(v.to_bits()));
    }
    fnv_mix(&mut left_h, u64::from(s.right_hand));
    fnv_mix(&mut left_h, s.gender as u64);
    fnv_mix(&mut left_h, s.expression_preset as u64);
    fnv_mix(&mut left_h, u64::from(s.soft_physics_enabled));
    fnv_mix(&mut left_h, s.physics_motion as u64);
    for st in s.limb_presence {
        fnv_mix(&mut left_h, st as u64);
    }
    for v in [
        s.finger_curl[0],
        s.finger_curl[1],
        s.height_delta,
        s.shoulder_width,
        s.ribcage_width,
        s.waist_width,
        s.pelvis_width,
        s.torso_length,
        s.neck_length,
        s.arm_length,
        s.forearm_ratio,
        s.hand_size,
        s.leg_length,
        s.stance_in,
        s.limb_taper,
        s.thigh_shin_ratio,
        s.head_size,
        s.head_width,
        s.head_elongation,
        s.jaw_width,
        s.chin_length,
        s.foot_size,
        s.shoulder_abd_deg,
        s.elbow_flex_deg,
        s.spine_arch_deg,
        s.hip_tilt_deg,
        s.torso_lean_deg,
        s.head_yaw_deg,
        s.head_pitch_deg,
        s.muscle_mass,
        s.chest_muscle,
        s.arm_muscle,
        s.core_muscle,
        s.back_muscle,
        s.leg_muscle,
        s.glute_muscle,
        s.belly_size,
        s.waist_fat,
        s.thigh_fat,
        s.arm_fat,
        s.bust_size,
        s.bust_fullness,
        s.bust_ptosis,
        s.bust_separation,
        s.bust_height,
        s.bust_base_width,
        s.bust_lower_fullness,
        s.bust_tail,
        s.bust_asymmetry,
        s.bust_firmness,
        s.glute_volume,
        s.glute_lift,
        s.glute_width,
        s.glute_upper_fullness,
        s.glute_fold,
        s.hip_roundness,
        s.body_fat,
        s.skin_thickness_mm,
        s.skin_smoothness,
        s.eye_hue_deg,
        s.expression_intensity,
        s.blink_weight,
        s.jaw_open,
        s.eye_yaw_deg,
        s.eye_pitch_deg,
        s.soft_stiffness,
        s.soft_damping,
        s.soft_gravity,
        s.soft_jiggle,
        s.peeler,
        // Shown in whole centimetres, breathing moves it by less.
        (s.height_m * 100.0).round(),
    ] {
        fnv_mix(&mut left_h, u64::from(v.to_bits()));
    }
    fnv_mix(&mut left_h, u64::from(s.hair_style));
    fnv_mix(&mut left_h, u64::from(s.outfit_style));
    s.fitting.mix(&mut left_h);
    fnv_mix(&mut left_h, u64::from(s.skin_preset));
    fnv_mix(&mut left_h, u64::from(s.hair_preset));
    fnv_mix(&mut left_h, u64::from(s.outfit_preset));
    fnv_mix(&mut left_h, u64::from(s.lip_color_preset));
    fnv_mix(&mut left_h, u64::from(s.brow_color_preset));
    fnv_mix(&mut left_h, s.face_detail.freckle_pattern as u64);
    fnv_mix(&mut left_h, s.face_detail.mole_preset as u64);
    for v in [
        s.face.forehead_height,
        s.face.brow_ridge,
        s.face.cheekbone_prominence,
        s.face.cheekbone_height,
        s.face.cheek_fullness,
        s.face.jaw_angle,
        s.face.chin_width,
        s.face.chin_projection,
        s.face.nose_length,
        s.face.nose_projection,
        s.face.nose_bridge_height,
        s.face.nose_bridge_width,
        s.face.nose_bridge_curve,
        s.face.nose_tip_size,
        s.face.nose_tip_upturn,
        s.face.nose_width,
        s.face.nostril_flare,
        s.face.nostril_height,
        s.face.nose_asymmetry,
        s.face.eye_size,
        s.face.eye_spacing,
        s.face.eye_height,
        s.face.eye_depth,
        s.face.eye_slant,
        s.face.eye_openness,
        s.portrait.compact,
        s.portrait.profile,
        s.portrait.oval,
        s.portrait.taper,
        s.portrait.round_eyes,
        s.portrait.relief,
        s.portrait.petals,
        s.portrait.motion,
        s.face.eyelid_hood,
        s.face.iris_size,
        s.face.pupil_size,
        s.face.brow_height,
        s.face.brow_arch,
        s.face.brow_tilt,
        s.face.brow_thickness,
        s.face.brow_spacing,
        s.face.brow_length,
        s.face.mouth_width,
        s.face.mouth_height,
        s.face.mouth_protrusion,
        s.face.upper_lip_fullness,
        s.face.lower_lip_fullness,
        s.face.lip_cupids_bow,
        s.face.mouth_corners,
        s.face.ear_size,
        s.face.ear_flare,
        s.face.ear_pointed,
        s.face_detail.freckle_density,
        s.face_detail.freckle_intensity,
        s.face_detail.freckle_size,
        s.face_detail.freckle_spread,
        s.face_detail.freckle_warmth,
        s.face_detail.freckle_seed,
        s.face_detail.mole_intensity,
        s.face_detail.blush_intensity,
        s.face_detail.nose_blush,
        s.face_detail.under_eye_shade,
        s.face_detail.face_pore_detail,
        s.face_detail.lip_tint_strength,
        s.face_detail.lip_gloss,
        s.face_detail.nose_definition,
        s.face_detail.face_realism_shading,
        s.face_detail.eye_heterochromia_deg,
        s.face_detail.eye_saturation,
    ] {
        fnv_mix(&mut left_h, u64::from(v.to_bits()));
    }
    for c in s
        .face_detail
        .lip_color_linear
        .iter()
        .chain(s.face_detail.blush_color_linear.iter())
        .chain(s.face_detail.brow_color_linear.iter())
    {
        fnv_mix(&mut left_h, u64::from(c.to_bits()));
    }
    fnv_mix(&mut left_h, u64::from(s.hash_l1));
    fnv_mix(&mut left_h, u64::from(s.hash_l2));
    fnv_mix(&mut left_h, u64::from(s.hash_l3));
    if let Some((1, hi)) = s.hovered_hit {
        fnv_mix(&mut left_h, (hi as u64) | (1 << 63));
    }

    // TEX_RIGHT (Workspace peeler/view/export + live FPS sparkline + NewCharacter male plaque)
    fnv_mix(&mut right_h, s.view_mode as u64);
    fnv_mix(&mut right_h, s.style as u64);
    fnv_mix(&mut right_h, s.detail as u64);
    fnv_mix(&mut right_h, s.gender as u64);
    fnv_mix(&mut right_h, u64::from(s.shadows_enabled));
    fnv_mix(&mut right_h, u64::from(s.normal_maps_enabled));
    fnv_mix(&mut right_h, u64::from(s.show_xray));
    fnv_mix(&mut right_h, u64::from(s.show_tension));
    fnv_mix(&mut right_h, u64::from(u16::from_le_bytes(s.activation)));
    for value in [s.peeler, s.divider, s.light_azimuth_deg, s.outline_px] {
        fnv_mix(&mut right_h, u64::from(value.to_bits()));
    }
    fnv_mix(
        &mut right_h,
        u64::from(s.render_res[0]) << 32 | u64::from(s.render_res[1]),
    );
    fnv_mix(&mut right_h, u64::from(s.shadow_res));
    fnv_mix(&mut right_h, s.tri_count as u64);
    fnv_mix(&mut right_h, u64::from(s.fps.round() as u32));
    fnv_mix(&mut right_h, u64::from(s.low_1_fps));
    fnv_mix(&mut right_h, u64::from((s.frame_ms * 10.0).round() as u32));
    for &sample in &s.fps_history {
        fnv_mix(&mut right_h, u64::from(sample));
    }
    for b in s.last_picked.bytes() {
        fnv_mix(&mut right_h, u64::from(b));
    }
    for b in s.status_line.bytes() {
        fnv_mix(&mut right_h, u64::from(b));
    }
    if let Some((2, hi)) = s.hovered_hit {
        fnv_mix(&mut right_h, (hi as u64) | (1 << 63));
    }

    // TEX_TOP (Workspace top bar + NewCharacter header)
    fnv_mix(&mut top_h, s.gender as u64);
    fnv_mix(&mut top_h, u64::from(s.paused));
    fnv_mix(&mut top_h, s.view_mode as u64);
    fnv_mix(&mut top_h, s.style as u64);
    fnv_mix(&mut top_h, u64::from(s.fps.round() as u32));
    if let Some((3, hi)) = s.hovered_hit {
        fnv_mix(&mut top_h, (hi as u64) | (1 << 63));
    }

    [main_h, left_h, right_h, top_h]
}

/// Builds the full Blender-matched 3D diegetic scene panels, metallic housings,
/// physical 3D slider knobs, and 5 physical 3D accent color cubes for the current screen.
/// Panels whose bit is cleared in `dirty_mask` skip all CPU pixel rasterization while preserving
/// exact 3D transforms, `HitRegion`s, and physical knob geometry.
#[must_use]
pub fn build_diegetic_ui(
    snap: &DiegeticSnapshot,
    cam_pos: Vec3,
    cam_target: Vec3,
    aspect: f32,
    fonts: &StudioFontSet,
    dirty_mask: u8,
) -> DiegeticSceneFrame {
    let pal = make_palette(snap.theme, snap.accent);
    let mut frame = DiegeticSceneFrame {
        quads: Vec::new(),
        panels: Vec::new(),
        solid_vertices: Vec::new(),
        solid_indices: Vec::new(),
        texture_updates: Vec::new(),
    };
    let lang = snap.language;
    let draw_main = (dirty_mask & DIRTY_MAIN) != 0;
    let draw_left = (dirty_mask & DIRTY_LEFT) != 0;
    let draw_right = (dirty_mask & DIRTY_RIGHT) != 0;
    let draw_top = (dirty_mask & DIRTY_TOP) != 0;

    match snap.screen {
        AppScreen::Developer => {
            for (id, tex, draw, direction) in [
                (1, TEX_LEFT, draw_left, -1.0),
                (2, TEX_RIGHT, draw_right, 1.0),
            ] {
                let model = panel_model_cam_rel(
                    cam_pos,
                    cam_target,
                    CamPanelSpec {
                        dist: 2.40,
                        offset_xy: [direction * (0.78 * aspect - 0.40).clamp(0.49, 1.12), 0.0],
                        yaw_rel_deg: -direction * 14.0,
                        pitch_rel_deg: 0.0,
                        size_m: [0.63, 1.05],
                    },
                );
                push_panel_housing(
                    &mut frame.solid_vertices,
                    &mut frame.solid_indices,
                    model,
                    &pal,
                    id == 1,
                    id == 2,
                );
                let mut panel =
                    PanelBuilder::new(id, tex, 480, 800, fonts, &pal, snap.hovered_hit, draw);
                if id == 1 {
                    developer::scenes(&mut panel, snap);
                } else {
                    developer::physics(&mut panel, snap);
                }
                let (quad, hits, texture, knobs) = panel.finish(model, false);
                push_knobs(&mut frame, model, knobs, pal.accent_lin);
                frame.quads.push(quad);
                frame.panels.push(hits);
                if let Some(update) = texture {
                    frame.texture_updates.push(update);
                }
            }
        }
        AppScreen::StartMenu => {
            let model = panel_model(Vec3::new(-1.04, 0.90, 0.12), 20.0, 0.0, 0.86, 1.22);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                model,
                &pal,
                true,
                false,
            );
            let mut pb = PanelBuilder::new(
                1,
                TEX_MAIN,
                540,
                760,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_main,
            );
            pb.fill_rounded_rect(
                34.0,
                32.0,
                128.0,
                28.0,
                6.0,
                [pal.accent[0], pal.accent[1], pal.accent[2], 46],
            );
            pb.text(
                [46.0, 36.0],
                13.5,
                CanvasFont::Mono,
                "DX12 NATIVE",
                pal.accent,
            );
            pb.text([34.0, 78.0], 44.0, CanvasFont::Bold, "ANATOMIC", pal.text);
            pb.text(
                [34.0, 124.0],
                34.0,
                CanvasFont::Bold,
                "BODY STUDIO",
                pal.accent,
            );
            pb.text(
                [34.0, 168.0],
                15.0,
                CanvasFont::Regular,
                tr(
                    lang,
                    "Каузальный 3D-движок: L1 → L2 → L3",
                    "Causal 3D Engine: L1 → L2 → L3",
                ),
                pal.muted,
            );

            pb.menu_item(
                [32.0, 202.0, 476.0, 70.0],
                tr(lang, "Создать персонажа", "New Character"),
                tr(
                    lang,
                    "Выбрать женскую или мужскую базу",
                    "Choose Female or Male sculpted canon",
                ),
                true,
                UiAction::Navigate(AppScreen::NewCharacter),
            );
            pb.menu_item(
                [32.0, 282.0, 476.0, 70.0],
                tr(lang, "Продолжить", "Continue"),
                tr(
                    lang,
                    "Открыть рабочую 3D-сцену",
                    "Enter the 3D studio workspace",
                ),
                false,
                UiAction::Navigate(AppScreen::Workspace),
            );
            pb.menu_item(
                [32.0, 362.0, 476.0, 70.0],
                tr(lang, "Пресеты", "Presets"),
                tr(
                    lang,
                    "Сравнить каузальные состояния L1/L2/L3",
                    "Explore causal L1/L2/L3 presets",
                ),
                false,
                UiAction::Navigate(AppScreen::Presets),
            );
            pb.menu_item(
                [32.0, 442.0, 476.0, 70.0],
                tr(lang, "Настройки", "Settings"),
                tr(
                    lang,
                    "Графика DX12, тема, акцент, язык",
                    "DX12 graphics, theme, accent, language",
                ),
                false,
                UiAction::Navigate(AppScreen::Settings),
            );
            pb.menu_item(
                [32.0, 522.0, 476.0, 70.0],
                tr(lang, "Для разработчиков", "Developer mode"),
                tr(
                    lang,
                    "Сцены, анимация и проверка физики",
                    "Scenes, animation and physics tests",
                ),
                false,
                UiAction::Navigate(AppScreen::Developer),
            );
            pb.menu_item(
                [32.0, 602.0, 476.0, 70.0],
                tr(lang, "О программе", "About"),
                tr(
                    lang,
                    "Архитектура движка и спецификации",
                    "Engine architecture & specs",
                ),
                false,
                UiAction::Navigate(AppScreen::About),
            );

            pb.text(
                [34.0, 682.0],
                13.5,
                CanvasFont::Mono,
                &format!("{}  ·  {} tris", snap.adapter_name, snap.tri_count),
                pal.muted,
            );
            pb.text(
                [34.0, 706.0],
                12.5,
                CanvasFont::Mono,
                "HLSL SM 5.1  ·  ABCS v1  ·  85 bones",
                pal.muted,
            );

            let (q, ip, up, _) = pb.finish(model, false);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }
        }

        AppScreen::Settings => {
            let model = panel_model(Vec3::new(-1.14, 0.92, 0.08), 18.0, 0.0, 1.26, 0.98);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                model,
                &pal,
                true,
                false,
            );

            // 5 physical 3D accent color cubes along top edge (Blender 00 | 3D Studio UI!)
            let presets = AccentPreset::ALL;
            for (i, ap) in presets.iter().enumerate() {
                let cx = -0.34 + (i as f32) * 0.17;
                let spin = if snap.accent == *ap {
                    snap.elapsed_sec * 1.4
                } else {
                    0.35 + (i as f32) * 0.2
                };
                let cube_m = model
                    * Mat4::from_translation(Vec3::new(cx, 0.565, 0.02))
                    * Mat4::from_rotation_y(spin)
                    * Mat4::from_rotation_x(0.45);
                let sz = if snap.accent == *ap { 0.042 } else { 0.030 };
                let col = rgba8_to_lin(hex_to_rgba8(ap.hex_for_theme(snap.theme), 255));
                push_box(
                    &mut frame.solid_vertices,
                    &mut frame.solid_indices,
                    cube_m,
                    Vec3::ZERO,
                    Vec3::splat(sz),
                    col,
                );
            }

            let mut pb = PanelBuilder::new(
                1,
                TEX_MAIN,
                820,
                650,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_main,
            );
            pb.button(
                [24.0, 22.0, 120.0, 42.0],
                tr(lang, "← Меню", "← Menu"),
                false,
                UiAction::Navigate(AppScreen::StartMenu),
            );
            pb.text(
                [166.0, 24.0],
                30.0,
                CanvasFont::Bold,
                tr(lang, "Настройки 3D-студии", "3D Studio Settings"),
                pal.text,
            );

            // 5 Settings Tabs
            for (i, tab) in SettingsTab::ALL.iter().enumerate() {
                pb.button(
                    [24.0 + (i as f32) * 155.0, 82.0, 146.0, 42.0],
                    tab.label(lang),
                    snap.settings_tab == *tab,
                    UiAction::SelectSettingsTab(*tab),
                );
            }

            match snap.settings_tab {
                SettingsTab::Graphics => {
                    pb.text(
                        [28.0, 148.0],
                        17.0,
                        CanvasFont::Bold,
                        tr(lang, "Качество рендера DX12", "DX12 Render Quality"),
                        pal.text,
                    );
                    for (i, (q, lbl)) in [
                        (QualityPreset::Low, "Low"),
                        (QualityPreset::Medium, "Medium"),
                        (QualityPreset::High, "High"),
                        (QualityPreset::Ultra, "Ultra"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        pb.button(
                            [28.0 + (i as f32) * 190.0, 178.0, 178.0, 42.0],
                            lbl,
                            snap.quality == *q,
                            UiAction::SetQuality(*q),
                        );
                    }

                    let prof = snap.quality.pipeline_profile();
                    let msaa_active = prof.render_scale >= 0.90
                        && matches!(snap.aa_mode, AaMode::Smaa1x | AaMode::Taa);
                    pb.text(
                        [28.0, 226.0],
                        12.0,
                        CanvasFont::Mono,
                        &format!(
                            "{}×{}  ·  {}  ·  {}px Sh  ·  GTAO {}×{}  ·  Bloom {}  ·  SSR {}  ·  {}",
                            snap.render_res[0],
                            snap.render_res[1],
                            if msaa_active { "MSAA 4×" } else { "1×" },
                            snap.shadow_res,
                            prof.gtao_slices,
                            prof.gtao_steps,
                            prof.bloom_levels,
                            if snap.ssr_enabled { "ON" } else { "OFF" },
                            if prof.catmull_rom_final {
                                "Catmull-Rom"
                            } else {
                                "RCAS"
                            },
                        ),
                        pal.muted,
                    );

                    pb.text(
                        [28.0, 254.0],
                        17.0,
                        CanvasFont::Bold,
                        tr(lang, "Сглаживание (Anti-Aliasing)", "Anti-Aliasing"),
                        pal.text,
                    );
                    for (i, (aa, lbl)) in [
                        (AaMode::Smaa1x, "MSAA4+SMAA"),
                        (AaMode::Taa, "MSAA4+TAA"),
                        (AaMode::Fxaa, "FXAA 3.11"),
                        (AaMode::Off, tr(lang, "Выкл", "Off")),
                    ]
                    .iter()
                    .enumerate()
                    {
                        pb.button(
                            [28.0 + (i as f32) * 190.0, 282.0, 178.0, 42.0],
                            lbl,
                            snap.aa_mode == *aa,
                            UiAction::SetAaMode(*aa),
                        );
                    }

                    pb.text(
                        [28.0, 338.0],
                        17.0,
                        CanvasFont::Bold,
                        tr(lang, "Стиль шейдера", "Shader Style"),
                        pal.text,
                    );
                    pb.button(
                        [28.0, 368.0, 370.0, 44.0],
                        "Anime NPR Porcelain",
                        snap.style == StyleProfile::Anime,
                        UiAction::SetStyle(StyleProfile::Anime),
                    );
                    pb.button(
                        [416.0, 368.0, 374.0, 44.0],
                        "Real PBR GGX + AgX",
                        snap.style == StyleProfile::Real,
                        UiAction::SetStyle(StyleProfile::Real),
                    );

                    pb.slider(
                        [28.0, 428.0, 760.0],
                        tr(
                            lang,
                            "Толщина Anime-контура (px)",
                            "Anime Outline Width (px)",
                        ),
                        snap.outline_px,
                        [0.0, 2.8],
                        format!("{:.2}", snap.outline_px),
                        SliderId::OutlinePx,
                    );
                    pb.button(
                        [28.0, 492.0, 246.0, 44.0],
                        if snap.shadows_enabled {
                            tr(lang, "Тени PCF: ВКЛ", "PCF Shadows: ON")
                        } else {
                            tr(lang, "Тени PCF: ВЫКЛ", "PCF Shadows: OFF")
                        },
                        snap.shadows_enabled,
                        UiAction::ToggleShadows,
                    );
                    pb.button(
                        [286.0, 492.0, 246.0, 44.0],
                        if snap.ssao_enabled {
                            tr(lang, "GTAO+Контакт: ВКЛ", "GTAO+Contact: ON")
                        } else {
                            tr(lang, "GTAO+Контакт: ВЫКЛ", "GTAO+Contact: OFF")
                        },
                        snap.ssao_enabled,
                        UiAction::ToggleSsao,
                    );
                    pb.button(
                        [544.0, 492.0, 246.0, 44.0],
                        if snap.ssr_enabled {
                            tr(lang, "SSR Отраж.: ВКЛ", "SSR Refl.: ON")
                        } else {
                            tr(lang, "SSR Отраж.: ВЫКЛ", "SSR Refl.: OFF")
                        },
                        snap.ssr_enabled,
                        UiAction::ToggleSsr,
                    );
                    pb.button(
                        [28.0, 548.0, 246.0, 44.0],
                        if snap.bloom_enabled {
                            tr(lang, "Bloom+Streak: ВКЛ", "Bloom+Streak: ON")
                        } else {
                            tr(lang, "Bloom+Streak: ВЫКЛ", "Bloom+Streak: OFF")
                        },
                        snap.bloom_enabled,
                        UiAction::ToggleBloom,
                    );
                    pb.button(
                        [286.0, 548.0, 246.0, 44.0],
                        if snap.dof_enabled {
                            tr(lang, "Портрет DOF: ВКЛ", "Portrait DOF: ON")
                        } else {
                            tr(lang, "Портрет DOF: ВЫКЛ", "Portrait DOF: OFF")
                        },
                        snap.dof_enabled,
                        UiAction::ToggleDof,
                    );
                    pb.button(
                        [544.0, 548.0, 246.0, 44.0],
                        if snap.oidn_enabled {
                            tr(lang, "OIDN Денойзер: ВКЛ", "OIDN Denoiser: ON")
                        } else {
                            tr(lang, "OIDN Денойзер: ВЫКЛ", "OIDN Denoiser: OFF")
                        },
                        snap.oidn_enabled,
                        UiAction::ToggleOidn,
                    );
                }
                SettingsTab::Theme => {
                    pb.text(
                        [28.0, 152.0],
                        19.0,
                        CanvasFont::Bold,
                        tr(lang, "Тема площадки и сетки", "Stage & Grid Theme"),
                        pal.text,
                    );
                    pb.button(
                        [28.0, 192.0, 370.0, 50.0],
                        tr(lang, "Тёмная тема", "Dark Theme"),
                        snap.theme == StudioThemeMode::Dark,
                        UiAction::SetTheme(StudioThemeMode::Dark),
                    );
                    pb.button(
                        [416.0, 192.0, 374.0, 50.0],
                        tr(lang, "Светлая тема", "Light Theme"),
                        snap.theme == StudioThemeMode::Light,
                        UiAction::SetTheme(StudioThemeMode::Light),
                    );

                    pb.text(
                        [28.0, 268.0],
                        17.0,
                        CanvasFont::Bold,
                        tr(
                            lang,
                            "Цвет акцента (синхрон с 3D-кубами)",
                            "Accent Color (synced to 3D cubes)",
                        ),
                        pal.text,
                    );
                    for (i, ap) in presets.iter().enumerate() {
                        let col = hex_to_rgba8(ap.hex_for_theme(snap.theme), 255);
                        pb.swatch(
                            28.0 + (i as f32) * 86.0,
                            304.0,
                            68.0,
                            col,
                            snap.accent == *ap,
                            UiAction::SetAccent(*ap),
                        );
                    }

                    pb.button(
                        [28.0, 412.0, 370.0, 52.0],
                        if snap.show_grid {
                            tr(lang, "Сетка пола: ВИДИМА", "Floor Grid: VISIBLE")
                        } else {
                            tr(lang, "Сетка пола: СКРЫТА", "Floor Grid: HIDDEN")
                        },
                        snap.show_grid,
                        UiAction::ToggleGrid,
                    );
                    pb.button(
                        [416.0, 412.0, 374.0, 52.0],
                        if snap.view_mode == ViewStageMode::Triad {
                            tr(lang, "Режим: Триада L1|L2|L3", "Mode: Triad L1|L2|L3")
                        } else {
                            tr(lang, "Режим: Одиночный", "Mode: Single Hero")
                        },
                        snap.view_mode == ViewStageMode::Triad,
                        UiAction::SetViewMode(if snap.view_mode == ViewStageMode::Triad {
                            ViewStageMode::Single
                        } else {
                            ViewStageMode::Triad
                        }),
                    );
                    pb.text([28.0, 496.0], 15.0, CanvasFont::Regular, tr(lang, "Фон и пространственная сетка реагируют на тему и акцент в реальном времени.", "Backdrop and spatial grid react to the active theme and accent in real time."), pal.muted);
                }
                SettingsTab::CameraUx => {
                    pb.text(
                        [28.0, 148.0],
                        19.0,
                        CanvasFont::Bold,
                        tr(
                            lang,
                            "Студийный свет, материалы и камера",
                            "Studio Lighting, Materials & Camera",
                        ),
                        pal.text,
                    );
                    pb.slider(
                        [28.0, 198.0, 760.0],
                        tr(lang, "Азимут ключевого света (°)", "Key Light Azimuth (°)"),
                        snap.light_azimuth_deg,
                        [-180.0, 180.0],
                        format!("{:.0}°", snap.light_azimuth_deg),
                        SliderId::LightAzimuth,
                    );
                    pb.button(
                        [28.0, 274.0, 246.0, 48.0],
                        if snap.normal_maps_enabled {
                            tr(lang, "Микро-нормали: ВКЛ", "Micro-Normals: ON")
                        } else {
                            tr(lang, "Микро-нормали: ВЫКЛ", "Micro-Normals: OFF")
                        },
                        snap.normal_maps_enabled,
                        UiAction::ToggleNormalMaps,
                    );
                    pb.button(
                        [286.0, 274.0, 246.0, 48.0],
                        if snap.auto_exposure_enabled {
                            tr(lang, "Авто-эксп.+Split: ВКЛ", "AutoExp+Split: ON")
                        } else {
                            tr(lang, "Авто-эксп.+Split: ВЫКЛ", "AutoExp+Split: OFF")
                        },
                        snap.auto_exposure_enabled,
                        UiAction::ToggleAutoExposure,
                    );
                    pb.button(
                        [544.0, 274.0, 246.0, 48.0],
                        if snap.dust_enabled {
                            tr(lang, "Студ. пыль: ВКЛ", "Studio Dust: ON")
                        } else {
                            tr(lang, "Студ. пыль: ВЫКЛ", "Studio Dust: OFF")
                        },
                        snap.dust_enabled,
                        UiAction::ToggleDust,
                    );
                    pb.text(
                        [28.0, 350.0],
                        16.5,
                        CanvasFont::Bold,
                        tr(lang, "Быстрые ракурсы камеры", "Quick Camera Presets"),
                        pal.text,
                    );
                    pb.button(
                        [28.0, 384.0, 246.0, 48.0],
                        tr(lang, "Спереди (Front)", "Front"),
                        false,
                        UiAction::SelectCameraPreset(CameraPresetId::Front),
                    );
                    pb.button(
                        [286.0, 384.0, 246.0, 48.0],
                        tr(lang, "Три четверти (3/4)", "Three-Quarter (3/4)"),
                        false,
                        UiAction::SelectCameraPreset(CameraPresetId::ThreeQuarter),
                    );
                    pb.button(
                        [544.0, 384.0, 246.0, 48.0],
                        tr(lang, "Лицо (Face / DOF)", "Face Portrait (DOF)"),
                        false,
                        UiAction::SelectCameraPreset(CameraPresetId::Face),
                    );
                    pb.button(
                        [28.0, 456.0, 370.0, 48.0],
                        if snap.shadows_enabled {
                            tr(lang, "PCF Shadow Map: ВКЛ", "PCF Shadow Map: ON")
                        } else {
                            tr(lang, "PCF Shadow Map: ВЫКЛ", "PCF Shadow Map: OFF")
                        },
                        snap.shadows_enabled,
                        UiAction::ToggleShadows,
                    );
                    pb.button(
                        [416.0, 456.0, 374.0, 48.0],
                        if snap.ssao_enabled {
                            tr(lang, "Multi-Slice GTAO: ВКЛ", "Multi-Slice GTAO: ON")
                        } else {
                            tr(lang, "Multi-Slice GTAO: ВЫКЛ", "Multi-Slice GTAO: OFF")
                        },
                        snap.ssao_enabled,
                        UiAction::ToggleSsao,
                    );
                    pb.text([28.0, 536.0],
                        14.0,
                        CanvasFont::Regular,
                        tr(
                            lang,
                            "PMREM softbox кубмапа, Sobel микро-нормали и Karis Bloom активны в DX12.",
                            "PMREM softbox cubemap, Sobel micro-normals & Karis Bloom run on DX12.",
                        ),
                        pal.muted,
                    );
                }
                SettingsTab::ExportScripts => {
                    pb.text(
                        [28.0, 152.0],
                        19.0,
                        CanvasFont::Bold,
                        tr(
                            lang,
                            "Уровень детализации и экспорт",
                            "Mesh Detail & Export",
                        ),
                        pal.text,
                    );
                    for (i, (d, lbl)) in [
                        (MeshDetailLevel::Draft, "Draft"),
                        (MeshDetailLevel::Standard, "Standard"),
                        (MeshDetailLevel::High, "High (CC)"),
                        (MeshDetailLevel::Ultra, "Ultra (CC)"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        pb.button(
                            [28.0 + (i as f32) * 190.0, 196.0, 178.0, 52.0],
                            lbl,
                            snap.detail == *d,
                            UiAction::SetDetail(*d),
                        );
                    }
                    pb.button(
                        [28.0, 284.0, 370.0, 52.0],
                        tr(lang, "Экспорт glTF 2.0 (.glb)", "Export glTF 2.0 (.glb)"),
                        false,
                        UiAction::ExportGlb,
                    );
                    pb.button(
                        [416.0, 284.0, 374.0, 52.0],
                        tr(lang, "Экспорт VRM 1.0 (.vrm)", "Export VRM 1.0 (.vrm)"),
                        false,
                        UiAction::ExportVrm,
                    );
                    pb.button(
                        [28.0, 366.0, 370.0, 52.0],
                        tr(lang, "База: Female (168 см)", "Base: Female (168 cm)"),
                        snap.gender == CharacterGender::Female,
                        UiAction::SelectGender(CharacterGender::Female),
                    );
                    pb.button(
                        [416.0, 366.0, 374.0, 52.0],
                        tr(lang, "База: Male (182 см)", "Base: Male (182 cm)"),
                        snap.gender == CharacterGender::Male,
                        UiAction::SelectGender(CharacterGender::Male),
                    );
                    pb.text(
                        [28.0, 440.0],
                        18.0,
                        CanvasFont::Bold,
                        tr(
                            lang,
                            "Конфигурация модели (.json)",
                            "Model Configuration (.json)",
                        ),
                        pal.text,
                    );
                    pb.button(
                        [28.0, 474.0, 370.0, 52.0],
                        tr(lang, "Сохранить модель (.json)", "Export Model (.json)"),
                        false,
                        UiAction::ExportModelConfig,
                    );
                    pb.button(
                        [416.0, 474.0, 374.0, 52.0],
                        tr(lang, "Загрузить модель (.json)", "Import Model (.json)"),
                        false,
                        UiAction::ImportModelConfig,
                    );
                    pb.text(
                        [28.0, 544.0],
                        13.5,
                        CanvasFont::Regular,
                        tr(
                            lang,
                            "L1/L2/L3, лицо, волосы, одежда, физика и стиль · можно перетащить .json в окно",
                            "L1/L2/L3, face, hair, outfits, physics & style · drag-and-drop .json onto window",
                        ),
                        pal.muted,
                    );
                    pb.text(
                        [28.0, 582.0],
                        13.5,
                        CanvasFont::Mono,
                        &snap.status_line,
                        pal.accent,
                    );
                }
                SettingsTab::LanguageSystem => {
                    pb.text(
                        [28.0, 152.0],
                        19.0,
                        CanvasFont::Bold,
                        tr(lang, "Язык интерфейса", "Interface Language"),
                        pal.text,
                    );
                    pb.button(
                        [28.0, 196.0, 240.0, 52.0],
                        "Русский (RU)",
                        lang == UiLanguage::Ru,
                        UiAction::SetLanguage(UiLanguage::Ru),
                    );
                    pb.button(
                        [284.0, 196.0, 240.0, 52.0],
                        "English (EN)",
                        lang == UiLanguage::En,
                        UiAction::SetLanguage(UiLanguage::En),
                    );
                    pb.text(
                        [28.0, 290.0],
                        15.0,
                        CanvasFont::Mono,
                        &format!("GPU: {}", snap.adapter_name),
                        pal.text,
                    );
                    pb.text(
                        [28.0, 322.0],
                        15.0,
                        CanvasFont::Mono,
                        "Engine: Native DirectX 12 / HLSL SM 5.1",
                        pal.accent,
                    );
                    pb.text(
                        [28.0, 354.0],
                        15.0,
                        CanvasFont::Mono,
                        "Loader: Async DX12 Atelier + Hourglass",
                        pal.muted,
                    );
                }
            }

            let (q, ip, up, knobs) = pb.finish(model, false);
            push_knobs(&mut frame, model, knobs, pal.accent_lin);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }
        }

        AppScreen::NewCharacter => {
            // Top slim floating bar
            let m_top = panel_model(Vec3::new(0.0, 2.08, -0.10), 0.0, -5.0, 1.48, 0.20);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                m_top,
                &pal,
                false,
                false,
            );
            let mut pt = PanelBuilder::new(
                3,
                TEX_TOP,
                880,
                120,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_top,
            );
            pt.button(
                [20.0, 28.0, 150.0, 62.0],
                tr(lang, "← Меню", "← Menu"),
                false,
                UiAction::Navigate(AppScreen::StartMenu),
            );
            pt.text_c(
                [510.0, 60.0],
                32.0,
                CanvasFont::Bold,
                tr(
                    lang,
                    "ВЫБЕРИТЕ АНАТОМИЧЕСКУЮ БАЗУ",
                    "SELECT ANATOMICAL BASE",
                ),
                pal.text,
            );
            let (q, ip, up, _) = pt.finish(m_top, false);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }

            // Female angled 3D plaque shifted clearly outside left silhouette
            let mf = panel_model(Vec3::new(-1.24, 0.42, 0.16), 20.0, -6.0, 0.64, 0.30);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                mf,
                &pal,
                true,
                false,
            );
            let mut pf = PanelBuilder::new(
                1,
                TEX_LEFT,
                480,
                224,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_left,
            );
            pf.text(
                [26.0, 22.0],
                28.0,
                CanvasFont::Bold,
                tr(lang, "ЖЕНСКАЯ (F)", "FEMALE (F)"),
                pal.text,
            );
            pf.text(
                [26.0, 60.0],
                16.0,
                CanvasFont::Mono,
                "168 cm  ·  85 bones  ·  L1→L2→L3",
                pal.muted,
            );
            pf.button(
                [26.0, 114.0, 428.0, 74.0],
                tr(lang, "Выбрать и начать", "Select & Start"),
                snap.gender == CharacterGender::Female,
                UiAction::SelectGender(CharacterGender::Female),
            );
            let (q, ip, up, _) = pf.finish(mf, false);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }

            // Male angled 3D plaque shifted clearly outside right silhouette
            let mm = panel_model(Vec3::new(1.24, 0.42, 0.16), -20.0, -6.0, 0.64, 0.30);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                mm,
                &pal,
                false,
                true,
            );
            let mut pm = PanelBuilder::new(
                2,
                TEX_RIGHT,
                480,
                224,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_right,
            );
            pm.text(
                [26.0, 22.0],
                28.0,
                CanvasFont::Bold,
                tr(lang, "МУЖСКАЯ (M)", "MALE (M)"),
                pal.text,
            );
            pm.text(
                [26.0, 60.0],
                16.0,
                CanvasFont::Mono,
                "182 cm  ·  85 bones  ·  L1→L2→L3",
                pal.muted,
            );
            pm.button(
                [26.0, 114.0, 428.0, 74.0],
                tr(lang, "Выбрать и начать", "Select & Start"),
                snap.gender == CharacterGender::Male,
                UiAction::SelectGender(CharacterGender::Male),
            );
            let (q, ip, up, _) = pm.finish(mm, false);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }
        }

        AppScreen::Presets => {
            let model = panel_model(Vec3::new(-0.96, 0.90, 0.12), 20.0, 0.0, 0.98, 1.18);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                model,
                &pal,
                true,
                false,
            );
            let mut pb = PanelBuilder::new(
                1,
                TEX_MAIN,
                600,
                720,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_main,
            );
            gallery::draw(&mut pb, snap);
            let (q, ip, up, _) = pb.finish(model, false);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }
        }

        AppScreen::About => {
            let model = panel_model(Vec3::new(-0.92, 0.92, 0.14), 22.0, 0.0, 1.04, 1.08);
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                model,
                &pal,
                true,
                false,
            );
            let mut pb = PanelBuilder::new(
                1,
                TEX_MAIN,
                640,
                660,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_main,
            );
            pb.button(
                [26.0, 26.0, 130.0, 44.0],
                tr(lang, "← Меню", "← Menu"),
                false,
                UiAction::Navigate(AppScreen::StartMenu),
            );
            pb.text(
                [26.0, 96.0],
                34.0,
                CanvasFont::Bold,
                "AnatomicBodyCreatorStudio",
                pal.text,
            );
            pb.text(
                [26.0, 140.0],
                17.0,
                CanvasFont::Regular,
                tr(
                    lang,
                    "Нативный 3D-движок на Rust + DirectX 12",
                    "Native Rust + DirectX 12 3D Engine",
                ),
                pal.accent,
            );

            let rows = [
                ("Backend", "DirectX 12 Native (zero wgpu)"),
                ("Shaders", "21 × HLSL SM 5.1 (D3DCompile)"),
                ("GPU", snap.adapter_name.as_str()),
                ("Assets", "ABCS v1 (Blender sculpted F/M)"),
                ("Rig", "85 deform bones + stump caps"),
                ("Pipeline", "GTAO·SSR·OIDN·TAA/SMAA·AgX·DOF"),
                ("IBL / Tex", "PMREM Cube · Sobel Normals"),
                ("Loader", "Async DX12 Atelier + Hourglass"),
            ];
            for (i, (k, v)) in rows.iter().enumerate() {
                let ry = 198.0 + (i as f32) * 52.0;
                pb.fill_rounded_rect(26.0, ry, 588.0, 42.0, 8.0, pal.btn_bg);
                pb.text([44.0, ry + 11.0], 16.0, CanvasFont::Mono, k, pal.accent);
                pb.text_r([594.0, ry + 11.0], 15.5, CanvasFont::Regular, v, pal.text);
            }
            let (q, ip, up, _) = pb.finish(model, false);
            frame.quads.push(q);
            frame.panels.push(ip);
            if let Some(up) = up {
                frame.texture_updates.push(up);
            }
        }

        AppScreen::Workspace => {
            let spread = (aspect / 1.60).clamp(0.76, 1.18);
            // Carefully sized inside fov=36° frustum at dist=2.40 (half_h=0.78m, half_w=1.25m)
            let m_left = panel_model_cam_rel(
                cam_pos,
                cam_target,
                CamPanelSpec {
                    dist: 2.40,
                    offset_xy: [-0.91 * spread, -0.05],
                    yaw_rel_deg: 16.0,
                    pitch_rel_deg: 0.0,
                    size_m: [0.58, 0.98],
                },
            );
            let m_right = panel_model_cam_rel(
                cam_pos,
                cam_target,
                CamPanelSpec {
                    dist: 2.40,
                    offset_xy: [0.92 * spread, -0.05],
                    yaw_rel_deg: -16.0,
                    pitch_rel_deg: 0.0,
                    size_m: [0.52, 0.98],
                },
            );
            let m_top = panel_model_cam_rel(
                cam_pos,
                cam_target,
                CamPanelSpec {
                    dist: 2.40,
                    offset_xy: [0.0, 0.665],
                    yaw_rel_deg: 0.0,
                    pitch_rel_deg: -5.0,
                    size_m: [1.48, 0.125],
                },
            );

            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                m_left,
                &pal,
                true,
                false,
            );
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                m_right,
                &pal,
                false,
                true,
            );
            push_panel_housing(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                m_top,
                &pal,
                false,
                false,
            );

            // --- LEFT WING: Causal Inspector L1 -> L2 -> Face -> L3 -> Physics ---
            let mut pl = PanelBuilder::new(
                1,
                TEX_LEFT,
                500,
                840,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_left,
            );
            let main_tabs = [
                (
                    WorkspaceLayerTab::L1Skeleton,
                    tr(lang, "L1 Кости", "L1 Bones"),
                ),
                (WorkspaceLayerTab::L2Muscles, tr(lang, "L2 Тело", "L2 Body")),
                (WorkspaceLayerTab::Face, tr(lang, "Лицо", "Face")),
                (
                    WorkspaceLayerTab::L3Appearance,
                    tr(lang, "L3 Образ", "L3 Look"),
                ),
                (
                    WorkspaceLayerTab::PosePhysics,
                    tr(lang, "Физика", "Physics"),
                ),
            ];
            for (i, (tab, lbl)) in main_tabs.iter().enumerate() {
                pl.button(
                    [15.0 + (i as f32) * 95.0, 14.0, 90.0, 36.0],
                    lbl,
                    snap.workspace_tab == *tab,
                    UiAction::SelectWorkspaceTab(*tab),
                );
            }

            let sub = snap.workspace_sub_tab.min(match snap.workspace_tab {
                WorkspaceLayerTab::L3Appearance => fitting::ATLAS_PAGE,
                WorkspaceLayerTab::Face => 6,
                WorkspaceLayerTab::L2Muscles => 2,
                _ => 1,
            });
            match snap.workspace_tab {
                WorkspaceLayerTab::L1Skeleton => {
                    pl.button(
                        [16.0, 62.0, 218.0, 30.0],
                        tr(lang, "Торс / Пропорции", "Torso / Ratios"),
                        sub == 0,
                        UiAction::SelectSubTab(0),
                    );
                    pl.button(
                        [246.0, 62.0, 218.0, 30.0],
                        tr(lang, "Голова / Конечн.", "Head / Limbs"),
                        sub == 1,
                        UiAction::SelectSubTab(1),
                    );

                    if sub == 0 {
                        let y0 = 104.0;
                        let st = 52.0;
                        pl.slider(
                            [22.0, y0, 436.0],
                            tr(lang, "Рост (Δ)", "Height (Δ)"),
                            snap.height_delta,
                            [-0.18, 0.22],
                            format!("{:.0} см", snap.height_m * 100.0),
                            SliderId::HeightDelta,
                        );
                        pl.slider(
                            [22.0, y0 + st, 436.0],
                            tr(lang, "Ширина плеч", "Shoulder Width"),
                            snap.shoulder_width,
                            [-0.5, 0.5],
                            format!("{:+.2}", snap.shoulder_width),
                            SliderId::ShoulderWidth,
                        );
                        pl.slider(
                            [22.0, y0 + st * 2.0, 436.0],
                            tr(lang, "Грудная клетка", "Ribcage Width"),
                            snap.ribcage_width,
                            [-0.30, 0.40],
                            format!("{:+.2}", snap.ribcage_width),
                            SliderId::RibcageWidth,
                        );
                        pl.slider(
                            [22.0, y0 + st * 3.0, 436.0],
                            tr(lang, "Ширина талии (кость)", "Waist Bone Width"),
                            snap.waist_width,
                            [-0.35, 0.40],
                            format!("{:+.2}", snap.waist_width),
                            SliderId::WaistWidth,
                        );
                        pl.slider(
                            [22.0, y0 + st * 4.0, 436.0],
                            tr(lang, "Ширина таза", "Pelvis Width"),
                            snap.pelvis_width,
                            [-0.35, 0.45],
                            format!("{:+.2}", snap.pelvis_width),
                            SliderId::PelvisWidth,
                        );
                        pl.slider(
                            [22.0, y0 + st * 5.0, 436.0],
                            tr(lang, "Длина торса", "Torso Length"),
                            snap.torso_length,
                            [-0.5, 0.5],
                            format!("{:+.2}", snap.torso_length),
                            SliderId::TorsoLength,
                        );
                        pl.slider(
                            [22.0, y0 + st * 6.0, 436.0],
                            tr(lang, "Длина рук", "Arm Length"),
                            snap.arm_length,
                            [-0.5, 0.35],
                            format!("{:+.2}", snap.arm_length),
                            SliderId::ArmLength,
                        );
                        pl.slider(
                            [22.0, y0 + st * 7.0, 436.0],
                            tr(lang, "Длина ног", "Leg Length"),
                            snap.leg_length,
                            [-0.5, 0.5],
                            format!("{:+.2}", snap.leg_length),
                            SliderId::LegLength,
                        );

                        pl.text(
                            [22.0, 526.0],
                            13.5,
                            CanvasFont::Bold,
                            tr(
                                lang,
                                "Конечности (Full / Stump / Off)",
                                "Limbs (Full / Stump / Off)",
                            ),
                            pal.muted,
                        );
                        let labels = [
                            tr(lang, "Л.Рука", "L.Arm"),
                            tr(lang, "П.Рука", "R.Arm"),
                            tr(lang, "Л.Нога", "L.Leg"),
                            tr(lang, "П.Нога", "R.Leg"),
                        ];
                        for (slot, lbl) in labels.iter().enumerate() {
                            let ry = 550.0 + (slot as f32) * 39.0;
                            pl.text([22.0, ry + 7.0], 13.5, CanvasFont::Regular, lbl, pal.text);
                            for (si, (st_v, sl)) in [
                                (LimbState::Full, "Full"),
                                (LimbState::Stump, "Stump"),
                                (LimbState::Absent, "Off"),
                            ]
                            .iter()
                            .enumerate()
                            {
                                pl.button(
                                    [114.0 + (si as f32) * 116.0, ry, 108.0, 32.0],
                                    sl,
                                    snap.limb_presence[slot] == *st_v,
                                    UiAction::SetLimb(slot, *st_v),
                                );
                            }
                        }
                    } else {
                        let y0 = 102.0;
                        let st = 49.0;
                        pl.slider(
                            [22.0, y0, 436.0],
                            tr(lang, "Длина шеи", "Neck Length"),
                            snap.neck_length,
                            [-0.25, 0.35],
                            format!("{:+.2}", snap.neck_length),
                            SliderId::NeckLength,
                        );
                        pl.slider(
                            [22.0, y0 + st, 436.0],
                            tr(lang, "Пропорция предплечья", "Forearm Ratio"),
                            snap.forearm_ratio,
                            [-0.25, 0.25],
                            format!("{:+.2}", snap.forearm_ratio),
                            SliderId::ForearmRatio,
                        );
                        pl.slider(
                            [22.0, y0 + st * 2.0, 436.0],
                            tr(lang, "Размер кисти", "Hand Size"),
                            snap.hand_size,
                            [-0.5, 0.35],
                            format!("{:+.2}", snap.hand_size),
                            SliderId::HandSize,
                        );
                        pl.slider(
                            [22.0, y0 + st * 3.0, 436.0],
                            tr(lang, "Бедро / голень", "Thigh / Shin Ratio"),
                            snap.thigh_shin_ratio,
                            [-0.25, 0.25],
                            format!("{:+.2}", snap.thigh_shin_ratio),
                            SliderId::ThighShinRatio,
                        );
                        pl.slider(
                            [22.0, y0 + st * 4.0, 436.0],
                            tr(lang, "Размер стопы", "Foot Size"),
                            snap.foot_size,
                            [-0.45, 0.45],
                            format!("{:+.2}", snap.foot_size),
                            SliderId::FootSize,
                        );
                        pl.slider(
                            [22.0, y0 + st * 5.0, 436.0],
                            tr(lang, "Размер головы", "Head Size"),
                            snap.head_size,
                            [-0.5, 1.0],
                            format!("{:+.2}", snap.head_size),
                            SliderId::HeadSize,
                        );
                        pl.slider(
                            [22.0, y0 + st * 6.0, 436.0],
                            tr(lang, "Ширина головы", "Head Width"),
                            snap.head_width,
                            [-0.30, 0.40],
                            format!("{:+.2}", snap.head_width),
                            SliderId::HeadWidth,
                        );
                        pl.slider(
                            [22.0, y0 + st * 7.0, 436.0],
                            tr(lang, "Вытянутость головы", "Head Elongation"),
                            snap.head_elongation,
                            [-0.25, 0.25],
                            format!("{:+.2}", snap.head_elongation),
                            SliderId::HeadElongation,
                        );
                        pl.slider(
                            [22.0, y0 + st * 8.0, 436.0],
                            tr(lang, "Ширина челюсти", "Jaw Width"),
                            snap.jaw_width,
                            [-0.35, 0.45],
                            format!("{:+.2}", snap.jaw_width),
                            SliderId::JawWidth,
                        );
                        pl.slider(
                            [22.0, y0 + st * 9.0, 436.0],
                            tr(lang, "Длина подбородка", "Chin Length"),
                            snap.chin_length,
                            [-0.25, 0.30],
                            format!("{:+.2}", snap.chin_length),
                            SliderId::ChinLength,
                        );
                        pl.slider(
                            [22.0, y0 + st * 10.0, 436.0],
                            tr(lang, "Прогиб спины (°)", "Spine Arch (°)"),
                            snap.spine_arch_deg,
                            [-15.0, 25.0],
                            format!("{:+.0}°", snap.spine_arch_deg),
                            SliderId::SpineArch,
                        );
                        pl.slider(
                            [22.0, y0 + st * 11.0, 436.0],
                            tr(lang, "Наклон таза (°)", "Hip Tilt (°)"),
                            snap.hip_tilt_deg,
                            [-18.0, 18.0],
                            format!("{:+.0}°", snap.hip_tilt_deg),
                            SliderId::HipTilt,
                        );
                    }
                }
                WorkspaceLayerTab::L2Muscles => {
                    for (i, (id, label)) in [
                        (0, tr(lang, "Грудь", "Bust")),
                        (2, tr(lang, "Ягодицы", "Glutes")),
                        (1, tr(lang, "Мышцы / жир", "Muscles / fat")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        pl.button(
                            [16.0 + i as f32 * 158.0, 62.0, 152.0, 34.0],
                            label,
                            sub == id,
                            UiAction::SelectSubTab(id),
                        );
                    }
                    if sub != 1 {
                        sculpt::body(&mut pl, snap, sub == 2);
                    } else {
                        let y0 = 102.0;
                        let st = 49.0;
                        pl.slider(
                            [22.0, y0, 436.0],
                            tr(lang, "Общая мышечная масса", "Global Muscle"),
                            snap.muscle_mass,
                            [-0.50, 1.00],
                            format!("{:+.2}", snap.muscle_mass),
                            SliderId::MuscleMass,
                        );
                        pl.slider(
                            [22.0, y0 + st, 436.0],
                            tr(lang, "Грудные мышцы", "Chest Muscle"),
                            snap.chest_muscle,
                            [-0.40, 1.00],
                            format!("{:+.2}", snap.chest_muscle),
                            SliderId::ChestMuscle,
                        );
                        pl.slider(
                            [22.0, y0 + st * 2.0, 436.0],
                            tr(lang, "Мышцы рук / плеч", "Arm Muscle"),
                            snap.arm_muscle,
                            [-0.40, 1.00],
                            format!("{:+.2}", snap.arm_muscle),
                            SliderId::ArmMuscle,
                        );
                        pl.slider(
                            [22.0, y0 + st * 3.0, 436.0],
                            tr(lang, "Пресс / кор", "Core Muscle"),
                            snap.core_muscle,
                            [-0.40, 1.00],
                            format!("{:+.2}", snap.core_muscle),
                            SliderId::CoreMuscle,
                        );
                        pl.slider(
                            [22.0, y0 + st * 4.0, 436.0],
                            tr(lang, "Мышцы спины", "Back Muscle"),
                            snap.back_muscle,
                            [-0.40, 1.00],
                            format!("{:+.2}", snap.back_muscle),
                            SliderId::BackMuscle,
                        );
                        pl.slider(
                            [22.0, y0 + st * 5.0, 436.0],
                            tr(lang, "Мышцы ног", "Leg Muscle"),
                            snap.leg_muscle,
                            [-0.40, 1.00],
                            format!("{:+.2}", snap.leg_muscle),
                            SliderId::LegMuscle,
                        );
                        pl.slider(
                            [22.0, y0 + st * 6.0, 436.0],
                            tr(lang, "Ягодичные мышцы", "Glute Muscle"),
                            snap.glute_muscle,
                            [-0.40, 1.00],
                            format!("{:+.2}", snap.glute_muscle),
                            SliderId::GluteMuscle,
                        );
                        pl.slider(
                            [22.0, y0 + st * 7.0, 436.0],
                            tr(lang, "Подкожный жир", "Body Fat"),
                            snap.body_fat,
                            [0.0, 1.00],
                            format!("{:.2}", snap.body_fat),
                            SliderId::BodyFat,
                        );
                        pl.slider(
                            [22.0, y0 + st * 8.0, 436.0],
                            tr(lang, "Объём живота", "Belly Size"),
                            snap.belly_size,
                            [-0.20, 1.40],
                            format!("{:+.2}", snap.belly_size),
                            SliderId::BellySize,
                        );
                        pl.slider(
                            [22.0, y0 + st * 9.0, 436.0],
                            tr(lang, "Жир на талии / боках", "Waist Fat"),
                            snap.waist_fat,
                            [-0.35, 1.00],
                            format!("{:+.2}", snap.waist_fat),
                            SliderId::WaistFat,
                        );
                        pl.slider(
                            [22.0, y0 + st * 10.0, 436.0],
                            tr(lang, "Жир на бёдрах", "Thigh Fat"),
                            snap.thigh_fat,
                            [-0.30, 1.00],
                            format!("{:+.2}", snap.thigh_fat),
                            SliderId::ThighFat,
                        );
                        pl.slider(
                            [22.0, y0 + st * 11.0, 436.0],
                            tr(lang, "Жир на руках", "Arm Fat"),
                            snap.arm_fat,
                            [-0.25, 0.80],
                            format!("{:+.2}", snap.arm_fat),
                            SliderId::ArmFat,
                        );
                        pl.slider(
                            [22.0, y0 + st * 12.0, 436.0],
                            tr(lang, "Проверка сгиба локтя", "Elbow flexion test"),
                            snap.elbow_flex_deg,
                            [0.0, 140.0],
                            format!("{:.0}°", snap.elbow_flex_deg),
                            SliderId::ElbowFlex,
                        );
                    }
                }
                WorkspaceLayerTab::Face => {
                    let face_subs = [
                        tr(lang, "Овал / Череп", "Cranium / Oval"),
                        tr(lang, "Нос", "Nose"),
                        tr(lang, "Глаза", "Eyes"),
                        tr(lang, "Губы / Уши", "Lips / Ears"),
                        tr(lang, "Веснушки", "Freckles"),
                        tr(lang, "Брови / Прес.", "Brows / Presets"),
                        tr(lang, "Стилизация", "Stylize"),
                    ];
                    for (i, lbl) in face_subs.iter().enumerate() {
                        let (col, y, step) = if i < 3 {
                            (i, 58., 158.)
                        } else {
                            (i - 3, 88., 118.)
                        };
                        pl.button(
                            [16.0 + col as f32 * step, y, step - 6., 26.],
                            lbl,
                            sub == i as u8,
                            UiAction::SelectSubTab(i as u8),
                        );
                    }
                    // Quick Face Camera & Reset bar
                    pl.button(
                        [16.0, 120.0, 110.0, 28.0],
                        tr(lang, "Фронт", "Front"),
                        false,
                        UiAction::FocusFaceCamera(0),
                    );
                    pl.button(
                        [134.0, 120.0, 110.0, 28.0],
                        "3/4",
                        false,
                        UiAction::FocusFaceCamera(1),
                    );
                    pl.button(
                        [252.0, 120.0, 110.0, 28.0],
                        tr(lang, "Профиль", "Profile"),
                        false,
                        UiAction::FocusFaceCamera(2),
                    );
                    pl.button(
                        [370.0, 120.0, 114.0, 28.0],
                        tr(lang, "Сброс лица", "Reset Face"),
                        false,
                        UiAction::ResetFace,
                    );

                    if sub != 6 {
                        sculpt::region_buttons(&mut pl, snap);
                    }
                    let fa = &snap.face;
                    let fd = &snap.face_detail;
                    match sub {
                        0 => {
                            let y0 = 160.0;
                            let st = 46.0;
                            let items: [(&str, f32, [f32; 2], SliderId); 12] = [
                                (
                                    tr(lang, "Ширина черепа", "Head Width"),
                                    snap.head_width,
                                    [-0.30, 0.40],
                                    SliderId::HeadWidth,
                                ),
                                (
                                    tr(lang, "Вытянутость лица", "Head Elongation"),
                                    snap.head_elongation,
                                    [-0.25, 0.25],
                                    SliderId::HeadElongation,
                                ),
                                (
                                    tr(lang, "Высота лба", "Forehead Height"),
                                    fa.forehead_height,
                                    [-1.0, 1.0],
                                    SliderId::ForeheadHeight,
                                ),
                                (
                                    tr(lang, "Надбровная дуга", "Brow Ridge"),
                                    fa.brow_ridge,
                                    [-1.0, 1.0],
                                    SliderId::BrowRidge,
                                ),
                                (
                                    tr(lang, "Выступ скул", "Cheekbone Prominence"),
                                    fa.cheekbone_prominence,
                                    [-1.0, 1.0],
                                    SliderId::CheekboneProminence,
                                ),
                                (
                                    tr(lang, "Высота скул", "Cheekbone Height"),
                                    fa.cheekbone_height,
                                    [-1.0, 1.0],
                                    SliderId::CheekboneHeight,
                                ),
                                (
                                    tr(lang, "Полнота / впалость щёк", "Cheek Fullness"),
                                    fa.cheek_fullness,
                                    [-1.0, 1.0],
                                    SliderId::CheekFullness,
                                ),
                                (
                                    tr(lang, "Ширина челюсти", "Jaw Width"),
                                    snap.jaw_width,
                                    [-0.35, 0.45],
                                    SliderId::JawWidth,
                                ),
                                (
                                    tr(lang, "Угол челюсти (V-line)", "Jaw Angle"),
                                    fa.jaw_angle,
                                    [-1.0, 1.0],
                                    SliderId::JawAngle,
                                ),
                                (
                                    tr(lang, "Длина подбородка", "Chin Length"),
                                    snap.chin_length,
                                    [-0.25, 0.30],
                                    SliderId::ChinLength,
                                ),
                                (
                                    tr(lang, "Ширина подбородка", "Chin Width"),
                                    fa.chin_width,
                                    [-1.0, 1.0],
                                    SliderId::ChinWidth,
                                ),
                                (
                                    tr(lang, "Выступ подбородка", "Chin Projection"),
                                    fa.chin_projection,
                                    [-1.0, 1.0],
                                    SliderId::ChinProjection,
                                ),
                            ];
                            for (i, (lbl, val, rng, sid)) in items.iter().enumerate() {
                                pl.slider_compact(
                                    [22.0, y0 + (i as f32) * st, 456.0],
                                    lbl,
                                    *val,
                                    *rng,
                                    format!("{:+.2}", val),
                                    *sid,
                                );
                            }
                        }
                        1 => {
                            let y0 = 160.0;
                            let st = 46.0;
                            let items: [(&str, f32, [f32; 2], SliderId); 12] = [
                                (
                                    tr(lang, "Длина носа", "Nose Length"),
                                    fa.nose_length,
                                    [-1.0, 1.0],
                                    SliderId::NoseLength,
                                ),
                                (
                                    tr(lang, "Выступ носа", "Nose Projection"),
                                    fa.nose_projection,
                                    [-0.6, 1.5],
                                    SliderId::NoseProjection,
                                ),
                                (
                                    tr(lang, "Высота переносицы", "Bridge Height"),
                                    fa.nose_bridge_height,
                                    [-1.0, 1.0],
                                    SliderId::NoseBridgeHeight,
                                ),
                                (
                                    tr(lang, "Ширина переносицы", "Bridge Width"),
                                    fa.nose_bridge_width,
                                    [-1.0, 1.0],
                                    SliderId::NoseBridgeWidth,
                                ),
                                (
                                    tr(lang, "Горбинка / прогиб", "Bridge Curve"),
                                    fa.nose_bridge_curve,
                                    [-1.0, 1.0],
                                    SliderId::NoseBridgeCurve,
                                ),
                                (
                                    tr(lang, "Размер кончика", "Tip Size"),
                                    fa.nose_tip_size,
                                    [-1.0, 1.0],
                                    SliderId::NoseTipSize,
                                ),
                                (
                                    tr(lang, "Курносость (вздёрн.)", "Tip Upturn"),
                                    fa.nose_tip_upturn,
                                    [-1.0, 1.0],
                                    SliderId::NoseTipUpturn,
                                ),
                                (
                                    tr(lang, "Ширина крыльев носа", "Alar Width"),
                                    fa.nose_width,
                                    [-1.0, 1.0],
                                    SliderId::NoseWidth,
                                ),
                                (
                                    tr(lang, "Раскрытие ноздрей", "Nostril Flare"),
                                    fa.nostril_flare,
                                    [-1.0, 1.0],
                                    SliderId::NostrilFlare,
                                ),
                                (
                                    tr(lang, "Высота ноздрей", "Nostril Height"),
                                    fa.nostril_height,
                                    [-1.0, 1.0],
                                    SliderId::NostrilHeight,
                                ),
                                (
                                    tr(lang, "Асимметрия носа", "Nose Asymmetry"),
                                    fa.nose_asymmetry,
                                    [-1.0, 1.0],
                                    SliderId::NoseAsymmetry,
                                ),
                                (
                                    tr(lang, "Чёткость / тень носа", "Nose Definition"),
                                    fd.nose_definition,
                                    [0.0, 1.0],
                                    SliderId::NoseDefinition,
                                ),
                            ];
                            for (i, (lbl, val, rng, sid)) in items.iter().enumerate() {
                                let fmt = if *sid == SliderId::NoseDefinition {
                                    format!("{:.0}%", val * 100.0)
                                } else {
                                    format!("{:+.2}", val)
                                };
                                pl.slider_compact(
                                    [22.0, y0 + (i as f32) * st, 456.0],
                                    lbl,
                                    *val,
                                    *rng,
                                    fmt,
                                    *sid,
                                );
                            }
                        }
                        2 => {
                            let y0 = 160.0;
                            let st = 46.0;
                            let items: [(&str, f32, [f32; 2], SliderId); 12] = [
                                (
                                    tr(lang, "Размер глаз", "Eye Size"),
                                    fa.eye_size,
                                    [-0.6, 0.8],
                                    SliderId::EyeSize,
                                ),
                                (
                                    tr(lang, "Расстояние глаз", "Eye Spacing"),
                                    fa.eye_spacing,
                                    [-1.0, 1.0],
                                    SliderId::EyeSpacing,
                                ),
                                (
                                    tr(lang, "Высота глаз", "Eye Height"),
                                    fa.eye_height,
                                    [-1.0, 1.0],
                                    SliderId::EyeHeight,
                                ),
                                (
                                    tr(lang, "Глубина посадки", "Eye Depth"),
                                    fa.eye_depth,
                                    [-1.0, 1.0],
                                    SliderId::EyeDepth,
                                ),
                                (
                                    tr(lang, "Разрез / наклон", "Canthal Tilt"),
                                    fa.eye_slant,
                                    [-1.0, 1.0],
                                    SliderId::EyeSlant,
                                ),
                                (
                                    tr(lang, "Открытость века", "Eye Openness"),
                                    fa.eye_openness,
                                    [-0.6, 0.8],
                                    SliderId::EyeOpenness,
                                ),
                                (
                                    tr(lang, "Складка верх. века", "Eyelid Hood"),
                                    fa.eyelid_hood,
                                    [-0.5, 1.0],
                                    SliderId::EyelidHood,
                                ),
                                (
                                    tr(lang, "Размер радужки", "Iris Size"),
                                    fa.iris_size,
                                    [-0.5, 0.6],
                                    SliderId::IrisSize,
                                ),
                                (
                                    tr(lang, "Размер зрачка", "Pupil Size"),
                                    fa.pupil_size,
                                    [-0.5, 0.7],
                                    SliderId::PupilSize,
                                ),
                                (
                                    tr(lang, "Оттенок радужки (L)", "Iris Hue (L)"),
                                    snap.eye_hue_deg,
                                    [0.0, 360.0],
                                    SliderId::EyeHue,
                                ),
                                (
                                    tr(lang, "Гетерохромия (ΔR)", "Heterochromia (ΔR)"),
                                    fd.eye_heterochromia_deg,
                                    [-180.0, 180.0],
                                    SliderId::EyeHeterochromia,
                                ),
                                (
                                    tr(lang, "Насыщенность глаз", "Eye Saturation"),
                                    fd.eye_saturation,
                                    [0.2, 1.6],
                                    SliderId::EyeSaturation,
                                ),
                            ];
                            for (i, (lbl, val, rng, sid)) in items.iter().enumerate() {
                                let fmt = match sid {
                                    SliderId::EyeHue => format!("{:.0}°", val),
                                    SliderId::EyeHeterochromia => format!("{:+.0}°", val),
                                    _ => format!("{:+.2}", val),
                                };
                                pl.slider_compact(
                                    [22.0, y0 + (i as f32) * st, 456.0],
                                    lbl,
                                    *val,
                                    *rng,
                                    fmt,
                                    *sid,
                                );
                            }
                        }
                        3 => {
                            let y0 = 160.0;
                            let st = 46.0;
                            let items: [(&str, f32, [f32; 2], SliderId); 12] = [
                                (
                                    tr(lang, "Ширина рта", "Mouth Width"),
                                    fa.mouth_width,
                                    [-1.0, 1.0],
                                    SliderId::MouthWidth,
                                ),
                                (
                                    tr(lang, "Высота рта", "Mouth Height"),
                                    fa.mouth_height,
                                    [-1.0, 1.0],
                                    SliderId::MouthHeight,
                                ),
                                (
                                    tr(lang, "Выступ рта", "Mouth Protrusion"),
                                    fa.mouth_protrusion,
                                    [-1.0, 1.0],
                                    SliderId::MouthProtrusion,
                                ),
                                (
                                    tr(lang, "Верхняя губа", "Upper Lip Fullness"),
                                    fa.upper_lip_fullness,
                                    [-0.8, 1.2],
                                    SliderId::UpperLipFullness,
                                ),
                                (
                                    tr(lang, "Нижняя губа", "Lower Lip Fullness"),
                                    fa.lower_lip_fullness,
                                    [-0.8, 1.2],
                                    SliderId::LowerLipFullness,
                                ),
                                (
                                    tr(lang, "Лук Купидона / фильтрум", "Cupid's Bow"),
                                    fa.lip_cupids_bow,
                                    [-0.5, 1.0],
                                    SliderId::LipCupidsBow,
                                ),
                                (
                                    tr(lang, "Уголки губ", "Mouth Corners"),
                                    fa.mouth_corners,
                                    [-1.0, 1.0],
                                    SliderId::MouthCorners,
                                ),
                                (
                                    tr(lang, "Яркость тона губ", "Lip Tint Strength"),
                                    fd.lip_tint_strength,
                                    [0.0, 1.0],
                                    SliderId::LipTintStrength,
                                ),
                                (
                                    tr(lang, "Глянец губ", "Lip Gloss"),
                                    fd.lip_gloss,
                                    [0.0, 1.0],
                                    SliderId::LipGloss,
                                ),
                                (
                                    tr(lang, "Размер ушей", "Ear Size"),
                                    fa.ear_size,
                                    [-0.6, 0.8],
                                    SliderId::EarSize,
                                ),
                                (
                                    tr(lang, "Оттопыренность ушей", "Ear Flare"),
                                    fa.ear_flare,
                                    [-0.6, 1.0],
                                    SliderId::EarFlare,
                                ),
                                (
                                    tr(lang, "Острота ушей (Эльф)", "Elf Pointed Ears"),
                                    fa.ear_pointed,
                                    [0.0, 1.2],
                                    SliderId::EarPointed,
                                ),
                            ];
                            for (i, (lbl, val, rng, sid)) in items.iter().enumerate() {
                                let fmt = match sid {
                                    SliderId::LipTintStrength | SliderId::LipGloss => {
                                        format!("{:.0}%", val * 100.0)
                                    }
                                    _ => format!("{:+.2}", val),
                                };
                                pl.slider_compact(
                                    [22.0, y0 + (i as f32) * st, 456.0],
                                    lbl,
                                    *val,
                                    *rng,
                                    fmt,
                                    *sid,
                                );
                            }
                        }
                        4 => {
                            pl.text(
                                [22.0, 155.0],
                                12.5,
                                CanvasFont::Bold,
                                tr(lang, "Паттерн веснушек", "Freckle Pattern"),
                                pal.muted,
                            );
                            for (i, pat) in FrecklePattern::ALL.iter().enumerate() {
                                pl.button(
                                    [18.0 + (i as f32) * 117.0, 174.0, 111.0, 28.0],
                                    pat.label(lang),
                                    fd.freckle_pattern == *pat,
                                    UiAction::SetFrecklePattern(*pat),
                                );
                            }
                            pl.text(
                                [22.0, 208.0],
                                12.5,
                                CanvasFont::Bold,
                                tr(lang, "Родинки / мушки", "Beauty Marks / Moles"),
                                pal.muted,
                            );
                            for (i, mp) in MolePreset::ALL.iter().enumerate() {
                                pl.button(
                                    [18.0 + (i as f32) * 94.0, 227.0, 88.0, 28.0],
                                    mp.label(lang),
                                    fd.mole_preset == *mp,
                                    UiAction::SetMolePreset(*mp),
                                );
                            }
                            let y0 = 264.0;
                            let st = 37.5;
                            let items: [(&str, f32, [f32; 2], SliderId); 12] = [
                                (
                                    tr(lang, "Плотность веснушек", "Freckle Density"),
                                    fd.freckle_density,
                                    [0.0, 1.0],
                                    SliderId::FreckleDensity,
                                ),
                                (
                                    tr(lang, "Яркость веснушек", "Freckle Intensity"),
                                    fd.freckle_intensity,
                                    [0.0, 1.0],
                                    SliderId::FreckleIntensity,
                                ),
                                (
                                    tr(lang, "Размер веснушек", "Freckle Size"),
                                    fd.freckle_size,
                                    [0.3, 2.0],
                                    SliderId::FreckleSize,
                                ),
                                (
                                    tr(lang, "Разброс узора", "Freckle Spread"),
                                    fd.freckle_spread,
                                    [0.0, 1.0],
                                    SliderId::FreckleSpread,
                                ),
                                (
                                    tr(lang, "Теплота оттенка", "Freckle Warmth"),
                                    fd.freckle_warmth,
                                    [0.0, 1.0],
                                    SliderId::FreckleWarmth,
                                ),
                                (
                                    tr(lang, "Узор (Seed)", "Freckle Seed"),
                                    fd.freckle_seed,
                                    [0.0, 99.0],
                                    SliderId::FreckleSeed,
                                ),
                                (
                                    tr(lang, "Яркость родинок", "Mole Intensity"),
                                    fd.mole_intensity,
                                    [0.0, 1.0],
                                    SliderId::MoleIntensity,
                                ),
                                (
                                    tr(lang, "Румянец щёк", "Cheek Blush"),
                                    fd.blush_intensity,
                                    [0.0, 1.0],
                                    SliderId::BlushIntensity,
                                ),
                                (
                                    tr(lang, "Румянец носа", "Nose Blush"),
                                    fd.nose_blush,
                                    [0.0, 1.0],
                                    SliderId::NoseBlush,
                                ),
                                (
                                    tr(lang, "Тени под глазами", "Under-Eye Shade"),
                                    fd.under_eye_shade,
                                    [0.0, 1.0],
                                    SliderId::UnderEyeShade,
                                ),
                                (
                                    tr(lang, "Поры кожи лица", "Face Pores"),
                                    fd.face_pore_detail,
                                    [0.0, 1.0],
                                    SliderId::FacePoreDetail,
                                ),
                                (
                                    tr(lang, "Рельеф лица (Anime↔Real)", "Face Shading Depth"),
                                    fd.face_realism_shading,
                                    [0.0, 1.0],
                                    SliderId::FaceRealismShading,
                                ),
                            ];
                            for (i, (lbl, val, rng, sid)) in items.iter().enumerate() {
                                let fmt = match sid {
                                    SliderId::FreckleSeed => format!("#{:.0}", val),
                                    SliderId::FreckleSize => format!("{:.2}×", val),
                                    _ => format!("{:.0}%", val * 100.0),
                                };
                                pl.slider_compact(
                                    [22.0, y0 + (i as f32) * st, 456.0],
                                    lbl,
                                    *val,
                                    *rng,
                                    fmt,
                                    *sid,
                                );
                            }
                        }
                        6 => sculpt::portrait(&mut pl, snap),
                        _ => {
                            let y0 = 160.0;
                            let st = 46.0;
                            let items: [(&str, f32, [f32; 2], SliderId); 6] = [
                                (
                                    tr(lang, "Высота бровей", "Brow Height"),
                                    fa.brow_height,
                                    [-1.0, 1.0],
                                    SliderId::BrowHeight,
                                ),
                                (
                                    tr(lang, "Изгиб / арка", "Brow Arch"),
                                    fa.brow_arch,
                                    [-1.0, 1.0],
                                    SliderId::BrowArch,
                                ),
                                (
                                    tr(lang, "Наклон бровей", "Brow Tilt"),
                                    fa.brow_tilt,
                                    [-1.0, 1.0],
                                    SliderId::BrowTilt,
                                ),
                                (
                                    tr(lang, "Толщина бровей", "Brow Thickness"),
                                    fa.brow_thickness,
                                    [-0.6, 1.2],
                                    SliderId::BrowThickness,
                                ),
                                (
                                    tr(lang, "Сближение бровей", "Brow Spacing"),
                                    fa.brow_spacing,
                                    [-1.0, 1.0],
                                    SliderId::BrowSpacing,
                                ),
                                (
                                    tr(lang, "Длина бровей", "Brow Length"),
                                    fa.brow_length,
                                    [-0.6, 0.6],
                                    SliderId::BrowLength,
                                ),
                            ];
                            for (i, (lbl, val, rng, sid)) in items.iter().enumerate() {
                                pl.slider_compact(
                                    [22.0, y0 + (i as f32) * st, 456.0],
                                    lbl,
                                    *val,
                                    *rng,
                                    format!("{:+.2}", val),
                                    *sid,
                                );
                            }
                            pl.text(
                                [22.0, 472.0],
                                13.0,
                                CanvasFont::Bold,
                                tr(lang, "Цвет бровей", "Brow Color"),
                                pal.muted,
                            );
                            pl.text(
                                [258.0, 472.0],
                                13.0,
                                CanvasFont::Bold,
                                tr(lang, "Оттенок губ", "Lip Color"),
                                pal.muted,
                            );
                            for (i, c) in BROW_SWATCHES.iter().enumerate() {
                                pl.swatch(
                                    22.0 + (i as f32) * 44.0,
                                    496.0,
                                    38.0,
                                    *c,
                                    snap.brow_color_preset == i as u8,
                                    UiAction::SetBrowColorPreset(i as u8),
                                );
                            }
                            for (i, c) in LIP_SWATCHES.iter().enumerate() {
                                pl.swatch(
                                    258.0 + (i as f32) * 44.0,
                                    496.0,
                                    38.0,
                                    *c,
                                    snap.lip_color_preset == i as u8,
                                    UiAction::SetLipColorPreset(i as u8),
                                );
                            }
                            pl.text(
                                [22.0, 558.0],
                                14.0,
                                CanvasFont::Bold,
                                tr(
                                    lang,
                                    "Архетипы лица (6 пресетов)",
                                    "Face Archetypes (6 presets)",
                                ),
                                pal.accent,
                            );
                            for (i, preset) in FaceArchetypePreset::ALL.iter().enumerate() {
                                let ci = (i % 3) as f32;
                                let ri = (i / 3) as f32;
                                pl.button(
                                    [18.0 + ci * 156.0, 578.0 + ri * 46.0, 148.0, 40.0],
                                    preset.label(lang),
                                    false,
                                    UiAction::SetFacePreset(*preset),
                                );
                            }
                            pl.button(
                                [18.0, 673.0, 226.0, 40.0],
                                tr(lang, "Всё лицо Миры", "Full Mira face"),
                                false,
                                UiAction::MiraFace,
                            );
                            pl.button(
                                [254., 673., 224., 40.],
                                tr(lang, "Лицо Астры", "Astra face"),
                                false,
                                UiAction::AstraFace,
                            );
                        }
                    }
                }
                WorkspaceLayerTab::L3Appearance => {
                    atelier::navigation(&mut pl, snap, sub);
                    if sub >= 2 {
                        atelier::draw(&mut pl, snap, sub);
                    } else if sub == 0 {
                        pl.text(
                            [22.0, 122.0],
                            14.0,
                            CanvasFont::Bold,
                            tr(lang, "Шаблоны эмоций (8 базовых)", "Basic Emotion Presets"),
                            pal.accent,
                        );
                        for (i, preset) in FacialExpressionPreset::ALL.iter().enumerate() {
                            let col_i = i % 4;
                            let row_i = i / 4;
                            pl.button(
                                [
                                    18.0 + (col_i as f32) * 112.0,
                                    143.0 + (row_i as f32) * 44.0,
                                    104.0,
                                    38.0,
                                ],
                                preset.label(lang),
                                snap.expression_preset == *preset,
                                UiAction::SetExpression(*preset),
                            );
                        }
                        let y0 = 236.0;
                        let st = 54.0;
                        let strength = tr(lang, "Сила эмоции", "Expression Strength");
                        let place = [22.0, y0, 436.0];
                        if snap.expression_preset == FacialExpressionPreset::Neutral {
                            let why = tr(lang, "выберите эмоцию", "choose an emotion");
                            pl.slider_off(place, strength, why);
                        } else {
                            pl.slider(
                                place,
                                strength,
                                snap.expression_intensity,
                                [0.0, 1.0],
                                format!("{:.0}%", snap.expression_intensity * 100.0),
                                SliderId::ExprIntensity,
                            );
                        }
                        pl.slider(
                            [22.0, y0 + st, 436.0],
                            tr(lang, "Моргание (веки)", "Blink"),
                            snap.blink_weight,
                            [0.0, 1.0],
                            format!("{:.0}%", snap.blink_weight * 100.0),
                            SliderId::BlinkWeight,
                        );
                        pl.slider(
                            [22.0, y0 + st * 2.0, 436.0],
                            tr(lang, "Открытие рта / челюсти", "Jaw Open"),
                            snap.jaw_open,
                            [0.0, 1.0],
                            format!("{:.0}%", snap.jaw_open * 100.0),
                            SliderId::JawOpen,
                        );
                        pl.slider(
                            [22.0, y0 + st * 3.0, 436.0],
                            tr(lang, "Взгляд влево/вправо (°)", "Eye Gaze Yaw (°)"),
                            snap.eye_yaw_deg,
                            [-22.0, 22.0],
                            format!("{:+.0}°", snap.eye_yaw_deg),
                            SliderId::EyeYaw,
                        );
                        pl.slider(
                            [22.0, y0 + st * 4.0, 436.0],
                            tr(lang, "Взгляд вверх/вниз (°)", "Eye Gaze Pitch (°)"),
                            snap.eye_pitch_deg,
                            [-15.0, 15.0],
                            format!("{:+.0}°", snap.eye_pitch_deg),
                            SliderId::EyePitch,
                        );
                        pl.slider(
                            [22.0, y0 + st * 5.0, 436.0],
                            tr(lang, "Поворот головы (°)", "Head Yaw (°)"),
                            snap.head_yaw_deg,
                            [-35.0, 35.0],
                            format!("{:+.0}°", snap.head_yaw_deg),
                            SliderId::HeadYaw,
                        );
                        pl.slider(
                            [22.0, y0 + st * 6.0, 436.0],
                            tr(lang, "Наклон головы (°)", "Head Pitch (°)"),
                            snap.head_pitch_deg,
                            [-22.0, 22.0],
                            format!("{:+.0}°", snap.head_pitch_deg),
                            SliderId::HeadPitch,
                        );
                        pl.button(
                            [22.0, 632.0, 436.0, 44.0],
                            tr(lang, "Камера: Лицо (Портрет DOF)", "Camera: Face Portrait"),
                            false,
                            UiAction::SelectCameraPreset(CameraPresetId::Face),
                        );
                        pl.text(
                            [22.0, 686.0],
                            12.5,
                            CanvasFont::Regular,
                            tr(
                                lang,
                                "Синхронизирует брови, веки, губы, челюсть и румянец.",
                                "Drives brows, lids, lips, jaw & cheek blush.",
                            ),
                            pal.muted,
                        );
                    } else {
                        pl.slider(
                            [22.0, 120.0, 436.0],
                            tr(lang, "Толщина кожи (мм)", "Skin Thickness (mm)"),
                            snap.skin_thickness_mm,
                            [0.0, 10.0],
                            format!("{:.1}", snap.skin_thickness_mm),
                            SliderId::SkinThickness,
                        );
                        pl.slider(
                            [22.0, 172.0, 436.0],
                            tr(lang, "Сглаженность кожи", "Skin Smoothness"),
                            snap.skin_smoothness,
                            [0.0, 1.0],
                            format!("{:.2}", snap.skin_smoothness),
                            SliderId::SkinSmoothness,
                        );
                        pl.slider(
                            [22.0, 224.0, 436.0],
                            tr(lang, "Оттенок глаз (°)", "Eye Iris Hue (°)"),
                            snap.eye_hue_deg,
                            [0.0, 360.0],
                            format!("{:.0}°", snap.eye_hue_deg),
                            SliderId::EyeHue,
                        );

                        pl.text(
                            [22.0, 284.0],
                            14.5,
                            CanvasFont::Bold,
                            tr(lang, "Тон кожи", "Skin Tone"),
                            pal.muted,
                        );
                        for (i, c) in SKIN_SWATCHES.iter().enumerate() {
                            pl.swatch(
                                22.0 + (i as f32) * 84.0,
                                308.0,
                                52.0,
                                *c,
                                snap.skin_preset == i as u8,
                                UiAction::SetSkinPreset(i as u8),
                            );
                        }

                        pl.text(
                            [22.0, 376.0],
                            14.5,
                            CanvasFont::Bold,
                            tr(lang, "Причёска", "Hairstyle"),
                            pal.muted,
                        );
                        for (i, lbl) in [
                            tr(lang, "Нет", "None"),
                            tr(lang, "Короткая", "Short"),
                            tr(lang, "Каре", "Bob"),
                            tr(lang, "Длинные", "Long"),
                            tr(lang, "Пряди", "Locks"),
                            tr(lang, "Своя", "Own"),
                        ]
                        .iter()
                        .enumerate()
                        {
                            pl.button(
                                [22.0 + (i as f32) * 75.0, 400.0, 66.0, 36.0],
                                lbl,
                                snap.hair_style == i as u8,
                                UiAction::SetHairStyle(i as u8),
                            );
                        }
                        if snap.hair_style == CausalDeformParams::SCULPTED_HAIR {
                            atelier::palettes(&mut pl, snap, 446.0, true);
                        } else {
                            for (i, c) in HAIR_SWATCHES.iter().enumerate() {
                                pl.swatch(
                                    22.0 + (i as f32) * 84.0,
                                    446.0,
                                    42.0,
                                    *c,
                                    snap.hair_preset == i as u8,
                                    UiAction::SetHairColorPreset(i as u8),
                                );
                            }
                        }

                        pl.text(
                            [22.0, 506.0],
                            14.5,
                            CanvasFont::Bold,
                            tr(lang, "Одежда", "Outfit"),
                            pal.muted,
                        );
                        let outfits = [
                            tr(lang, "Нет", "None"),
                            tr(lang, "Спорт", "Sport"),
                            tr(lang, "Трико", "Unitard"),
                            tr(lang, "Бельё", "Lingerie"),
                            tr(lang, "Астра", "Astra"),
                            tr(lang, "Кутюр", "Couture"),
                            tr(lang, "Вещи", "Clothes"),
                        ];
                        let female = snap.gender == CharacterGender::Female;
                        // Three sets are cut for the female figure only.
                        let offered = |i: &u8| female || !(3..=5).contains(i);
                        let styles: Vec<u8> = (0..7).filter(offered).collect();
                        let items = styles.iter().map(|&i| {
                            let worn = snap.outfit_style == i;
                            (outfits[usize::from(i)], worn, UiAction::SetOutfitStyle(i))
                        });
                        atelier::buttons(&mut pl, [22.0, 530.0, 458.0, 36.0], items);
                        atelier::fabric(&mut pl, snap, 578.0);
                        let ways = [
                            (tr(lang, "Настроить причёску", "Design the hair"), HAIR_PAGE),
                            (tr(lang, "Открыть гардероб", "Open the closet"), CLOSET_PAGE),
                        ];
                        let items =
                            ways.map(|(name, page)| (name, false, UiAction::SelectSubTab(page)));
                        let place = [22.0, 644.0, 458.0, 40.0];
                        atelier::buttons(&mut pl, place, items.into_iter());
                        pl.text(
                            [22.0, 702.0],
                            13.0,
                            CanvasFont::Regular,
                            tr(
                                lang,
                                "L3 меняет только внешность (L1, L2 заморожены).",
                                "L3 affects look only (L1, L2 frozen).",
                            ),
                            pal.accent,
                        );
                    }
                }
                WorkspaceLayerTab::PosePhysics => {
                    pl.button(
                        [16.0, 66.0, 218.0, 40.0],
                        if snap.soft_physics_enabled {
                            tr(lang, "Физика: ВКЛ", "Physics: ON")
                        } else {
                            tr(lang, "Физика: ВЫКЛ", "Physics: OFF")
                        },
                        snap.soft_physics_enabled,
                        UiAction::ToggleSoftPhysics,
                    );
                    pl.button(
                        [246.0, 66.0, 218.0, 40.0],
                        tr(lang, "Импульс / Тест", "Bounce Test"),
                        false,
                        UiAction::TriggerPhysicsImpulse,
                    );

                    pl.text(
                        [22.0, 118.0],
                        13.5,
                        CanvasFont::Bold,
                        tr(
                            lang,
                            "Режим движения (Breast.L/R, Glute.L/R)",
                            "Motion Mode",
                        ),
                        pal.muted,
                    );
                    for (i, mm) in PhysicsMotionMode::ALL.iter().enumerate() {
                        pl.button(
                            [16.0 + (i as f32) * 92.0, 142.0, 86.0, 36.0],
                            mm.label(lang),
                            snap.physics_motion == *mm,
                            UiAction::SetPhysicsMotion(*mm),
                        );
                    }

                    pl.slider(
                        [22.0, 192.0, 436.0],
                        tr(lang, "Амплитуда (jiggle)", "Jiggle Scale"),
                        snap.soft_jiggle,
                        [0.0, 2.0],
                        format!("{:.2}×", snap.soft_jiggle),
                        SliderId::SoftJiggle,
                    );
                    pl.slider(
                        [22.0, 244.0, 436.0],
                        tr(lang, "Упругость (stiffness)", "Stiffness"),
                        snap.soft_stiffness,
                        [0.2, 2.0],
                        format!("{:.2}", snap.soft_stiffness),
                        SliderId::SoftStiffness,
                    );
                    pl.slider(
                        [22.0, 296.0, 436.0],
                        tr(lang, "Затухание (damping)", "Damping"),
                        snap.soft_damping,
                        [0.15, 1.5],
                        format!("{:.2}", snap.soft_damping),
                        SliderId::SoftDamping,
                    );
                    pl.slider(
                        [22.0, 348.0, 436.0],
                        tr(lang, "Гравитация (gravity)", "Gravity"),
                        snap.soft_gravity,
                        [0.0, 2.0],
                        format!("{:.2}g", snap.soft_gravity),
                        SliderId::SoftGravity,
                    );

                    pl.text(
                        [22.0, 408.0],
                        13.5,
                        CanvasFont::Bold,
                        tr(lang, "Живая поза (возбуждает физику)", "Live Pose"),
                        pal.accent,
                    );
                    pl.slider_compact(
                        [22.0, 432.0, 436.0],
                        tr(lang, "Прогиб спины (°)", "Spine Arch (°)"),
                        snap.spine_arch_deg,
                        [-15.0, 25.0],
                        format!("{:+.0}°", snap.spine_arch_deg),
                        SliderId::SpineArch,
                    );
                    pl.slider_compact(
                        [22.0, 474.0, 436.0],
                        tr(lang, "Наклон таза (°)", "Hip Tilt (°)"),
                        snap.hip_tilt_deg,
                        [-18.0, 18.0],
                        format!("{:+.0}°", snap.hip_tilt_deg),
                        SliderId::HipTilt,
                    );
                    pl.slider_compact(
                        [22.0, 516.0, 436.0],
                        tr(lang, "Наклон корпуса вперёд (°)", "Trunk Lean (°)"),
                        snap.torso_lean_deg,
                        [-20.0, 60.0],
                        format!("{:+.0}°", snap.torso_lean_deg),
                        SliderId::TorsoLean,
                    );
                    pl.slider_compact(
                        [22.0, 558.0, 436.0],
                        tr(lang, "Сгибание локтя (°)", "Elbow Flex (°)"),
                        snap.elbow_flex_deg,
                        [0.0, 140.0],
                        format!("{:.0}°", snap.elbow_flex_deg),
                        SliderId::ElbowFlex,
                    );
                    pl.slider_compact(
                        [22.0, 600.0, 436.0],
                        tr(lang, "Отведение плеча (°)", "Shoulder Abd (°)"),
                        snap.shoulder_abd_deg,
                        [-10.0, 95.0],
                        format!("{:.0}°", snap.shoulder_abd_deg),
                        SliderId::ShoulderAbd,
                    );
                    pl.button(
                        [22.0, 696.0, 436.0, 42.0],
                        tr(lang, "Для разработчиков", "Developer mode"),
                        false,
                        UiAction::Navigate(AppScreen::Developer),
                    );
                    pl.text(
                        [22.0, 656.0],
                        12.5,
                        CanvasFont::Regular,
                        tr(
                            lang,
                            "Клавиши 2 и 5 — вид сбоку и в три четверти.",
                            "Press 2 for a side view or 5 for a three-quarter view.",
                        ),
                        pal.muted,
                    );
                }
            }

            // Bottom Causal Hash badges
            pl.fill_rounded_rect(18.0, 774.0, 464.0, 48.0, 10.0, [0, 0, 0, 72]);
            pl.text_c(
                [250.0, 799.0],
                14.5,
                CanvasFont::Mono,
                &format!(
                    "L1:{:06X} → L2:{:06X} → L3:{:06X}",
                    snap.hash_l1 & 0xFF_FFFF,
                    snap.hash_l2 & 0xFF_FFFF,
                    snap.hash_l3 & 0xFF_FFFF
                ),
                pal.accent,
            );
            let (ql, ipl, upl, knobs) = pl.finish(m_left, false);
            push_knobs(&mut frame, m_left, knobs, pal.accent_lin);
            frame.quads.push(ql);
            frame.panels.push(ipl);
            if let Some(upl) = upl {
                frame.texture_updates.push(upl);
            }

            // --- RIGHT WING: Layer Peeler Spire, View Controls & Export ---
            let mut pr = PanelBuilder::new(
                2,
                TEX_RIGHT,
                420,
                816,
                fonts,
                &pal,
                snap.hovered_hit,
                draw_right,
            );
            pr.text(
                [22.0, 22.0],
                21.0,
                CanvasFont::Bold,
                tr(lang, "Анатомия и свет", "Anatomy & light"),
                pal.text,
            );
            let comparing = snap.show_xray;
            let selected = if snap.peeler < 0.25 {
                0
            } else if snap.peeler < 0.65 {
                1
            } else {
                2
            };
            let labels = if comparing {
                ["L1  |  L3", "L1  |  L2", "L2  |  L3"]
            } else {
                [
                    tr(lang, "L1 Кости", "L1 Bones"),
                    tr(lang, "L2 Тело", "L2 Tissue"),
                    tr(lang, "L3 Образ", "L3 Look"),
                ]
            };
            for (i, stage) in [UxStage::Skeleton2, UxStage::Muscles3, UxStage::Look5]
                .into_iter()
                .enumerate()
            {
                pr.button(
                    [22.0 + 128.0 * i as f32, 64.0, 120.0, 40.0],
                    labels[i],
                    snap.view_mode == ViewStageMode::Single && selected == i,
                    UiAction::SelectLayer(stage),
                );
            }
            pr.button(
                [22.0, 112.0, 184.0, 40.0],
                tr(lang, "Сравнить", "Compare"),
                comparing,
                UiAction::ToggleXray,
            );
            pr.button(
                [214.0, 112.0, 184.0, 40.0],
                tr(lang, "Напряжение", "Tension"),
                snap.show_tension,
                UiAction::ToggleTension,
            );
            if comparing {
                pr.slider(
                    [22.0, 166.0, 376.0],
                    tr(lang, "Граница слоёв", "Layer divider"),
                    snap.divider,
                    [0.25, 0.75],
                    format!("{:.0}%", snap.divider * 100.0),
                    SliderId::Divider,
                );
            } else {
                pr.slider(
                    [22.0, 166.0, 376.0],
                    tr(lang, "Видимый слой", "Visible layer"),
                    snap.peeler,
                    [0.0, 1.0],
                    if snap.view_mode == ViewStageMode::Triad {
                        "L1 | L2 | L3".to_owned()
                    } else {
                        format!("L{}", selected + 1)
                    },
                    SliderId::LayerPeeler,
                );
            }
            pr.slider(
                [22.0, 222.0, 376.0],
                tr(lang, "Направление света", "Key light angle"),
                snap.light_azimuth_deg,
                [-180.0, 180.0],
                format!("{:+.0}°", snap.light_azimuth_deg),
                SliderId::LightAzimuth,
            );
            if snap.style == StyleProfile::Anime {
                pr.slider(
                    [22.0, 278.0, 376.0],
                    tr(lang, "Толщина контура", "Outline width"),
                    snap.outline_px,
                    [0.0, 2.8],
                    format!("{:.2} px", snap.outline_px),
                    SliderId::OutlinePx,
                );
            } else {
                pr.button(
                    [22.0, 278.0, 184.0, 40.0],
                    tr(lang, "Тени", "Shadows"),
                    snap.shadows_enabled,
                    UiAction::ToggleShadows,
                );
                pr.button(
                    [214.0, 278.0, 184.0, 40.0],
                    tr(lang, "Микрорельеф", "Micro detail"),
                    snap.normal_maps_enabled,
                    UiAction::ToggleNormalMaps,
                );
            }

            pr.text(
                [22.0, 336.0],
                13.5,
                CanvasFont::Bold,
                tr(lang, "Ракурс камеры", "Camera Angle"),
                pal.muted,
            );
            for (i, (preset, lbl)) in [
                (CameraPresetId::Front, tr(lang, "Фронт", "Front")),
                (CameraPresetId::ThreeQuarter, "3/4"),
                (CameraPresetId::Back, tr(lang, "Спина", "Back")),
                (CameraPresetId::Face, tr(lang, "Лицо", "Face")),
            ]
            .iter()
            .enumerate()
            {
                pr.button(
                    [22.0 + (i as f32) * 96.0, 360.0, 88.0, 34.0],
                    lbl,
                    false,
                    UiAction::SelectCameraPreset(*preset),
                );
            }

            pr.text(
                [22.0, 404.0],
                13.5,
                CanvasFont::Bold,
                tr(lang, "Уровень детализации", "Mesh Detail"),
                pal.muted,
            );
            for (i, (d, lbl)) in [
                (MeshDetailLevel::Draft, "Draft"),
                (MeshDetailLevel::Standard, "Std"),
                (MeshDetailLevel::High, "High"),
                (MeshDetailLevel::Ultra, "Ultra"),
            ]
            .iter()
            .enumerate()
            {
                pr.button(
                    [22.0 + (i as f32) * 96.0, 428.0, 88.0, 34.0],
                    lbl,
                    snap.detail == *d,
                    UiAction::SetDetail(*d),
                );
            }

            pr.text(
                [22.0, 472.0],
                13.5,
                CanvasFont::Bold,
                tr(lang, "Модель и экспорт", "Model & Export"),
                pal.muted,
            );
            pr.button(
                [22.0, 494.0, 182.0, 38.0],
                tr(lang, "Сохранить .json", "Export .json"),
                false,
                UiAction::ExportModelConfig,
            );
            pr.button(
                [216.0, 494.0, 182.0, 38.0],
                tr(lang, "Загрузить .json", "Import .json"),
                false,
                UiAction::ImportModelConfig,
            );
            pr.button(
                [22.0, 538.0, 182.0, 38.0],
                tr(lang, "Экспорт GLB", "Export GLB"),
                false,
                UiAction::ExportGlb,
            );
            pr.button(
                [216.0, 538.0, 182.0, 38.0],
                tr(lang, "Экспорт VRM", "Export VRM"),
                false,
                UiAction::ExportVrm,
            );
            pr.button(
                [22.0, 582.0, 182.0, 38.0],
                tr(lang, "Сброс", "Reset"),
                false,
                UiAction::ResetCharacter,
            );
            pr.button(
                [216.0, 582.0, 182.0, 38.0],
                tr(lang, "Настройки", "Settings"),
                false,
                UiAction::Navigate(AppScreen::Settings),
            );

            // Picking + Perf HUD Sparkline + status readout
            pr.fill_rounded_rect(22.0, 632.0, 376.0, 154.0, 10.0, [0, 0, 0, 68]);
            pr.text(
                [36.0, 644.0],
                12.5,
                CanvasFont::Mono,
                &if snap.show_tension {
                    format!(
                        "{} {}%    {} {}%",
                        tr(lang, "Пик мышц", "Muscle peak"),
                        snap.activation[0],
                        tr(lang, "Кожа", "Skin"),
                        snap.activation[1]
                    )
                } else {
                    format!("Pick: {}", snap.last_picked)
                },
                pal.text,
            );
            pr.text(
                [36.0, 666.0],
                12.5,
                CanvasFont::Mono,
                &format!(
                    "{}×{} · {}k tris · {}px Sh",
                    snap.render_res[0],
                    snap.render_res[1],
                    snap.tri_count / 1000,
                    snap.shadow_res
                ),
                pal.muted,
            );
            pr.text(
                [36.0, 688.0],
                12.5,
                CanvasFont::Mono,
                &format!(
                    "{:.0} FPS · 1%:{:<3} · {:.1}ms",
                    snap.fps, snap.low_1_fps, snap.frame_ms
                ),
                pal.accent,
            );
            if snap.show_tension {
                let theme = studio_schema::StudioThemePalette::for_mode(snap.theme);
                for (i, (color, txt)) in [
                    (
                        hex_to_rgba8(theme.accent, 255),
                        tr(lang, "Покой", "Relaxed"),
                    ),
                    (hex_to_rgba8(theme.caution, 255), tr(lang, "Сгиб", "Flexed")),
                    (hex_to_rgba8(theme.tension, 255), tr(lang, "Пик", "Peak")),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = 36.0 + i as f32 * 116.0;
                    pr.fill_rounded_rect(x, 721.0, 12.0, 12.0, 6.0, color);
                    pr.text([x + 20.0, 717.0], 15.0, CanvasFont::Bold, txt, pal.text);
                }
            } else {
                pr.sparkline(
                    [36.0, 714.0, 348.0, 38.0],
                    &snap.fps_history,
                    pal.accent,
                    [pal.border[0], pal.border[1], pal.border[2], 32],
                );
            }
            pr.text(
                [36.0, 758.0],
                12.0,
                CanvasFont::Regular,
                &snap.status_line,
                pal.muted,
            );

            let (qr, ipr, upr, knobs) = pr.finish(m_right, false);
            push_knobs(&mut frame, m_right, knobs, pal.accent_lin);
            // Physical 3D Layer Peeler spire mounted along outer-left edge of right wing!
            push_box(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                m_right,
                Vec3::new(-0.555, 0.0, 0.008),
                Vec3::new(0.012, 0.44, 0.012),
                pal.bevel_lin,
            );
            let cursor = if comparing {
                (snap.divider - 0.25) * 2.0
            } else {
                snap.peeler
            };
            let peeler_y = -0.40 + cursor.clamp(0.0, 1.0) * 0.80;
            push_box(
                &mut frame.solid_vertices,
                &mut frame.solid_indices,
                m_right,
                Vec3::new(-0.555, peeler_y, 0.022),
                Vec3::new(0.026, 0.024, 0.022),
                pal.accent_lin,
            );
            frame.quads.push(qr);
            frame.panels.push(ipr);
            if let Some(upr) = upr {
                frame.texture_updates.push(upr);
            }

            // --- TOP 3D BAR ---
            let mut pt =
                PanelBuilder::new(3, TEX_TOP, 960, 82, fonts, &pal, snap.hovered_hit, draw_top);
            pt.button(
                [14.0, 14.0, 118.0, 52.0],
                tr(lang, "← Меню", "← Menu"),
                false,
                UiAction::Navigate(AppScreen::StartMenu),
            );
            pt.button(
                [142.0, 14.0, 62.0, 52.0],
                "F",
                snap.gender == CharacterGender::Female,
                UiAction::SelectGender(CharacterGender::Female),
            );
            pt.button(
                [210.0, 14.0, 62.0, 52.0],
                "M",
                snap.gender == CharacterGender::Male,
                UiAction::SelectGender(CharacterGender::Male),
            );
            pt.button(
                [288.0, 14.0, 110.0, 52.0],
                tr(lang, "Один", "Single"),
                snap.view_mode == ViewStageMode::Single,
                UiAction::SetViewMode(ViewStageMode::Single),
            );
            pt.button(
                [404.0, 14.0, 116.0, 52.0],
                tr(lang, "Триада", "Triad"),
                snap.view_mode == ViewStageMode::Triad,
                UiAction::SetViewMode(ViewStageMode::Triad),
            );
            pt.button(
                [536.0, 14.0, 96.0, 52.0],
                "Anime",
                snap.style == StyleProfile::Anime,
                UiAction::SetStyle(StyleProfile::Anime),
            );
            pt.button(
                [638.0, 14.0, 88.0, 52.0],
                "Real",
                snap.style == StyleProfile::Real,
                UiAction::SetStyle(StyleProfile::Real),
            );
            pt.text_r(
                [942.0, 22.0],
                15.0,
                CanvasFont::Mono,
                &format!("{:.0} FPS · DX12", snap.fps),
                pal.accent,
            );
            pt.text_r(
                [942.0, 44.0],
                12.0,
                CanvasFont::Mono,
                if snap.paused {
                    tr(
                        lang,
                        "Tab · Панели  Пробел · Пуск",
                        "Tab · Panels  Space · Play",
                    )
                } else {
                    tr(
                        lang,
                        "Tab · Панели  Пробел · Пауза",
                        "Tab · Panels  Space · Pause",
                    )
                },
                pal.muted,
            );

            let (qt, ipt, upt, _) = pt.finish(m_top, false);
            frame.quads.push(qt);
            frame.panels.push(ipt);
            if let Some(upt) = upt {
                frame.texture_updates.push(upt);
            }
        }
    }

    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_anatomy::blender_asset::couture::closet::{Bottom, Top};

    fn sample_snap() -> DiegeticSnapshot {
        DiegeticSnapshot {
            screen: AppScreen::Workspace,
            settings_tab: SettingsTab::Graphics,
            workspace_tab: WorkspaceLayerTab::L1Skeleton,
            workspace_sub_tab: 0,
            view_mode: ViewStageMode::Single,
            theme: StudioThemeMode::Dark,
            accent: AccentPreset::Verdigris,
            language: UiLanguage::Ru,
            quality: QualityPreset::High,
            aa_mode: AaMode::Smaa1x,
            style: StyleProfile::Anime,
            detail: MeshDetailLevel::Standard,
            shadows_enabled: true,
            ssao_enabled: true,
            ssr_enabled: true,
            bloom_enabled: true,
            dof_enabled: false,
            oidn_enabled: true,
            normal_maps_enabled: true,
            auto_exposure_enabled: true,
            dust_enabled: true,
            render_res: [1280, 720],
            shadow_res: 2048,
            show_grid: true,
            show_xray: false,
            show_tension: false,
            activation: [0; 2],
            gender: CharacterGender::Female,
            limb_presence: [LimbState::Full; 4],
            height_delta: 0.0,
            shoulder_width: 0.0,
            ribcage_width: 0.0,
            waist_width: 0.0,
            pelvis_width: 0.0,
            torso_length: 0.0,
            neck_length: 0.0,
            arm_length: 0.0,
            forearm_ratio: 0.0,
            hand_size: 0.0,
            leg_length: 0.0,
            stance_in: 0.,
            limb_taper: 0.,
            thigh_shin_ratio: 0.0,
            head_size: 0.0,
            head_width: 0.0,
            head_elongation: 0.0,
            jaw_width: 0.0,
            chin_length: 0.0,
            foot_size: 0.0,
            shoulder_abd_deg: 0.0,
            elbow_flex_deg: 0.0,
            spine_arch_deg: 0.0,
            hip_tilt_deg: 0.0,
            torso_lean_deg: 0.0,
            head_yaw_deg: 0.0,
            head_pitch_deg: 0.0,
            muscle_mass: 0.0,
            chest_muscle: 0.0,
            arm_muscle: 0.0,
            core_muscle: 0.0,
            back_muscle: 0.0,
            leg_muscle: 0.0,
            glute_muscle: 0.0,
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
            bust_tail: 0.35,
            bust_asymmetry: 0.0,
            bust_firmness: 0.0,
            glute_volume: 0.0,
            glute_lift: 0.0,
            glute_width: 0.0,
            glute_upper_fullness: 0.0,
            glute_fold: 0.0,
            hip_roundness: 0.0,
            body_fat: 0.0,
            skin_thickness_mm: 2.0,
            skin_smoothness: 0.5,
            eye_hue_deg: 210.0,
            expression_preset: FacialExpressionPreset::Neutral,
            expression_intensity: 1.0,
            blink_weight: 0.0,
            jaw_open: 0.0,
            eye_yaw_deg: 0.0,
            eye_pitch_deg: 0.0,
            face: FaceAnatomyParams::default(),
            face_detail: FaceDetailParams::default(),
            wardrobe: Default::default(),
            motif: Default::default(),
            design: Default::default(),
            hair: HairDesign::default(),
            hair_color: [0.012, 0.016, 0.034],
            closet: Closet::default(),
            fitting: Default::default(),
            show_lore: false,
            edit_tips: false,
            edit_dye: Dye::Top,
            finger_curl: [0.; 2],
            right_hand: false,
            portrait: Default::default(),
            lip_color_preset: 1,
            brow_color_preset: 0,
            soft_physics_enabled: true,
            physics_motion: PhysicsMotionMode::IdleBreath,
            bust_preset: None,
            paused: false,
            slow: false,
            tissue_mm: [0.0; 2],
            hair_tip_mm: 0.0,
            soft_stiffness: 1.0,
            soft_damping: 0.52,
            soft_gravity: 1.0,
            soft_jiggle: 1.0,
            hair_style: 2,
            outfit_style: 0,
            skin_preset: 0,
            hair_preset: 0,
            outfit_preset: 0,
            peeler: 1.0,
            divider: 0.5,
            outline_px: 1.15,
            light_azimuth_deg: 32.0,
            hash_l1: 1,
            hash_l2: 2,
            hash_l3: 3,
            height_m: 1.68,
            tri_count: 100_000,
            fps: 60.0,
            frame_ms: 16.6,
            low_1_fps: 55,
            fps_history: vec![58, 60, 59],
            adapter_name: "Test GPU".to_owned(),
            last_picked: "—".to_owned(),
            status_line: "OK".to_owned(),
            hovered_hit: None,
            elapsed_sec: 1.0,
        }
    }

    #[test]
    fn zoom_keeps_panel_in_front_and_hit_coordinates_stable() {
        let model = |z: f32| {
            panel_model_cam_rel(
                Vec3::Z * z,
                Vec3::ZERO,
                CamPanelSpec {
                    dist: 2.4,
                    offset_xy: [0.0, 0.665],
                    yaw_rel_deg: 0.0,
                    pitch_rel_deg: -5.0,
                    size_m: [1.48, 0.125],
                },
            )
        };
        let far = model(4.0);
        let dir = (far.transform_point3(Vec3::new(0.31, 0.22, 0.0)) - Vec3::Z * 4.0).normalize();
        for d in [4.0, 1.55, 0.72] {
            let (t, uv) = ray_intersect_panel(Vec3::Z * d, dir, model(d)).unwrap();
            assert!(t < d - 0.18, "panel at {t} obscured at distance {d}");
            assert!((uv[0] - 0.81).abs() < 1e-5 && (uv[1] - 0.28).abs() < 1e-5);
        }
    }

    #[test]
    fn compare_controls_and_shader_controls_are_live_in_both_languages() {
        let fonts = StudioFontSet::load_system();
        let mut snap = sample_snap();
        snap.workspace_tab = WorkspaceLayerTab::L2Muscles;
        snap.workspace_sub_tab = 1;
        for lang in [UiLanguage::Ru, UiLanguage::En] {
            snap.language = lang;
            for compare in [true, false] {
                snap.show_xray = compare;
                let draw = build_diegetic_ui(&snap, Vec3::Z * 3.0, Vec3::ZERO, 1.6, &fonts, 0);
                let hits = &draw.panels.iter().find(|p| p.id == 2).unwrap().hits;
                let has = |action| hits.iter().any(|h| h.action == action);
                assert!(has(UiAction::ToggleXray) && has(UiAction::ToggleTension));
                for stage in [UxStage::Skeleton2, UxStage::Muscles3, UxStage::Look5] {
                    assert!(has(UiAction::SelectLayer(stage)));
                }
                assert_eq!(
                    has(UiAction::SetSlider(SliderId::Divider, 0.25, 0.75)),
                    compare
                );
                assert_eq!(
                    has(UiAction::SetSlider(SliderId::LayerPeeler, 0.0, 1.0)),
                    !compare
                );
                assert!(has(UiAction::SetSlider(
                    SliderId::LightAzimuth,
                    -180.0,
                    180.0
                )));
                assert!(has(UiAction::SetSlider(SliderId::OutlinePx, 0.0, 2.8)));
                assert!(draw.panels[0]
                    .hits
                    .iter()
                    .any(|h| h.action == UiAction::SetSlider(SliderId::ElbowFlex, 0.0, 140.0)));
                for (i, h) in hits.iter().enumerate() {
                    assert!(hits[i + 1..]
                        .iter()
                        .all(|k| (0..2).any(|axis| h.uv_max[axis] <= k.uv_min[axis]
                            || k.uv_max[axis] <= h.uv_min[axis])));
                }
                let mut stamp = compute_diegetic_fingerprints(&snap)[2];
                for edit in 0..4 {
                    match edit {
                        0 => snap.light_azimuth_deg += 15.0,
                        1 => snap.outline_px += 0.1,
                        2 => snap.divider += 0.02,
                        _ => snap.activation[0] += 5,
                    }
                    let next = compute_diegetic_fingerprints(&snap)[2];
                    assert_ne!(next, stamp);
                    stamp = next;
                }
            }
        }
    }

    #[test]
    fn sculpt_actions_are_reachable_without_overlapping_the_sliders() {
        let fonts = StudioFontSet::load_system();
        let mut s = sample_snap();
        let draw = |snap: &DiegeticSnapshot| {
            build_diegetic_ui(snap, Vec3::Z * 1.5, Vec3::ZERO, 1.6, &fonts, 0)
        };
        for lang in [UiLanguage::Ru, UiLanguage::En] {
            s.language = lang;
            s.screen = AppScreen::Presets;
            let menu = draw(&s);
            assert!(menu
                .panels
                .iter()
                .flat_map(|p| &p.hits)
                .any(|h| h.action == UiAction::ApplyPreset("female_mira")));
            assert!(menu
                .panels
                .iter()
                .flat_map(|p| &p.hits)
                .any(|h| h.action == UiAction::ApplyPreset("female_astra")));
            s.screen = AppScreen::Workspace;
            for (tab, subs) in [
                (WorkspaceLayerTab::L2Muscles, &[0, 2][..]),
                (WorkspaceLayerTab::Face, &[0, 1, 2, 3, 4, 5][..]),
            ] {
                s.workspace_tab = tab;
                for &sub in subs {
                    s.workspace_sub_tab = sub;
                    let frame = draw(&s);
                    let hits = &frame.panels[0].hits;
                    let has = |action| hits.iter().any(|h| h.action == action);
                    assert!(has(UiAction::SetRegion(RegionPreset::Mira)));
                    assert!(has(UiAction::SetRegion(RegionPreset::Canon)));
                    if tab == WorkspaceLayerTab::L2Muscles {
                        for i in 0..3 {
                            assert!(has(UiAction::FocusSculpt(i)));
                        }
                        let sliders = if sub == 0 {
                            &[
                                SliderId::BustBaseWidth,
                                SliderId::BustLowerFullness,
                                SliderId::BustAsymmetry,
                                SliderId::BustFirmness,
                            ][..]
                        } else {
                            &[SliderId::GluteUpperFullness, SliderId::GluteFold][..]
                        };
                        for &sid in sliders {
                            assert!(has(UiAction::SetSlider(sid, -1.0, 1.0)));
                        }
                    } else if sub == 5 {
                        assert!(has(UiAction::MiraFace));
                    }
                    for h in hits.iter().filter(|h| {
                        matches!(
                            h.action,
                            UiAction::SetRegion(_) | UiAction::MiraFace | UiAction::FocusSculpt(_)
                        )
                    }) {
                        assert!(h.uv_max[1] < 774.0 / 840.0);
                        assert!(hits
                            .iter()
                            .filter(|other| other.is_slider)
                            .all(|slider| slider.uv_max[1] <= h.uv_min[1]
                                || slider.uv_min[1] >= h.uv_max[1]));
                    }
                }
            }
        }
    }

    #[test]
    fn bust_controls_are_available_in_both_languages() {
        let fonts = StudioFontSet::load_system();
        let mut s = sample_snap();
        s.workspace_tab = WorkspaceLayerTab::L2Muscles;
        s.workspace_sub_tab = 0;
        let count = |s: &DiegeticSnapshot| {
            let frame = build_diegetic_ui(s, Vec3::Z * 1.5, Vec3::ZERO, 1.6, &fonts, 0);
            let hits = &frame.panels[0].hits;
            assert!(hits.iter().any(|h| h.action == UiAction::SelectSubTab(2)));
            hits.iter()
                .filter(|h| {
                    matches!(
                        h.action,
                        UiAction::SetSlider(..)
                            | UiAction::SetBust(_)
                            | UiAction::SetRegion(_)
                            | UiAction::FocusSculpt(_)
                    )
                })
                .count()
        };
        for lang in [UiLanguage::Ru, UiLanguage::En] {
            s.language = lang;
            assert_eq!(count(&s), 10 + 3 + 2 + 3);
        }
    }

    /// Hits of one page of the third layer. None of them may lie over another
    /// one or reach the status strip.
    fn page_hits(s: &DiegeticSnapshot, fonts: &StudioFontSet) -> Vec<HitRegion> {
        let mut frame = build_diegetic_ui(s, Vec3::Z * 1.5, Vec3::ZERO, 1.6, fonts, 0);
        let hits = frame.panels.swap_remove(0).hits;
        let page = s.workspace_sub_tab;
        for (i, h) in hits.iter().enumerate() {
            assert!(h.uv_max[1] < 774. / 840., "page {page} {:?}", h.action);
            for b in &hits[..i] {
                assert!(
                    (0..2).any(|j| h.uv_max[j] <= b.uv_min[j] || b.uv_max[j] <= h.uv_min[j]),
                    "page {page}: overlap {:?} {:?}",
                    h.action,
                    b.action
                );
            }
        }
        hits
    }

    /// Every language and gender with the third layer open.
    fn appearance_snaps() -> Vec<DiegeticSnapshot> {
        let mut all = Vec::new();
        for language in [UiLanguage::Ru, UiLanguage::En] {
            for gender in [CharacterGender::Female, CharacterGender::Male] {
                all.push(DiegeticSnapshot {
                    language,
                    gender,
                    workspace_tab: WorkspaceLayerTab::L3Appearance,
                    ..sample_snap()
                });
            }
        }
        all
    }

    #[test]
    fn linea_and_atlas_pages_show_only_available_actions() {
        use fitting::{Choice, Measure, ATLAS_PAGE, LINEA_PAGE};
        use studio_anatomy::blender_asset::linea::{Look, Slot};
        let fonts = StudioFontSet::load_system();
        for mut s in appearance_snaps() {
            s.workspace_sub_tab = LINEA_PAGE;
            s.outfit_style = CausalDeformParams::LINEA;
            s.fitting.look = Look::casual();
            let has = |s: &DiegeticSnapshot, action| {
                page_hits(s, &fonts).iter().any(|h| h.action == action)
            };
            let hits = page_hits(&s, &fonts);
            for slot in Slot::ALL {
                for next in [false, true] {
                    assert!(hits
                        .iter()
                        .any(|h| h.action == UiAction::Fitting(Choice::Next(slot, next))));
                }
            }
            assert!(has(
                &s,
                UiAction::SetSlider(SliderId::Fitting(Measure::Pull), 0., 1.)
            ));
            assert!(has(&s, UiAction::SelectSubTab(ATLAS_PAGE)));
            s.workspace_sub_tab = ATLAS_PAGE;
            assert!(has(&s, UiAction::Fitting(Choice::Enable)));
            s.fitting.anatomy.enabled = true;
            assert!(has(&s, UiAction::Fitting(Choice::Disable)));
            assert!(has(
                &s,
                UiAction::SetSlider(SliderId::Fitting(Measure::Influence), 0., 1.)
            ));
        }
    }

    #[test]
    fn atelier_panels_cover_choices_and_keep_status_strip_clear() {
        let fonts = StudioFontSet::load_system();
        for mut s in appearance_snaps() {
            let female = s.gender == CharacterGender::Female;
            for sub in 0..=CLOSET_PAGE {
                s.workspace_sub_tab = sub;
                let hits = page_hits(&s, &fonts);
                let has = |action| hits.iter().any(|h| h.action == action);
                assert_eq!(has(UiAction::ExportAssembly), (2..5).contains(&sub));
                assert_eq!(has(UiAction::ExportGlb), sub == 5);
                for i in 0..=CLOSET_PAGE {
                    assert!(has(UiAction::SelectSubTab(i)));
                }
                match sub {
                    0 => {
                        for mood in FacialExpressionPreset::ALL {
                            assert!(has(UiAction::SetExpression(mood)));
                        }
                    }
                    1 => {
                        for hair in 0..=CausalDeformParams::DESIGNED_HAIR {
                            assert!(has(UiAction::SetHairStyle(hair)));
                        }
                        for outfit in 0..=CausalDeformParams::CLOSET {
                            let cut = female || !(3..=5).contains(&outfit);
                            assert_eq!(has(UiAction::SetOutfitStyle(outfit)), cut);
                        }
                    }
                    2 => {
                        for id in [SliderId::StanceIn, SliderId::LimbTaper] {
                            assert!(has(UiAction::SetSlider(id, 0., 1.)));
                        }
                        for key in Motif::ALL {
                            assert!(has(UiAction::SetMotif(key)));
                        }
                    }
                    3 => {
                        for g in Garment::ALL {
                            assert_eq!(has(UiAction::ToggleGarment(g)), female);
                        }
                        assert_eq!(has(UiAction::TogglePaintedCut), female);
                    }
                    4 => {
                        for d in Digit::ALL {
                            assert!(has(UiAction::ToggleRing(d)));
                        }
                        assert!(
                            has(UiAction::TogglePhalanx)
                                && has(UiAction::TogglePolish)
                                && has(UiAction::CopyHand)
                        );
                        let old = compute_diegetic_fingerprints(&s)[1];
                        s.wardrobe.hands[1].second = !s.wardrobe.hands[1].second;
                        assert_ne!(old, compute_diegetic_fingerprints(&s)[1]);
                    }
                    5 => {
                        // The palette and the embroidery come with the costume.
                        let costume = page_hits(
                            &DiegeticSnapshot {
                                outfit_style: CausalDeformParams::COUTURE,
                                ..s.clone()
                            },
                            &fonts,
                        );
                        let in_costume = |action| costume.iter().any(|h| h.action == action);
                        for scheme in Scheme::ALL {
                            assert!(has(UiAction::Illustrate(scheme)));
                            assert!(has(UiAction::SetScheme { hair: true, scheme }));
                            let cloth = UiAction::SetScheme {
                                hair: false,
                                scheme,
                            };
                            assert!(!has(cloth));
                            assert_eq!(in_costume(cloth), female);
                        }
                        for key in Pattern::ALL {
                            assert!(!has(UiAction::SetPattern(key)));
                            assert_eq!(in_costume(UiAction::SetPattern(key)), female);
                        }
                        // Both adult figures have drawn features.
                        for key in Motif::ALL {
                            assert!(has(UiAction::SetMotif(key)));
                        }
                        for teeth in Teeth::ALL {
                            assert!(has(UiAction::SetTeeth(teeth)));
                        }
                        assert!(has(UiAction::ToggleDrawnFace));
                        assert!(has(UiAction::SetHairStyle(
                            CausalDeformParams::SCULPTED_HAIR
                        )));
                        // Sculpted locks have tips of their own.
                        let fade = SliderId::Hair(HairMeasure::Fade);
                        assert!(has(UiAction::SetSlider(fade, 0., 1.)));
                        let locks = DiegeticSnapshot {
                            hair_style: CausalDeformParams::SCULPTED_HAIR,
                            ..s.clone()
                        };
                        let locks = page_hits(&locks, &fonts);
                        let tips = UiAction::SetSlider(SliderId::HairTips, 0., 1.);
                        assert!(locks.iter().any(|h| h.action == tips));
                    }
                    _ => {}
                }
            }
        }
    }

    /// The sliders on the first panel.
    fn offered(s: &DiegeticSnapshot, fonts: &StudioFontSet) -> Vec<SliderId> {
        let sliders = page_hits(s, fonts).into_iter().filter(|h| h.is_slider);
        let id = |h: HitRegion| match h.action {
            UiAction::SetSlider(id, ..) => id,
            other => panic!("{other:?} is no slider"),
        };
        sliders.map(id).collect()
    }

    #[test]
    fn a_slider_with_nothing_to_change_is_switched_off() {
        let fonts = StudioFontSet::load_system();
        let page = |sub| DiegeticSnapshot {
            workspace_tab: WorkspaceLayerTab::L3Appearance,
            workspace_sub_tab: sub,
            outfit_style: CausalDeformParams::BLACK_UNDERWEAR,
            expression_preset: FacialExpressionPreset::Neutral,
            ..sample_snap()
        };
        let has = |s: &DiegeticSnapshot, ids: &[SliderId]| {
            let all = offered(s, &fonts);
            ids.iter().map(|id| all.contains(id)).collect::<Vec<_>>()
        };

        let mut s = page(0);
        assert_eq!(has(&s, &[SliderId::ExprIntensity]), [false]);
        s.expression_preset = FacialExpressionPreset::Happy;
        assert_eq!(has(&s, &[SliderId::ExprIntensity]), [true]);

        // Parts of the costume and what is measured on them.
        let cloth = [SliderId::Hem, SliderId::Tails, SliderId::Flare];
        let mut s = page(3);
        assert_eq!(has(&s, &cloth), [false; 3]);
        for (piece, parts) in [
            (Garment::Skirt, [true, false, false]),
            (Garment::Jacket, [false, true, false]),
            (Garment::SleeveRight, [false, false, true]),
            (Garment::Hat, [false; 3]),
        ] {
            s.wardrobe.pieces = [false; 7];
            s.wardrobe.pieces[piece as usize] = true;
            assert_eq!(has(&s, &cloth), parts, "{piece:?}");
        }
        s.outfit_style = CausalDeformParams::COUTURE;
        assert_eq!(has(&s, &cloth), [true; 3]);

        let ring = [
            SliderId::BandWidth,
            SliderId::BandPosition,
            SliderId::GemSize,
        ];
        let mut s = page(4);
        assert_eq!(has(&s, &ring), [false; 3]);
        let hand = usize::from(s.right_hand);
        s.wardrobe.hands[hand].bracelet = true;
        assert_eq!(has(&s, &ring), [true, false, true]);
        s.wardrobe.hands[hand].rings[2] = true;
        assert_eq!(has(&s, &ring), [true; 3]);

        let mut s = page(HAIR_PAGE);
        for back in Back::ALL {
            for sides in Sides::ALL {
                for bangs in [Bangs::Open, Bangs::Blunt] {
                    (s.hair.back, s.hair.sides, s.hair.bangs) = (back, sides, bangs);
                    for what in HairMeasure::ALL {
                        let wanted = [s.hair.answers_to(what)];
                        assert_eq!(has(&s, &[SliderId::Hair(what)]), wanted, "{what:?}");
                    }
                }
            }
        }
        let mut s = page(CLOSET_PAGE);
        for &top in Top::ALL {
            for &bottom in Bottom::ALL {
                for tucked in [false, true] {
                    (s.closet.top, s.closet.bottom) = (top, bottom);
                    s.closet.tucked = tucked;
                    for what in ClosetMeasure::ALL {
                        let wanted = [s.closet.answers_to(what)];
                        assert_eq!(has(&s, &[SliderId::Closet(what)]), wanted, "{what:?}");
                    }
                    let tuck = |h: &HitRegion| h.action == UiAction::ToggleTucked;
                    let hits = page_hits(&s, &fonts);
                    assert_eq!(hits.iter().any(tuck), s.closet.can_tuck());
                }
            }
        }
    }

    #[test]
    fn body_sliders_end_where_their_effect_ends() {
        let fonts = StudioFontSet::load_system();
        let mut s = DiegeticSnapshot {
            workspace_tab: WorkspaceLayerTab::L2Muscles,
            workspace_sub_tab: 2,
            glute_volume: 0.9,
            ..sample_snap()
        };
        let most = |s: &DiegeticSnapshot, wanted: SliderId| {
            let hits = page_hits(s, &fonts).into_iter();
            hits.filter_map(|h| match h.action {
                UiAction::SetSlider(id, _, high) if id == wanted => Some(high),
                _ => None,
            })
            .next()
        };
        let all = [
            SliderId::GluteVolume,
            SliderId::GluteWidth,
            SliderId::GluteLift,
            SliderId::GluteFold,
        ];
        assert!(all.iter().all(|&id| most(&s, id) >= Some(1.0)));
        // Only her chest has a ridge that runs to the armpit.
        s.workspace_sub_tab = 0;
        for gender in [CharacterGender::Female, CharacterGender::Male] {
            s.gender = gender;
            let female = gender == CharacterGender::Female;
            assert_eq!(most(&s, SliderId::BustTail).is_some(), female);
            assert!(most(&s, SliderId::BustFullness).is_some());
            let mira = UiAction::SetRegion(RegionPreset::Mira);
            let hits = page_hits(&s, &fonts);
            assert_eq!(hits.iter().any(|h| h.action == mira), female);
        }
    }

    #[test]
    fn the_hair_designer_offers_every_cut_measure_and_colour() {
        use HairMeasure::*;
        let fonts = StudioFontSet::load_system();
        for mut s in appearance_snaps() {
            s.workspace_sub_tab = HAIR_PAGE;
            let hits = page_hits(&s, &fonts);
            let has = |action| hits.iter().any(|h| h.action == action);
            assert!(Haircut::ALL.iter().all(|&c| has(UiAction::SetHaircut(c))));
            assert!(Bangs::ALL.iter().all(|&b| has(UiAction::SetBangs(b))));
            assert!(Sides::ALL.iter().all(|&b| has(UiAction::SetSides(b))));
            assert!(Back::ALL.iter().all(|&b| has(UiAction::SetBack(b))));
            for (id, least) in [
                (Fringe, -1.),
                (Temples, 0.),
                (Length, 0.),
                (Volume, 0.),
                (Wave, 0.),
                (Curl, -1.),
                (Parting, -1.),
                (Chunk, 0.),
                (Point, 0.),
                (Ahoge, 0.),
                (Fade, 0.),
                (Streaks, 0.),
            ] {
                let action = UiAction::SetSlider(SliderId::Hair(id), least, 1.);
                assert!(has(action), "{id:?}");
            }
            // The same dyes and sliders serve the hair and its ends.
            for (tips, tint) in [(false, Tint::Hair), (true, Tint::Tips)] {
                s.edit_tips = tips;
                let hits = page_hits(&s, &fonts);
                let has = |action| hits.iter().any(|h| h.action == action);
                assert!(has(UiAction::EditTint(Tint::Hair)));
                assert!(has(UiAction::EditTint(Tint::Tips)));
                for i in 0..HairDesign::DYES.len() as u8 {
                    assert!(has(UiAction::SetTint(tint, i)));
                }
                for (channel, most) in [
                    (Channel::Hue, 360.),
                    (Channel::Saturation, 1.),
                    (Channel::Value, 1.),
                ] {
                    let id = SliderId::Tint(tint, channel);
                    assert!(has(UiAction::SetSlider(id, 0., most)));
                }
            }
        }
    }

    #[test]
    fn everything_in_the_closet_can_be_put_on_and_dyed() {
        use studio_anatomy::blender_asset::couture::closet::*;
        use ClosetMeasure::*;
        let fonts = StudioFontSet::load_system();
        let mut things = Vec::new();
        things.extend(Top::ALL.iter().map(|&t| Item::Top(t)));
        things.extend(Bottom::ALL.iter().map(|&t| Item::Bottom(t)));
        things.extend(Shoes::ALL.iter().map(|&t| Item::Shoes(t)));
        things.extend(Socks::ALL.iter().map(|&t| Item::Socks(t)));
        things.extend(Headwear::ALL.iter().map(|&t| Item::Hat(t)));
        things.extend(Wrist::ALL.iter().map(|&t| Item::Wrist(t)));
        for mut s in appearance_snaps() {
            s.workspace_sub_tab = CLOSET_PAGE;
            for &part in Dye::ALL {
                s.edit_dye = part;
                let hits = page_hits(&s, &fonts);
                let has = |action| hits.iter().any(|h| h.action == action);
                assert!(things.iter().all(|&item| has(UiAction::Wear(item))));
                assert!(Outfit::ALL
                    .iter()
                    .all(|&kind| has(UiAction::ChooseOutfit(kind))));
                for id in [Fit, Length, Sleeves, Ease, Drop] {
                    let id = SliderId::Closet(id);
                    assert!(has(UiAction::SetSlider(id, -1., 1.)));
                }
                assert!(has(UiAction::ToggleTucked));
                assert!([false, true].iter().all(|&r| has(UiAction::EditHand(r))));
                for &other in Dye::ALL {
                    assert!(has(UiAction::EditTint(Tint::Cloth(other))));
                }
                for i in 0..Closet::FABRICS.len() as u8 {
                    assert!(has(UiAction::SetTint(Tint::Cloth(part), i)));
                }
                for &print in Print::ALL {
                    let top = has(UiAction::Wear(Item::TopPrint(print)));
                    let bottom = has(UiAction::Wear(Item::BottomPrint(print)));
                    assert_eq!(top, matches!(part, Dye::Top | Dye::Trim));
                    assert_eq!(bottom, part == Dye::Bottom);
                }
            }
        }
    }

    #[test]
    fn the_gallery_puts_every_ready_character_one_press_away() {
        let fonts = StudioFontSet::load_system();
        for language in [UiLanguage::Ru, UiLanguage::En] {
            let s = DiegeticSnapshot {
                screen: AppScreen::Presets,
                language,
                ..sample_snap()
            };
            let frame = build_diegetic_ui(&s, Vec3::Z * 1.5, Vec3::ZERO, 1.6, &fonts, 0);
            let hits = &frame.panels[0].hits;
            let has = |action| hits.iter().any(|h| h.action == action);
            assert!(Scheme::ALL.iter().all(|&s| has(UiAction::Illustrate(s))));
            assert!(Outfit::ALL.iter().all(|&kind| has(UiAction::Meet(kind))));
            for id in [
                "female_mira",
                "female_astra",
                "female_camellia",
                "female_hourglass",
                "l1_tall_amp",
                "l2_belly_bust",
                "l2_athlete",
                "l3_expr_wink",
                "l3_look",
            ] {
                assert!(has(UiAction::ApplyPreset(id)), "{id}");
            }
            assert!(has(UiAction::ResetCharacter));
            assert!(has(UiAction::ShowLore(true)));
            for (i, h) in hits.iter().enumerate() {
                assert!(h.uv_max[0] < 1. && h.uv_max[1] < 1.);
                assert!(hits[..i]
                    .iter()
                    .all(|b| (0..2)
                        .any(|k| h.uv_max[k] <= b.uv_min[k] || b.uv_max[k] <= h.uv_min[k])));
            }
        }
    }

    #[test]
    fn lore_is_a_read_only_view_with_a_way_back_in_both_languages() {
        let fonts = StudioFontSet::load_system();
        for language in [UiLanguage::Ru, UiLanguage::En] {
            let mut s = DiegeticSnapshot {
                screen: AppScreen::Presets,
                language,
                ..sample_snap()
            };
            let gallery = compute_diegetic_fingerprints(&s);
            s.show_lore = true;
            assert_ne!(gallery[0], compute_diegetic_fingerprints(&s)[0]);
            let frame = build_diegetic_ui(&s, Vec3::Z * 1.5, Vec3::ZERO, 1.6, &fonts, 0);
            let hits = &frame.panels[0].hits;
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].action, UiAction::ShowLore(false));
        }
    }

    #[test]
    fn illustrated_choices_redraw_the_panel_and_replace_the_dyes() {
        let fonts = StudioFontSet::load_system();
        let mut s = sample_snap();
        s.workspace_tab = WorkspaceLayerTab::L3Appearance;
        s.outfit_style = CausalDeformParams::COUTURE;
        s.hair_style = CausalDeformParams::SCULPTED_HAIR;
        let mut stamp = compute_diegetic_fingerprints(&s)[1];
        for edit in 0..12 {
            match edit {
                0 => s.design.drawn = true,
                1 => s.design.cloth = Scheme::Iris,
                2 => s.design.hair = Scheme::Maple,
                3 => s.design.pattern = Pattern::Cloud,
                4 => s.design.tips = 0.4,
                5 => s.design.teeth = Teeth::Fangs,
                6 => s.hair.wave = 0.4,
                7 => s.hair_color[1] = 0.4,
                8 => s.closet.fit = 0.4,
                9 => s.closet.dyes[2][0] = 0.4,
                10 => s.edit_tips = true,
                _ => s.edit_dye = Dye::Hat,
            }
            let next = compute_diegetic_fingerprints(&s)[1];
            assert_ne!(stamp, next, "edit {edit}");
            stamp = next;
        }
        // Dyes do not reach painted cloth and hair, so palettes take over.
        for painted in [true, false] {
            if !painted {
                (s.outfit_style, s.hair_style) = (1, 2);
            }
            s.wardrobe.painted = painted;
            for sub in [1, 3] {
                s.workspace_sub_tab = sub;
                let frame = build_diegetic_ui(&s, Vec3::Z * 1.5, Vec3::ZERO, 1.6, &fonts, 0);
                let hits = &frame.panels[0].hits;
                let any = |f: fn(&UiAction) -> bool| hits.iter().any(|h| f(&h.action));
                assert_eq!(any(|a| matches!(a, UiAction::SetScheme { .. })), painted);
                let dyed = |a: &UiAction| {
                    matches!(
                        a,
                        UiAction::SetOutfitColorPreset(_) | UiAction::SetHairColorPreset(_)
                    )
                };
                assert_eq!(any(dyed), !painted);
            }
        }
    }

    #[test]
    fn portrait_panel_sliders_and_actions_have_independent_hits() {
        let fonts = StudioFontSet::load_system();
        let mut snap = sample_snap();
        snap.workspace_tab = WorkspaceLayerTab::Face;
        snap.workspace_sub_tab = 6;
        for lang in [UiLanguage::Ru, UiLanguage::En] {
            snap.language = lang;
            let draw = build_diegetic_ui(&snap, Vec3::Z * 1.5, Vec3::ZERO, 1.6, &fonts, 0);
            let panel = &draw.panels[0];
            for action in [
                UiAction::SelectSubTab(6),
                UiAction::AstraFace,
                UiAction::SetRegion(RegionPreset::Canon),
                UiAction::ToggleSoftPhysics,
            ] {
                let h = panel.hits.iter().find(|h| h.action == action).unwrap();
                assert!(h.uv_max[1] < 774. / 840.);
                assert!(panel
                    .hits
                    .iter()
                    .filter(|h| h.is_slider)
                    .all(|s| s.uv_max[1] <= h.uv_min[1] || h.uv_max[1] <= s.uv_min[1]));
            }
            assert_eq!(panel.hits.iter().filter(|h| h.is_slider).count(), 12);
            let sliders: Vec<_> = panel.hits.iter().filter(|h| h.is_slider).collect();
            assert!(sliders
                .windows(2)
                .all(|pair| pair[0].uv_max[1] <= pair[1].uv_min[1]));
            assert!(sliders
                .iter()
                .any(|h| h.action == UiAction::SetSlider(SliderId::PortraitProfile, 0., 1.)));
            let initial = compute_diegetic_fingerprints(&snap)[1];
            snap.portrait.profile = 1. - snap.portrait.profile;
            assert_ne!(compute_diegetic_fingerprints(&snap)[1], initial);
            assert!(panel
                .hits
                .iter()
                .any(|h| h.action == UiAction::SetSlider(SliderId::PortraitOval, 0., 1.)));
            let old = compute_diegetic_fingerprints(&snap)[1];
            snap.portrait.petals = 1. - snap.portrait.petals;
            assert_ne!(compute_diegetic_fingerprints(&snap)[1], old);
        }
    }

    #[test]
    fn developer_scene_controls_are_reachable_and_cache_tracks_the_readout() {
        let fonts = StudioFontSet::load_system();
        let build = |s: &DiegeticSnapshot| {
            build_diegetic_ui(
                s,
                Vec3::new(0.0, 1.0, 3.5),
                Vec3::new(0.0, 0.9, 0.0),
                1.6,
                &fonts,
                0,
            )
        };
        let mut s = sample_snap();
        for screen in [AppScreen::StartMenu, AppScreen::Workspace] {
            s.screen = screen;
            s.workspace_tab = WorkspaceLayerTab::PosePhysics;
            assert!(build(&s).panels[0]
                .hits
                .iter()
                .any(|h| h.action == UiAction::Navigate(AppScreen::Developer)));
        }
        s.screen = AppScreen::Developer;
        let frame = build(&s);
        assert_eq!(frame.panels.len(), 2);
        let mut actions = Vec::new();
        for panel in &frame.panels {
            for (i, h) in panel.hits.iter().enumerate() {
                actions.push(h.action);
                for axis in 0..2 {
                    assert!(
                        0.0 <= h.uv_min[axis]
                            && h.uv_min[axis] < h.uv_max[axis]
                            && h.uv_max[axis] <= 1.0
                    );
                }
                for other in &panel.hits[..i] {
                    assert!((0..2).any(|axis| h.uv_min[axis] >= other.uv_max[axis]
                        || other.uv_min[axis] >= h.uv_max[axis]));
                }
            }
        }
        for action in PhysicsMotionMode::ALL
            .map(UiAction::SetPhysicsMotion)
            .into_iter()
            .chain(BustPreset::ALL.map(UiAction::SetBust))
            .chain((1..=3).map(UiAction::SetHairStyle))
            .chain([
                UiAction::SelectCameraPreset(CameraPresetId::Back),
                UiAction::SelectCameraPreset(CameraPresetId::Face),
                UiAction::PauseScene,
                UiAction::RestartScene,
                UiAction::StepScene,
                UiAction::SlowScene,
                UiAction::ToggleSoftPhysics,
                UiAction::TriggerPhysicsImpulse,
                UiAction::LeaveScene,
            ])
        {
            assert_eq!(actions.iter().filter(|a| **a == action).count(), 1);
        }
        let fp = compute_diegetic_fingerprints(&s);
        let old_style = s.hair_style;
        s.hair_style = 3;
        assert_ne!(fp[1], compute_diegetic_fingerprints(&s)[1]);
        s.hair_style = old_style;
        s.hair_tip_mm = 12.5;
        assert_ne!(fp[2], compute_diegetic_fingerprints(&s)[2]);
        s.hair_tip_mm = 0.0;
        s.tissue_mm[1] = -12.0;
        assert_ne!(fp[2], compute_diegetic_fingerprints(&s)[2]);
        assert_eq!(fp[1], compute_diegetic_fingerprints(&s)[1]);
        s.paused = true;
        assert_ne!(fp[1], compute_diegetic_fingerprints(&s)[1]);
    }

    #[test]
    fn black_underwear_is_selectable_for_women_with_fixed_fabric_colour() {
        let fonts = StudioFontSet::load_system();
        let mut snap = sample_snap();
        snap.workspace_tab = WorkspaceLayerTab::L3Appearance;
        snap.workspace_sub_tab = 1;
        let set = CausalDeformParams::BLACK_UNDERWEAR;
        for (gender, style, selectable, swatches) in [
            (CharacterGender::Female, set, true, false),
            (
                CharacterGender::Female,
                CausalDeformParams::ASTRA,
                true,
                true,
            ),
            (CharacterGender::Female, 1, true, true),
            (CharacterGender::Male, 2, false, true),
        ] {
            snap.gender = gender;
            snap.outfit_style = style;
            let frame = build_diegetic_ui(
                &snap,
                Vec3::new(0.0, 1.0, 3.5),
                Vec3::new(0.0, 0.9, 0.0),
                1.6,
                &fonts,
                0,
            );
            let hits = &frame.panels[0].hits;
            assert_eq!(
                hits.iter()
                    .any(|h| h.action == UiAction::SetOutfitStyle(CausalDeformParams::ASTRA)),
                selectable
            );
            assert_eq!(
                hits.iter()
                    .any(|h| h.action == UiAction::SetOutfitStyle(set)),
                selectable
            );
            assert_eq!(
                hits.iter()
                    .any(|h| matches!(h.action, UiAction::SetOutfitColorPreset(_))),
                swatches
            );
            for i in 0..3 {
                assert!(hits.iter().any(|h| h.action == UiAction::SetOutfitStyle(i)));
            }
        }
    }

    #[test]
    fn clean_mask_skips_textures_but_preserves_layout_and_hits() {
        let fonts = StudioFontSet::load_system();
        let snap = sample_snap();
        let full = build_diegetic_ui(
            &snap,
            Vec3::new(0.0, 1.0, 3.5),
            Vec3::new(0.0, 0.9, 0.0),
            16.0 / 9.0,
            &fonts,
            DIRTY_ALL,
        );
        let layout = build_diegetic_ui(
            &snap,
            Vec3::new(0.0, 1.0, 3.5),
            Vec3::new(0.0, 0.9, 0.0),
            16.0 / 9.0,
            &fonts,
            0,
        );
        assert_eq!(full.texture_updates.len(), 3);
        assert!(layout.texture_updates.is_empty());
        assert_eq!(full.panels.len(), layout.panels.len());
        assert_eq!(full.quads.len(), layout.quads.len());
        assert_eq!(full.solid_vertices.len(), layout.solid_vertices.len());
        assert_eq!(full.solid_indices, layout.solid_indices);
        for (a, b) in full.panels.iter().zip(layout.panels.iter()) {
            assert_eq!(a.hits.len(), b.hits.len());
            assert_eq!(a.model, b.model);
            for (ha, hb) in ha_iter(&a.hits).zip(ha_iter(&b.hits)) {
                assert_eq!(ha.uv_min, hb.uv_min);
                assert_eq!(ha.uv_max, hb.uv_max);
                assert_eq!(ha.action, hb.action);
            }
        }
    }

    fn ha_iter(hits: &[HitRegion]) -> std::slice::Iter<'_, HitRegion> {
        hits.iter()
    }

    #[test]
    fn fps_changes_only_dirty_right_and_top_panels() {
        let s1 = sample_snap();
        let mut s2 = s1.clone();
        s2.fps = 120.0;
        s2.frame_ms = 8.3;
        s2.fps_history.push(120);
        let fp1 = compute_diegetic_fingerprints(&s1);
        let fp2 = compute_diegetic_fingerprints(&s2);
        assert_eq!(fp1[0], fp2[0]); // TEX_MAIN unchanged
        assert_eq!(fp1[1], fp2[1]); // TEX_LEFT unchanged
        assert_ne!(fp1[2], fp2[2]); // TEX_RIGHT updated
        assert_ne!(fp1[3], fp2[3]); // TEX_TOP updated
    }

    #[test]
    fn breathing_repaints_no_panel_but_a_new_height_does() {
        let still = sample_snap();
        let height = |height_m| {
            compute_diegetic_fingerprints(&DiegeticSnapshot {
                height_m,
                ..still.clone()
            })
        };
        assert_eq!(height(1.680), height(1.6815));
        assert_ne!(height(1.68)[1], height(1.69)[1]);
    }

    #[test]
    fn model_config_buttons_have_clean_layout_and_status_dirties_settings_and_presets() {
        let fonts = StudioFontSet::load_system();
        let mut s = sample_snap();
        for lang in [UiLanguage::Ru, UiLanguage::En] {
            s.language = lang;

            // Workspace right panel
            s.screen = AppScreen::Workspace;
            let ws = build_diegetic_ui(&s, Vec3::Z * 3.0, Vec3::ZERO, 1.6, &fonts, 0);
            let right_hits = &ws.panels.iter().find(|p| p.id == 2).unwrap().hits;
            assert!(right_hits
                .iter()
                .any(|h| h.action == UiAction::ExportModelConfig));
            assert!(right_hits
                .iter()
                .any(|h| h.action == UiAction::ImportModelConfig));
            for (i, h) in right_hits.iter().enumerate() {
                assert!(h.uv_max[0] < 1.0 && h.uv_max[1] < 1.0);
                assert!(right_hits[..i]
                    .iter()
                    .all(|b| (0..2)
                        .any(|k| h.uv_max[k] <= b.uv_min[k] || b.uv_max[k] <= h.uv_min[k])));
            }

            // Settings -> ExportScripts
            s.screen = AppScreen::Settings;
            s.settings_tab = SettingsTab::ExportScripts;
            let st = build_diegetic_ui(&s, Vec3::Z * 3.0, Vec3::ZERO, 1.6, &fonts, 0);
            let st_hits = &st.panels.iter().find(|p| p.id == 1).unwrap().hits;
            assert!(st_hits
                .iter()
                .any(|h| h.action == UiAction::ExportModelConfig));
            assert!(st_hits
                .iter()
                .any(|h| h.action == UiAction::ImportModelConfig));
            for (i, h) in st_hits.iter().enumerate() {
                assert!(h.uv_max[0] < 1.0 && h.uv_max[1] < 1.0);
                assert!(st_hits[..i]
                    .iter()
                    .all(|b| (0..2)
                        .any(|k| h.uv_max[k] <= b.uv_min[k] || b.uv_max[k] <= h.uv_min[k])));
            }

            // Presets gallery
            s.screen = AppScreen::Presets;
            s.show_lore = false;
            let pr = build_diegetic_ui(&s, Vec3::Z * 3.0, Vec3::ZERO, 1.6, &fonts, 0);
            let pr_hits = &pr.panels.iter().find(|p| p.id == 1).unwrap().hits;
            assert!(pr_hits
                .iter()
                .any(|h| h.action == UiAction::ImportModelConfig));
            for (i, h) in pr_hits.iter().enumerate() {
                assert!(h.uv_max[0] < 1.0 && h.uv_max[1] < 1.0);
                assert!(pr_hits[..i]
                    .iter()
                    .all(|b| (0..2)
                        .any(|k| h.uv_max[k] <= b.uv_min[k] || b.uv_max[k] <= h.uv_min[k])));
            }
        }

        // Status line dirties main_h on Settings & Presets, not on StartMenu.
        let mut s = sample_snap();
        for (screen, should_dirty) in [
            (AppScreen::StartMenu, false),
            (AppScreen::Settings, true),
            (AppScreen::Presets, true),
        ] {
            s.screen = screen;
            s.status_line = "Alpha".to_owned();
            let before = compute_diegetic_fingerprints(&s)[0];
            s.status_line = "Beta".to_owned();
            let after = compute_diegetic_fingerprints(&s)[0];
            assert_eq!(before != after, should_dirty, "{screen:?}");
        }
    }

    #[test]
    fn all_workspace_tabs_and_subtabs_build_valid_hits_and_dirty_left() {
        let fonts = StudioFontSet::load_system();
        let base = sample_snap();
        let base_fp = compute_diegetic_fingerprints(&base);
        for (tab, max_sub) in [
            (WorkspaceLayerTab::L1Skeleton, 1u8),
            (WorkspaceLayerTab::L2Muscles, 2u8),
            (WorkspaceLayerTab::Face, 5u8),
            (WorkspaceLayerTab::L3Appearance, CLOSET_PAGE),
            (WorkspaceLayerTab::PosePhysics, 1u8),
        ] {
            for sub in 0u8..=max_sub {
                let mut s = base.clone();
                s.workspace_tab = tab;
                s.workspace_sub_tab = sub;
                let frame = build_diegetic_ui(
                    &s,
                    Vec3::new(0.0, 1.0, 3.5),
                    Vec3::new(0.0, 0.9, 0.0),
                    16.0 / 9.0,
                    &fonts,
                    0,
                );
                let left = &frame.panels[0];
                assert!(
                    left.hits.len() >= 10,
                    "expected interactive hits on {tab:?}/{sub}"
                );
                for h in &left.hits {
                    assert!(h.uv_min[0] >= 0.0 && h.uv_max[0] <= 1.01);
                    assert!(h.uv_min[1] >= 0.0 && h.uv_max[1] <= 1.01);
                    assert!(h.uv_max[0] > h.uv_min[0] && h.uv_max[1] > h.uv_min[1]);
                }
            }
        }
        let mut freckle = base.clone();
        freckle.face_detail.freckle_density = 0.72;
        freckle.face.nose_bridge_curve = 0.65;
        assert_ne!(compute_diegetic_fingerprints(&freckle)[1], base_fp[1]);
        let mut expr = base.clone();
        expr.expression_preset = FacialExpressionPreset::Happy;
        assert_ne!(compute_diegetic_fingerprints(&expr)[1], base_fp[1]);
        let mut phys = base;
        phys.physics_motion = PhysicsMotionMode::Bounce;
        assert_ne!(compute_diegetic_fingerprints(&phys)[1], base_fp[1]);
    }
}
