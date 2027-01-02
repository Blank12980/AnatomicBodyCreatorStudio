use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use studio_anatomy::blender_asset::atelier::Motif;
use studio_anatomy::blender_asset::couture::closet::{Closet, Dye, Outfit};
use studio_anatomy::blender_asset::couture::Design;
use studio_anatomy::blender_asset::hair::{HairDesign, Haircut};
use studio_anatomy::{
    apply_face_archetype_preset, build_canonical_skin_mesh, build_hairstyle, build_muscle_specs,
    build_outfit, deform_sculpted_character, evaluate_expression_blush, evaluate_muscles,
    CausalDeformParams, CausalHashes, EvaluatedSculptedCharacter, SculptedCharacterAsset,
    SurfaceTransferProfile,
};
use studio_io::{export_glb_to_path, export_vrm_to_path, ExportCharacterBundle, VrmMetadata};
use studio_math::{
    halton, FrameTelemetry, GpuFaceDetailUniform, GpuGridUniform, GpuMaterialUniform,
    GpuPostUniform, Mat4, Vec3, Vec4, GRID_FLAG_HIDE_GRID, GRID_FLAG_SHOW_M2_QUAD_GUIDES,
    GRID_FLAG_SHOW_REFERENCE_FRAME, MAT_FLAG_ANIME_FACE_SDF, MAT_FLAG_DRAWN_FACE,
    MAT_FLAG_REDUCED_MOTION, MAT_FLAG_TENSION_MAP, MAT_FLAG_TRIAD_MODE, MAT_FLAG_XRAY,
};
use studio_physics::SoftTissuePhysicsConfig;
use studio_render::{
    build_sculpted_stage_mesh, build_stage_render_graph, picking_part_name, OrbitCamera,
    OrthoCameraRig, OrthoViewKind, StudioProceduralAssets, StudioSceneMesh, StudioShaderSources,
};
use studio_rhi::CompiledRenderGraph;
use studio_rhi_dx12::{
    Dx12SurfaceSession, StudioFrameParams, StudioPipelineSources, StudioProceduralTextures,
};
use studio_rig::{evaluate_skeleton, ParamGraph, PoseControls};
use studio_schema::{
    hex_to_linear_rgba, AaMode, AppScreen, AppToTestbenchMessage, CameraPresetId, CharacterGender,
    FaceDetailParams, FacialExpressionPreset, LimbState, PhysicsMotionMode, QualityPreset,
    SettingsTab, StudioOverrideBundle, StudioThemeMode, StudioThemePalette, StyleProfile,
    TestbenchToAppMessage, UiLanguage, UxStage, ViewStageMode, WorkspaceLayerTab,
};
use studio_ui::diegetic::{fitting::ATLAS_PAGE, Tint, HAIR_PAGE};
use studio_ui::{
    build_atelier_loader_overlay, build_diegetic_ui, build_startup_loader_overlay,
    compute_diegetic_fingerprints, ray_intersect_panel, BootStageItem, DiegeticSnapshot,
    InteractivePanel, LoaderTextureCache, LoaderThemeStyle, SliderId, StartupLoaderCache,
    StartupLoaderSnapshot, StudioFontSet, UiAction, TEX_LOADER_EMBLEM, TEX_STARTUP_LOADER_CARD,
};
use tracing::{error, info};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::ipc::{emit_ipc_message, IpcReceiver};
use crate::motion::LiveMotion;

mod assembly;
mod developer;
mod looks;
pub use looks::{parse_view, Subject};
mod hostess;
mod menu;
pub(crate) use menu::Desk;
mod fitting;
mod model_io;
#[cfg(test)]
mod pages;
mod sculpt;
mod styling;

const TELEMETRY_INTERVAL: Duration = Duration::from_millis(250);

pub(crate) const SKIN_LIN_PRESETS: [[f32; 4]; 5] = [
    [0.91, 0.75, 0.65, 1.0],
    [0.80, 0.56, 0.42, 1.0],
    [0.61, 0.34, 0.22, 1.0],
    [0.37, 0.16, 0.09, 1.0],
    [0.15, 0.06, 0.03, 1.0],
];
pub(crate) const HAIR_LIN_PRESETS: [[f32; 4]; 5] = [
    [0.012, 0.016, 0.034, 1.0],
    [0.058, 0.023, 0.016, 1.0],
    [0.52, 0.29, 0.10, 1.0],
    [0.27, 0.03, 0.04, 1.0],
    [0.63, 0.69, 0.81, 1.0],
];
pub(crate) const OUTFIT_LIN_PRESETS: [[f32; 4]; 5] = [
    [0.021, 0.098, 0.150, 1.0],
    [0.027, 0.034, 0.055, 1.0],
    [0.27, 0.037, 0.048, 1.0],
    [0.029, 0.175, 0.093, 1.0],
    [0.67, 0.61, 0.54, 1.0],
];
const LIP_LIN_PRESETS: [[f32; 4]; 5] = [
    [0.66, 0.24, 0.26, 1.0],
    [0.54, 0.11, 0.12, 1.0],
    [0.38, 0.034, 0.052, 1.0],
    [0.49, 0.18, 0.12, 1.0],
    [0.20, 0.023, 0.058, 1.0],
];
const BROW_LIN_PRESETS: [[f32; 4]; 5] = [
    [0.016, 0.012, 0.020, 1.0],
    [0.072, 0.032, 0.019, 1.0],
    [0.27, 0.118, 0.042, 1.0],
    [0.33, 0.064, 0.027, 1.0],
    [0.48, 0.50, 0.56, 1.0],
];

pub(crate) const fn tr<'a>(lang: UiLanguage, ru: &'a str, en: &'a str) -> &'a str {
    match lang {
        UiLanguage::Ru => ru,
        UiLanguage::En => en,
    }
}

/// Frozen snapshot of the completed startup loader used for the smooth fade-out into the live 3D studio.
pub(crate) struct StartupFade {
    pub started_at: Instant,
    pub duration: Duration,
    pub title: String,
    pub subtitle: String,
    pub active_detail: String,
    pub stages: Vec<BootStageItem>,
    pub adapter_name: String,
    pub boot_elapsed_sec: f32,
}

/// Pre-evaluated initial studio payload transferred from background boot threads into [`StudioApp`].
pub(crate) struct BootedPayload {
    pub female_asset: Arc<SculptedCharacterAsset>,
    pub male_asset: Arc<SculptedCharacterAsset>,
    pub overrides: StudioOverrideBundle,
    pub screen: AppScreen,
    pub deform: CausalDeformParams,
    pub desk: Option<menu::Desk>,
    pub hero: EvaluatedSculptedCharacter,
    pub causal: CausalHashes,
    pub scene_mesh: StudioSceneMesh,
    pub pre_atlas: Option<(u32, u32, Arc<[u8]>)>,
    pub gpu: GpuState,
    pub fonts: StudioFontSet,
    pub startup_loader_cache: StartupLoaderCache,
    pub startup_fade: Option<StartupFade>,
    pub ipc_enabled: bool,
    pub start_developer: bool,
    pub window_hint: WindowHint,
    pub outline_px: f32,
    pub light_azimuth_deg: f32,
    pub soft_physics: SoftTissuePhysicsConfig,
    pub last_model_path: Option<PathBuf>,
    pub last_model_dir: Option<PathBuf>,
    pub status_line: String,
}

#[derive(Clone, Copy, Debug)]
pub struct WindowHint {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
}

enum HeavyJobResult {
    Rebuilt {
        hero: Box<EvaluatedSculptedCharacter>,
        twin_male: Option<Box<EvaluatedSculptedCharacter>>,
        scene_mesh: StudioSceneMesh,
    },
    Exported(Result<String, String>),
}

struct ActiveLoader {
    reason: String,
    started_at: Instant,
    min_duration: Duration,
    rx: Receiver<HeavyJobResult>,
    pending: Option<HeavyJobResult>,
}

struct CapturePlan {
    dir: PathBuf,
    step: usize,
    developer_only: bool,
    settle_frames: u32,
}

impl CapturePlan {
    fn advance(&mut self) -> bool {
        self.settle_frames = 0;
        if self.developer_only && self.step >= 19 {
            return false;
        }
        self.step += 1;
        true
    }
}
#[test]
fn developer_capture_stops_after_long_hair_even_on_repeated_exit_events() {
    let mut plan = CapturePlan {
        dir: PathBuf::new(),
        step: 15,
        developer_only: true,
        settle_frames: 4,
    };
    for i in 16..=19 {
        assert!(plan.advance());
        assert_eq!(plan.step, i);
    }
    for _ in 0..2 {
        assert!(!plan.advance());
        assert_eq!(plan.step, 19);
        assert_eq!(plan.settle_frames, 0);
    }
    plan.developer_only = false;
    assert!(plan.advance());
    assert_eq!(plan.step, 20);
}

/// Vertex-only uploads are safe for paused slider edits and live poses if
/// both the index order and the draw ranges still match the last full upload.
#[derive(Default)]
pub(crate) struct UploadedTopology {
    vertices: usize,
    indices: Vec<u32>,
    ranges: Option<studio_rhi::SceneLayerRanges>,
}

impl UploadedTopology {
    fn matches(&self, mesh: &StudioSceneMesh) -> bool {
        self.vertices != 0
            && self.vertices == mesh.vertices.len()
            && self.ranges == mesh.layer_ranges
            && self.indices == mesh.indices
    }

    fn update(
        &mut self,
        session: &mut Dx12SurfaceSession,
        mesh: StudioSceneMesh,
    ) -> Result<(), studio_rhi_dx12::Dx12Error> {
        if self.matches(&mesh) {
            match session.update_scene_vertices_live(&mesh.vertices) {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(e) => error!("Live vertex update failed, retrying with full scene upload: {e}"),
            }
        }
        session.upload_scene_mesh(&mesh.vertices, &mesh.indices, mesh.layer_ranges)?;
        self.vertices = mesh.vertices.len();
        self.indices = mesh.indices;
        self.ranges = mesh.layer_ranges;
        Ok(())
    }
}

pub(crate) struct GpuState {
    pub window: Arc<Window>,
    pub session: Dx12SurfaceSession,
}

pub(crate) fn studio_model(gender: CharacterGender) -> CausalDeformParams {
    let (lip_tint_strength, blush_intensity) = match gender {
        CharacterGender::Female => (0.36, 0.16),
        CharacterGender::Male => (0.18, 0.07),
    };
    CausalDeformParams {
        // Enough depth for the face to have form from the front as well.
        face_detail: FaceDetailParams {
            nose_definition: 0.60,
            face_realism_shading: 0.45,
            lip_tint_strength,
            blush_intensity,
            ..Default::default()
        },
        outfit_style: match gender {
            CharacterGender::Female => CausalDeformParams::BLACK_UNDERWEAR,
            CharacterGender::Male => 1,
        },
        motif: Motif::Round,
        design: Design {
            adult: true,
            ..Default::default()
        },
        ..CausalDeformParams::default()
    }
}

fn canon(gender: CharacterGender) -> CausalDeformParams {
    let index = usize::from(gender == CharacterGender::Male);
    CausalDeformParams {
        hair_style: if index == 0 {
            HairDesign::BOB
        } else {
            HairDesign::CROP
        },
        skin_color_linear: SKIN_LIN_PRESETS[index],
        hair_color_linear: HAIR_LIN_PRESETS[index],
        outfit_color_linear: OUTFIT_LIN_PRESETS[0],
        ..studio_model(gender)
    }
}

pub(crate) fn find_asset_path(file_name: &str) -> Result<PathBuf, String> {
    let mut candidates = vec![
        PathBuf::from("assets").join("characters").join(file_name),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("characters")
            .join(file_name),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets").join("characters").join(file_name));
            candidates.push(
                dir.join("..")
                    .join("assets")
                    .join("characters")
                    .join(file_name),
            );
        }
    }
    for p in candidates {
        if p.exists() {
            return Ok(p);
        }
    }
    Err(format!(
        "Sculpted Blender asset '{file_name}' not found under assets/characters/"
    ))
}

fn export_asset_from_overrides(
    overrides: &StudioOverrideBundle,
    format: &str,
    out_path: &str,
) -> Result<String, String> {
    let mut params = ParamGraph::new_for_style(overrides.rig.style);
    params.gender = overrides.rig.gender;
    params.height_m = overrides.rig.height_m;
    params.shoulder_width_m = overrides.rig.shoulder_width_m;
    params.hip_width_m = overrides.rig.hip_width_m;
    params.waist_m = overrides.rig.waist_m;
    params.clamp_in_place();
    let pose = PoseControls::from_preset_name(&overrides.rig.test_pose);
    let skel = evaluate_skeleton(&params, &pose);
    let muscles = evaluate_muscles(&build_muscle_specs(&skel), &skel, params.muscle_mass);
    let skin = build_canonical_skin_mesh(
        &skel,
        &muscles,
        SurfaceTransferProfile::for_style(overrides.rig.style),
    );
    let hair = build_hairstyle(&skel, overrides.hairstyle);
    let outfit = build_outfit(&skel, overrides.outfit);
    let bundle = ExportCharacterBundle {
        skeleton: &skel,
        skin: &skin,
        hair: Some((&hair.mesh, &hair.chains)),
        outfit: outfit.as_ref().map(|o| &o.mesh),
        meta: VrmMetadata::default(),
        accent_linear: [0.18, 0.50, 0.37, 1.0],
    };
    let path = Path::new(out_path);
    if format.eq_ignore_ascii_case("vrm") {
        let info = export_vrm_to_path(&bundle, path).map_err(|e| e.to_string())?;
        Ok(format!(
            "VRM 1.0: {} ({} B)",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("out.vrm"),
            info.byte_len
        ))
    } else {
        let info = export_glb_to_path(&bundle, path).map_err(|e| e.to_string())?;
        Ok(format!(
            "GLB: {} ({} B)",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("out.glb"),
            info.byte_len
        ))
    }
}

pub struct StudioApp {
    overrides: StudioOverrideBundle,
    ipc_enabled: bool,
    ipc_rx: Option<IpcReceiver>,
    camera: OrbitCamera,
    telemetry: FrameTelemetry,
    compiled_graph: Option<CompiledRenderGraph>,
    gpu: Option<GpuState>,
    fonts: StudioFontSet,
    loader_cache: LoaderTextureCache,

    female_asset: Arc<SculptedCharacterAsset>,
    male_asset: Arc<SculptedCharacterAsset>,
    deform: CausalDeformParams,
    hero: EvaluatedSculptedCharacter,
    twin_male: Option<EvaluatedSculptedCharacter>,
    dirty_mesh: bool,
    dirty_character: bool,

    started_at: Instant,
    last_frame_at: Instant,
    last_telemetry_at: Instant,
    frames_rendered: u64,
    smoke_frames: Option<u64>,
    window_hint: WindowHint,
    capture_plan: Option<CapturePlan>,

    // Diegetic 3D UI state
    screen: AppScreen,
    settings_tab: SettingsTab,
    workspace_tab: WorkspaceLayerTab,
    sub_tabs: [u8; 5],
    view_mode: ViewStageMode,
    language: UiLanguage,
    shadows_enabled: bool,
    ssao_enabled: bool,
    ssr_enabled: bool,
    bloom_enabled: bool,
    dof_enabled: bool,
    oidn_enabled: bool,
    normal_maps_enabled: bool,
    auto_exposure_enabled: bool,
    dust_enabled: bool,
    show_grid: bool,
    show_xray: bool,
    show_tension: bool,
    skin_preset: u8,
    hair_preset: u8,
    outfit_preset: u8,
    lip_color_preset: u8,
    right_hand: bool,
    fitting: fitting::Desk,
    show_lore: bool,
    /// Colours that the hair designer and the closet are mixing.
    edit_tips: bool,
    edit_dye: Dye,
    brow_color_preset: u8,
    light_azimuth_deg: f32,
    outline_px: f32,
    peeler: f32,
    divider: f32,
    last_picked: String,
    status_line: String,
    last_model_dir: Option<PathBuf>,
    last_model_path: Option<PathBuf>,
    modifiers: winit::keyboard::ModifiersState,
    active_loader: Option<ActiveLoader>,
    forced_loader_shot: Option<(f32, String)>,
    startup_fade: Option<StartupFade>,
    startup_loader_cache: StartupLoaderCache,
    taa_frame_index: u32,
    reset_temporal_next: bool,

    // Real-time soft-tissue physics state
    developer: Option<developer::Session>,
    desk: Option<menu::Desk>,
    hostess: hostess::Hostess,
    assembly: assembly::Assembly,
    /// Fingerprints of the edited character as it was set up, without the
    /// movement of the current frame.
    causal: CausalHashes,
    motion: LiveMotion,
    soft_cfg: SoftTissuePhysicsConfig,
    uploaded: UploadedTopology,
    physics_frozen_for_shot: bool,

    // Interaction state
    panels: Vec<InteractivePanel>,
    preview: bool,
    atlas: looks::PaintedAtlas,
    look_sheet: Option<looks::LookSheet>,
    hovered_hit: Option<(u32, usize)>,
    active_slider: Option<(u32, usize, SliderId, f32, f32)>,
    cursor_px: [f32; 2],
    cursor_inside: bool,
    /// The cursor moved since the last frame.
    cursor_stirred: bool,
    orbit_dragging: bool,
    pan_dragging: bool,
    pointer_moved_while_down: bool,
    pending_pick_uv: Option<[f32; 2]>,
    ui_panel_fps: [u64; 4],
    last_ui_fps_tick: u32,
    last_ui_telemetry: (u32, u32, u32), // (fps_rounded, low_1_fps, frame_ms_x10)
    exit_error: Option<String>,
}

impl StudioApp {
    #[must_use]
    pub fn new(
        mut overrides: StudioOverrideBundle,
        has_override_overlay: bool,
        ipc_enabled: bool,
        smoke_frames: Option<u64>,
        capture_dir: Option<PathBuf>,
        window_hint: WindowHint,
    ) -> Self {
        let female_path = find_asset_path("female_canon.abcs").expect("missing female_canon.abcs");
        let male_path = find_asset_path("male_canon.abcs").expect("missing male_canon.abcs");
        // Each of them builds its bones and muscles on load.
        let (female_asset, male_asset) = std::thread::scope(|scope| {
            let male = scope.spawn(|| SculptedCharacterAsset::load_studio(&male_path));
            let female = SculptedCharacterAsset::load_studio(&female_path);
            let male = match male.join() {
                Ok(male) => male,
                Err(panic) => std::panic::resume_unwind(panic),
            };
            (
                Arc::new(female.expect("failed to load female_canon.abcs")),
                Arc::new(male.expect("failed to load male_canon.abcs")),
            )
        });

        let is_automated = has_override_overlay || ipc_enabled;
        let (screen, deform, desk) =
            Self::initial_screen_state(&mut overrides, is_automated, capture_dir.is_none());

        let detail = overrides.render.detail_level;
        let hero = deform_sculpted_character(&female_asset, &deform, detail);
        let causal = desk.as_ref().map_or(hero.causal_hashes, |waiting| {
            deform_sculpted_character(&female_asset, &waiting.deform, detail).causal_hashes
        });
        let mut camera = OrbitCamera::default();
        camera.set_fov_deg(36.0);
        if screen == AppScreen::StartMenu {
            let (yaw, pitch, distance, target) = menu::CAMERA;
            camera.fly_to_custom(yaw, pitch, distance, target, 0.0);
        } else {
            camera.fly_to(overrides.camera_preset, 0.0);
        }
        let compiled_graph = build_stage_render_graph(overrides.isolation.stage_id()).ok();
        let ipc_rx = ipc_enabled.then(IpcReceiver::spawn_stdin_reader);
        let now = Instant::now();
        let capture_plan = capture_dir.map(|dir| CapturePlan {
            dir,
            step: 0,
            developer_only: false,
            settle_frames: 0,
        });

        Self {
            overrides,
            ipc_enabled,
            ipc_rx,
            camera,
            telemetry: FrameTelemetry::default(),
            compiled_graph,
            gpu: None,
            fonts: StudioFontSet::load_system(),
            loader_cache: LoaderTextureCache::default(),
            female_asset,
            male_asset,
            deform,
            hero,
            twin_male: None,
            dirty_mesh: true,
            dirty_character: false,
            started_at: now,
            last_frame_at: now,
            last_telemetry_at: now - TELEMETRY_INTERVAL,
            frames_rendered: 0,
            smoke_frames,
            window_hint,
            screen,
            settings_tab: SettingsTab::Graphics,
            workspace_tab: WorkspaceLayerTab::L1Skeleton,
            sub_tabs: [0; 5],
            view_mode: ViewStageMode::Single,
            language: UiLanguage::Ru,
            shadows_enabled: true,
            ssao_enabled: true,
            ssr_enabled: true,
            bloom_enabled: true,
            dof_enabled: false,
            oidn_enabled: true,
            normal_maps_enabled: true,
            auto_exposure_enabled: true,
            dust_enabled: true,
            show_grid: true,
            show_xray: false,
            show_tension: false,
            skin_preset: 0,
            hair_preset: 0,
            outfit_preset: 0,
            lip_color_preset: 1,
            right_hand: false,
            fitting: Default::default(),
            show_lore: false,
            edit_tips: false,
            edit_dye: Dye::Top,
            brow_color_preset: 0,
            light_azimuth_deg: 32.0,
            outline_px: 1.15,
            peeler: 1.0,
            divider: 0.5,
            last_picked: "—".to_owned(),
            status_line: "Готово · DX12".to_owned(),
            last_model_dir: None,
            last_model_path: None,
            modifiers: winit::keyboard::ModifiersState::empty(),
            active_loader: None,
            forced_loader_shot: None,
            startup_fade: None,
            startup_loader_cache: StartupLoaderCache::default(),
            taa_frame_index: 0,
            reset_temporal_next: true,
            developer: None,
            desk,
            hostess: hostess::Hostess::default(),
            assembly: assembly::Assembly::default(),
            causal,
            motion: LiveMotion::default(),
            soft_cfg: SoftTissuePhysicsConfig::default(),
            uploaded: UploadedTopology::default(),
            physics_frozen_for_shot: capture_plan.is_some(),
            capture_plan,
            panels: Vec::new(),
            preview: false,
            atlas: looks::PaintedAtlas::default(),
            look_sheet: None,
            hovered_hit: None,
            active_slider: None,
            cursor_px: [0.0, 0.0],
            cursor_inside: false,
            cursor_stirred: false,
            orbit_dragging: false,
            pan_dragging: false,
            pointer_moved_while_down: false,
            pending_pick_uv: None,
            ui_panel_fps: [0; 4],
            last_ui_fps_tick: u32::MAX,
            last_ui_telemetry: (0, 0, 0),
            exit_error: None,
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("EventLoop init failed: {e}"))?;
        event_loop
            .run_app(&mut self)
            .map_err(|e| format!("EventLoop run failed: {e}"))?;
        if let Some(err) = self.exit_error {
            Err(err)
        } else {
            Ok(())
        }
    }

    fn active_asset(&self) -> Arc<SculptedCharacterAsset> {
        self.asset(self.overrides.rig.gender)
    }

    fn asset(&self, gender: CharacterGender) -> Arc<SculptedCharacterAsset> {
        match gender {
            CharacterGender::Female => Arc::clone(&self.female_asset),
            CharacterGender::Male => Arc::clone(&self.male_asset),
        }
    }

    /// The scene of this frame, when it differs from the last one. An edit is
    /// built at once. Shapes under a dragged slider and poses in motion come
    /// from the assembly threads, so the picture stays fluid.
    fn next_scene(&mut self, now: Instant, moves: bool) -> Option<StudioSceneMesh> {
        let dragged = self.active_slider.is_some() && self.screen != AppScreen::NewCharacter;
        let edited = self.dirty_character && !dragged;
        if !(edited || self.dirty_mesh || self.active_loader.is_some()) {
            return self.assemble_ahead(now, moves);
        }
        // The last shape of a slider may be among the poses in progress.
        self.dirty_character |= self.assembly.reset();
        if (self.dirty_character || moves) && self.active_loader.is_none() {
            self.rebuild_sync();
        }
        self.dirty_mesh.then(|| {
            build_sculpted_stage_mesh(
                self.view_mode,
                self.screen == AppScreen::NewCharacter,
                &self.hero,
                self.twin_male.as_ref(),
            )
        })
    }

    /// Puts the next finished figure on stage. While the character moves or
    /// changes, passes the current one to the assembly threads.
    fn assemble_ahead(&mut self, now: Instant, moves: bool) -> Option<StudioSceneMesh> {
        let ready = self.assembly.collect(now).and_then(|built| {
            let edited = self.dirty_character;
            if moves || edited {
                let asset = self.active_asset();
                let sent = self.assembly.offer(|| assembly::Order {
                    asset,
                    params: self.deform.clone(),
                    detail: self.overrides.render.detail_level,
                    view: self.view_mode,
                    edited,
                })?;
                self.dirty_character = edited && !sent;
            }
            Ok(built)
        });
        match ready {
            Ok(built) => built.map(|built| {
                self.hero = built.hero;
                self.twin_male = None;
                if built.edited {
                    self.note_fingerprints();
                }
                built.mesh
            }),
            Err(e) => {
                error!("{e}, building in place");
                self.assembly = assembly::Assembly::default();
                self.rebuild_sync();
                None
            }
        }
    }

    fn rebuild_sync(&mut self) {
        let detail = self.overrides.render.detail_level;
        if self.screen == AppScreen::NewCharacter {
            let fp = canon(CharacterGender::Female);
            let mp = canon(CharacterGender::Male);
            self.hero = deform_sculpted_character(&self.female_asset, &fp, detail);
            self.twin_male = Some(deform_sculpted_character(&self.male_asset, &mp, detail));
        } else {
            let asset = self.active_asset();
            self.hero = deform_sculpted_character(&asset, &self.deform, detail);
            self.twin_male = None;
        }
        self.dirty_character = false;
        self.dirty_mesh = true;
        self.note_fingerprints();
    }

    fn note_fingerprints(&mut self) {
        if self.desk.is_none() {
            self.causal = self.hero.causal_hashes;
        }
    }

    fn trigger_heavy_rebuild(&mut self, reason: impl Into<String>) {
        if self.ipc_enabled
            || self.capture_plan.is_some()
            || self.look_sheet.is_some()
            || self.smoke_frames.is_some()
        {
            self.rebuild_sync();
            return;
        }
        let reason = reason.into();
        let female = Arc::clone(&self.female_asset);
        let male = Arc::clone(&self.male_asset);
        let active_gender = self.overrides.rig.gender;
        let screen = self.screen;
        let view_mode = self.view_mode;
        let detail = self.overrides.render.detail_level;
        let deform = self.deform.clone();
        let (tx, rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("studio-dx12-rebuild".to_owned())
            .spawn(move || {
                let (hero, twin_male) = if screen == AppScreen::NewCharacter {
                    let fp = canon(CharacterGender::Female);
                    let mp = canon(CharacterGender::Male);
                    (
                        deform_sculpted_character(&female, &fp, detail),
                        Some(deform_sculpted_character(&male, &mp, detail)),
                    )
                } else {
                    let asset = match active_gender {
                        CharacterGender::Female => &female,
                        CharacterGender::Male => &male,
                    };
                    (deform_sculpted_character(asset, &deform, detail), None)
                };
                let scene_mesh = build_sculpted_stage_mesh(
                    view_mode,
                    screen == AppScreen::NewCharacter,
                    &hero,
                    twin_male.as_ref(),
                );
                let _ = tx.send(HeavyJobResult::Rebuilt {
                    hero: Box::new(hero),
                    twin_male: twin_male.map(Box::new),
                    scene_mesh,
                });
            });
        self.active_loader = Some(ActiveLoader {
            reason,
            started_at: Instant::now(),
            min_duration: Duration::from_millis(620),
            rx,
            pending: None,
        });
    }

    /// Runs an export on its own thread behind the loading screen.
    fn spawn_export(
        &mut self,
        reason: String,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("studio-dx12-export".to_owned())
            .spawn(move || {
                let _ = tx.send(HeavyJobResult::Exported(job()));
            });
        if let Err(e) = worker {
            self.status_line = format!("Ошибка экспорта: {e}");
            return;
        }
        self.active_loader = Some(ActiveLoader {
            reason,
            started_at: Instant::now(),
            min_duration: Duration::from_millis(550),
            rx,
            pending: None,
        });
    }

    fn fly_camera_for_screen(&mut self, screen: AppScreen, instant: bool) {
        let dur = if instant || self.capture_plan.is_some() || self.look_sheet.is_some() {
            0.0
        } else {
            0.48
        };
        self.camera.set_parallax(0.0, 0.0);
        match screen {
            AppScreen::StartMenu => {
                let (yaw, pitch, distance, target) = menu::CAMERA;
                self.camera.fly_to_custom(yaw, pitch, distance, target, dur);
            }
            AppScreen::Settings => {
                self.camera
                    .fly_to_custom(0.18, 0.08, 3.55, Vec3::new(-0.46, 0.88, 0.0), dur);
            }
            AppScreen::NewCharacter => {
                self.camera
                    .fly_to_custom(0.0, 0.07, 4.05, Vec3::new(0.0, 0.90, 0.0), dur);
            }
            AppScreen::Presets => {
                self.camera
                    .fly_to_custom(0.20, 0.09, 3.45, Vec3::new(-0.38, 0.88, 0.0), dur);
            }
            AppScreen::About => {
                self.camera
                    .fly_to_custom(0.22, 0.10, 3.55, Vec3::new(-0.38, 0.88, 0.0), dur);
            }
            AppScreen::Developer => {
                self.camera
                    .fly_to_custom(0.58, 0.05, 3.48, Vec3::new(0.0, 0.94, 0.0), dur);
            }
            AppScreen::Workspace => {
                if self.view_mode == ViewStageMode::Triad {
                    self.camera
                        .fly_to_custom(0.0, 0.08, 6.25, Vec3::new(0.0, 0.92, 0.0), dur);
                } else {
                    self.camera
                        .fly_to_custom(0.16, 0.08, 3.65, Vec3::new(0.0, 0.92, 0.0), dur);
                }
            }
        }
    }

    fn apply_action(&mut self, action: UiAction, norm_u: f32) {
        match action {
            UiAction::Fitting(c) => self.fit_choice(c),
            UiAction::Navigate(AppScreen::Developer) => self.enter_developer(),
            UiAction::LeaveScene => self.leave_developer(),
            UiAction::SetBust(preset) => self.choose_bust(preset),
            UiAction::SetRegion(preset) => self.set_region(preset),
            UiAction::MiraFace => self.whole_face(&CausalDeformParams::mira()),
            UiAction::CamelliaFace => {
                let src = CausalDeformParams::camellia();
                self.deform.head_size = src.head_size;
                self.whole_face(&src);
            }
            UiAction::CamelliaBody => self.camellia_body(),
            UiAction::EditHand(right) => self.right_hand = right,
            UiAction::FocusHand => self.focus_hand(0.32),
            UiAction::SetMotif(motif) => self.choose_motif(motif),
            UiAction::ToggleGarment(piece) => {
                if self.overrides.rig.gender == CharacterGender::Female {
                    self.deform.toggle_piece(piece);
                    self.dirty_character = true;
                }
            }
            UiAction::Illustrate(scheme) => self.illustrate(scheme),
            UiAction::Meet(kind) => self.meet(kind),
            UiAction::ToggleDrawnFace => self.toggle_drawn_face(),
            UiAction::SetTeeth(teeth) => self.set_teeth(teeth),
            UiAction::SetHaircut(cut) => self.design_hair(|d| {
                *d = HairDesign {
                    tip_color: d.tip_color,
                    fade: d.fade,
                    streaks: d.streaks,
                    ..HairDesign::haircut(cut)
                };
            }),
            UiAction::SetBangs(bangs) => self.design_hair(|d| d.bangs = bangs),
            UiAction::SetSides(sides) => self.design_hair(|d| d.sides = sides),
            UiAction::SetBack(back) => self.design_hair(|d| d.back = back),
            UiAction::ChooseOutfit(kind) => self.dress(|c| *c = Closet::outfit(kind)),
            UiAction::Wear(item) => self.wear(item),
            UiAction::ToggleTucked => self.dress(|c| c.tucked = !c.tucked),
            UiAction::EditTint(tint) => self.edit_tint(tint),
            UiAction::SetTint(tint, index) => self.set_tint(tint, index),
            UiAction::TogglePaintedCut => {
                if self.overrides.rig.gender == CharacterGender::Female {
                    self.deform.toggle_cut();
                    self.dirty_character = true;
                }
            }
            UiAction::SetScheme { hair, scheme } => self.choose_scheme(hair, scheme),
            UiAction::SetPattern(pattern) => {
                self.deform.design.pattern = pattern;
                self.dirty_character = true;
            }
            UiAction::SetMetal { hand, silver } => {
                let w = &mut self.deform.wardrobe;
                if hand {
                    w.hands[self.right_hand as usize].silver = silver;
                } else {
                    w.silver = silver;
                }
                self.dirty_character = true;
            }
            UiAction::SetInlay { hand, gem } => {
                let w = &mut self.deform.wardrobe;
                if hand {
                    w.hands[self.right_hand as usize].inlay = gem;
                } else {
                    w.trim = gem;
                }
                self.dirty_character = true;
            }
            UiAction::CamelliaHands => {
                self.deform.wardrobe.hands = CausalDeformParams::camellia().wardrobe.hands;
                self.dirty_character = true;
            }
            UiAction::ToggleRing(d) => {
                let ring =
                    &mut self.deform.wardrobe.hands[self.right_hand as usize].rings[d as usize];
                *ring = !*ring;
                self.dirty_character = true;
            }
            UiAction::TogglePhalanx => {
                let h = &mut self.deform.wardrobe.hands[self.right_hand as usize];
                h.second = !h.second;
                self.dirty_character = true;
            }
            UiAction::TogglePolish => {
                let h = &mut self.deform.wardrobe.hands[self.right_hand as usize];
                h.polish = !h.polish;
                self.dirty_character = true;
            }
            UiAction::ToggleCeremonial => {
                let w = &mut self.deform.wardrobe;
                w.ceremonial = !w.ceremonial;
                self.dirty_character = true;
            }
            UiAction::ToggleBracelet => {
                let h = &mut self.deform.wardrobe.hands[self.right_hand as usize];
                h.bracelet = !h.bracelet;
                self.dirty_character = true;
            }
            UiAction::CopyHand => {
                let i = self.right_hand as usize;
                let hands = &mut self.deform.wardrobe.hands;
                hands[1 - i] = hands[i];
                self.dirty_character = true;
            }
            UiAction::ClearHand => {
                self.deform.wardrobe.hands[self.right_hand as usize] = Default::default();
                self.dirty_character = true;
            }
            UiAction::ExportAssembly => {
                self.export_assembly(std::env::temp_dir().join("anatomic_studio_assembly.glb"));
            }
            UiAction::AstraFace => self.whole_face(&CausalDeformParams::astra()),
            UiAction::FocusSculpt(angle) => self.focus_sculpt(angle),
            UiAction::PauseScene => self.motion.paused = !self.motion.paused,
            UiAction::SlowScene => self.motion.slow = !self.motion.slow,
            UiAction::StepScene => {
                self.motion.paused = true;
                self.advance_motion(1.0 / 60.0);
                self.dirty_character = true;
            }
            UiAction::RestartScene => self.restart_scene(self.motion.mode),
            UiAction::ShowLore(show) => {
                self.show_lore = show && self.screen == AppScreen::Presets;
                self.hovered_hit = None;
            }
            UiAction::Navigate(target) => {
                self.show_lore = false;
                self.leave_developer();
                let prev = self.screen;
                self.recast(prev, target);
                self.screen = target;
                self.hovered_hit = None;
                self.reset_temporal_next = true;
                self.fly_camera_for_screen(target, false);
                if target == AppScreen::NewCharacter || prev == AppScreen::NewCharacter {
                    self.trigger_heavy_rebuild(tr(
                        self.language,
                        "Загрузка канонических моделей F / M...",
                        "Loading sculpted F / M canons...",
                    ));
                } else {
                    self.dirty_mesh = true;
                }
            }
            UiAction::SelectSettingsTab(t) => self.settings_tab = t,
            UiAction::SelectWorkspaceTab(t) => self.workspace_tab = t,
            UiAction::SelectSubTab(idx) => {
                let ti = self.workspace_tab as usize;
                let max_sub = match self.workspace_tab {
                    WorkspaceLayerTab::L3Appearance => ATLAS_PAGE,
                    WorkspaceLayerTab::Face => 6,
                    WorkspaceLayerTab::L2Muscles => 2,
                    _ => 1,
                };
                if ti < self.sub_tabs.len() {
                    self.sub_tabs[ti] = idx.min(max_sub);
                }
            }
            UiAction::SetTheme(m) => {
                self.overrides.theme = m;
                self.reset_temporal_next = true;
            }
            UiAction::SetAccent(a) => {
                self.overrides.accent.preset = a;
                self.overrides.accent.custom_hex = None;
            }
            UiAction::SetLanguage(l) => self.language = l,
            UiAction::SetQuality(q) => {
                let prof = q.pipeline_profile();
                self.overrides.render.quality = q;
                self.overrides.render.aa_mode = q.default_aa(self.overrides.rig.style);
                self.shadows_enabled = q != QualityPreset::Low;
                self.ssao_enabled = prof.gtao_slices > 0;
                self.ssr_enabled = prof.ssr_steps > 0;
                self.bloom_enabled = prof.bloom_levels > 0;
                self.dof_enabled = prof.dof_enabled;
                self.oidn_enabled = prof.oidn_passes > 0;
                self.normal_maps_enabled = prof.normal_maps;
                self.auto_exposure_enabled = prof.auto_exposure;
                self.dust_enabled = prof.dust_count > 0;
                self.reset_temporal_next = true;
                self.trigger_heavy_rebuild(tr(
                    self.language,
                    "Пересборка качества рендера DX12...",
                    "Rebuilding DX12 render quality...",
                ));
            }
            UiAction::SetAaMode(aa) => {
                self.overrides.render.aa_mode = aa;
                self.reset_temporal_next = true;
            }
            UiAction::SetStyle(st) => {
                self.overrides.rig.style = st;
                self.overrides.render.aa_mode = self.overrides.render.quality.default_aa(st);
                self.reset_temporal_next = true;
            }
            UiAction::SetDetail(d) => {
                self.overrides.render.detail_level = d;
                self.reset_temporal_next = true;
                self.trigger_heavy_rebuild(tr(
                    self.language,
                    "Подразделение сетки Catmull-Clark...",
                    "Running Catmull-Clark subdivision...",
                ));
            }
            UiAction::SetViewMode(m) => {
                if m != ViewStageMode::Single {
                    self.show_xray = false;
                }
                self.view_mode = m;
                if let Some(desk) = &mut self.desk {
                    desk.view = m;
                }
                self.reset_temporal_next = true;
                self.fly_camera_for_screen(self.screen, false);
                self.trigger_heavy_rebuild(if m == ViewStageMode::Triad {
                    tr(
                        self.language,
                        "Сборка триады L1 | L2 | L3...",
                        "Building L1 | L2 | L3 triad...",
                    )
                } else {
                    tr(
                        self.language,
                        "Переход в одиночный режим...",
                        "Switching to single hero view...",
                    )
                });
            }
            UiAction::ToggleShadows => self.shadows_enabled = !self.shadows_enabled,
            UiAction::ToggleSsao => self.ssao_enabled = !self.ssao_enabled,
            UiAction::ToggleSsr => self.ssr_enabled = !self.ssr_enabled,
            UiAction::ToggleBloom => self.bloom_enabled = !self.bloom_enabled,
            UiAction::ToggleDof => self.dof_enabled = !self.dof_enabled,
            UiAction::ToggleOidn => self.oidn_enabled = !self.oidn_enabled,
            UiAction::ToggleNormalMaps => self.normal_maps_enabled = !self.normal_maps_enabled,
            UiAction::ToggleAutoExposure => {
                self.auto_exposure_enabled = !self.auto_exposure_enabled
            }
            UiAction::ToggleDust => self.dust_enabled = !self.dust_enabled,
            UiAction::SelectCameraPreset(preset) => {
                self.camera.fly_to(preset, 0.45);
                self.reset_temporal_next = true;
            }
            UiAction::ToggleGrid => self.show_grid = !self.show_grid,
            UiAction::ToggleXray => {
                self.ensure_single();
                self.show_xray = !self.show_xray;
                self.reset_temporal_next = true;
            }
            UiAction::ToggleTension => {
                self.show_tension = !self.show_tension;
                self.reset_temporal_next = true;
            }
            UiAction::SelectLayer(stage) => {
                self.apply_slider_value(SliderId::LayerPeeler, stage.default_peeler());
            }
            UiAction::SelectGender(g) => {
                self.return_to_desk();
                self.fitting.end_preview(&mut self.deform);
                self.motion = LiveMotion::default();
                let mut outfit_style = self.deform.outfit_style;
                if self.overrides.rig.gender != g || self.screen == AppScreen::NewCharacter {
                    outfit_style = match (g, outfit_style) {
                        (CharacterGender::Male, CausalDeformParams::BLACK_UNDERWEAR) => 0,
                        (
                            CharacterGender::Male,
                            CausalDeformParams::ASTRA | CausalDeformParams::COUTURE,
                        ) => 1,
                        (CharacterGender::Female, 0) => CausalDeformParams::BLACK_UNDERWEAR,
                        _ => outfit_style,
                    };
                }
                self.overrides.rig.gender = g;
                // Own hair and clothes fit both figures and come along.
                let own_hair = self.deform.hair_style == CausalDeformParams::DESIGNED_HAIR;
                self.deform = CausalDeformParams {
                    skin_color_linear: SKIN_LIN_PRESETS[usize::from(self.skin_preset).min(4)],
                    hair_style: match g {
                        _ if own_hair => CausalDeformParams::DESIGNED_HAIR,
                        CharacterGender::Male => 1,
                        CharacterGender::Female => 2,
                    },
                    hair_color_linear: if own_hair {
                        self.deform.hair_color_linear
                    } else {
                        HAIR_LIN_PRESETS[usize::from(self.hair_preset).min(4)]
                    },
                    hair: self.deform.hair,
                    closet: self.deform.closet,
                    linea: studio_anatomy::blender_asset::linea::Fitting {
                        look: self.deform.linea.look,
                        prints: self.deform.linea.prints.clone(),
                        ..Default::default()
                    },
                    outfit_style,
                    outfit_color_linear: OUTFIT_LIN_PRESETS[usize::from(self.outfit_preset).min(4)],
                    ..studio_model(g)
                };
                if self.screen == AppScreen::NewCharacter {
                    self.deform = canon(g);
                    self.skin_preset = u8::from(g == CharacterGender::Male);
                    self.hair_preset = self.skin_preset;
                    self.outfit_preset = 0;
                    self.screen = AppScreen::Workspace;
                    self.fly_camera_for_screen(AppScreen::Workspace, false);
                }
                self.trigger_heavy_rebuild(if g == CharacterGender::Male {
                    tr(
                        self.language,
                        "Сборка мужского канона (182 см)...",
                        "Building Male canon (182 cm)...",
                    )
                } else {
                    tr(
                        self.language,
                        "Сборка женского канона (168 см)...",
                        "Building Female canon (168 cm)...",
                    )
                });
            }
            UiAction::SetLimb(slot, st) => {
                if slot < 4 {
                    self.deform.limb_presence[slot] = st;
                    self.dirty_character = true;
                }
            }
            UiAction::SetHairStyle(hs) => self.choose_hair(hs),
            UiAction::SetOutfitStyle(os) => {
                self.deform.choose_outfit(os);
                self.dirty_character = true;
            }
            UiAction::SetSkinPreset(i) => {
                self.skin_preset = i.min(4);
                self.deform.skin_color_linear = SKIN_LIN_PRESETS[self.skin_preset as usize];
                self.dirty_character = true;
            }
            UiAction::SetHairColorPreset(i) => {
                self.hair_preset = i.min(4);
                let [r, g, b, _] = HAIR_LIN_PRESETS[self.hair_preset as usize];
                self.dye(Tint::Hair, [r, g, b]);
            }
            UiAction::SetOutfitColorPreset(i) => {
                self.outfit_preset = i.min(4);
                self.deform.outfit_color_linear = OUTFIT_LIN_PRESETS[self.outfit_preset as usize];
                self.dirty_character = true;
            }
            UiAction::SetExpression(expr) => {
                self.deform.expression_preset = expr;
                self.dirty_character = true;
            }
            UiAction::SetFrecklePattern(pat) => {
                self.deform.face_detail.freckle_pattern = pat;
            }
            UiAction::SetMolePreset(mp) => {
                self.deform.face_detail.mole_preset = mp;
            }
            UiAction::SetFacePreset(preset) => {
                apply_face_archetype_preset(preset, &mut self.deform);
                self.dirty_character = true;
                self.status_line = format!(
                    "{}: {}",
                    tr(self.language, "Лицо", "Face"),
                    preset.label(self.language)
                );
            }
            UiAction::SetLipColorPreset(i) => {
                self.lip_color_preset = i.min(4);
                self.deform.face_detail.lip_color_linear =
                    LIP_LIN_PRESETS[self.lip_color_preset as usize];
            }
            UiAction::SetBrowColorPreset(i) => {
                self.brow_color_preset = i.min(4);
                self.deform.face_detail.brow_color_linear =
                    BROW_LIN_PRESETS[self.brow_color_preset as usize];
                self.dirty_character = true;
            }
            UiAction::FocusFaceCamera(mode) => {
                let fy = if self.hero.eye_world_y.is_finite() && self.hero.eye_world_y > 1.0 {
                    self.hero.eye_world_y
                } else {
                    1.535
                };
                match mode {
                    0 => self.camera.fly_to_custom(
                        0.0,
                        0.02,
                        0.72,
                        Vec3::new(0.0, fy - 0.015, 0.04),
                        0.42,
                    ),
                    1 => self.camera.fly_to_custom(
                        0.42,
                        0.03,
                        0.76,
                        Vec3::new(0.0, fy - 0.015, 0.03),
                        0.42,
                    ),
                    _ => self.camera.fly_to_custom(
                        1.48,
                        0.02,
                        0.74,
                        Vec3::new(0.0, fy - 0.015, 0.02),
                        0.42,
                    ),
                }
                self.reset_temporal_next = true;
            }
            UiAction::ResetFace => {
                self.whole_face(&studio_model(self.overrides.rig.gender));
                self.status_line = tr(
                    self.language,
                    "Лицо сброшено в канон",
                    "Face reset to canon",
                )
                .to_owned();
            }
            UiAction::ToggleSoftPhysics => {
                self.soft_cfg.enabled = !self.soft_cfg.enabled;
                if !self.soft_cfg.enabled {
                    self.deform.face_motion = Default::default();
                }
                if let Some(session) = &self.developer {
                    self.deform.soft_offsets = if self.soft_cfg.enabled {
                        self.motion.hair.sample(&mut self.deform.hair_offsets);
                        session.offsets
                    } else {
                        self.deform.hair_offsets.clear();
                        Default::default()
                    };
                    self.dirty_character = true;
                } else if !self.soft_cfg.enabled {
                    self.motion.reset_physics();
                    self.deform.linea.offsets = Default::default();
                    self.deform.linea.cloth = Vec3::ZERO;
                    self.deform.hair_offsets.clear();
                    self.deform.soft_offsets = Default::default();
                    self.dirty_character = true;
                }
            }
            UiAction::SetPhysicsMotion(mm) if self.developer.is_some() => self.restart_scene(mm),
            UiAction::SetPhysicsMotion(mm) => self.motion.select(mm),
            UiAction::TriggerPhysicsImpulse => {
                self.soft_cfg.enabled = true;
                self.impulse();
                if self.developer.is_some() {
                    return;
                }
                self.status_line = tr(
                    self.language,
                    "Импульс мягких тканей запущен",
                    "Soft-tissue impulse triggered",
                )
                .to_owned();
            }
            UiAction::ApplyPreset(id) => self.apply_preset(id),
            UiAction::ResetCharacter => self.apply_preset("reset"),
            UiAction::ExportModelConfig => self.prompt_export_model_config(),
            UiAction::ImportModelConfig => self.prompt_import_model_config(),
            UiAction::ExportGlb => {
                self.export_figure(std::env::temp_dir().join("anatomic_studio_export.glb"));
            }
            UiAction::ExportVrm => {
                self.export_avatar(std::env::temp_dir().join("anatomic_studio_export.vrm"));
            }
            UiAction::SetSlider(sid, min, max) => {
                let v = min + norm_u.clamp(0.0, 1.0) * (max - min);
                self.apply_slider_value(sid, v);
            }
        }
        self.guard_fitting();
    }

    fn toggle_preview(&mut self) {
        if !matches!(self.screen, AppScreen::Workspace | AppScreen::Developer) {
            return;
        }
        self.preview = !self.preview;
        self.panels.clear();
        self.hovered_hit = None;
        self.active_slider = None;
        self.ui_panel_fps = [0; 4];
    }

    fn ensure_single(&mut self) {
        if self.view_mode != ViewStageMode::Single {
            self.view_mode = ViewStageMode::Single;
            self.fly_camera_for_screen(self.screen, false);
            self.dirty_mesh = true;
        }
    }

    fn apply_slider_value(&mut self, sid: SliderId, v: f32) {
        match sid {
            SliderId::HeightDelta => self.deform.height_delta = v,
            SliderId::ShoulderWidth => self.deform.shoulder_width = v,
            SliderId::RibcageWidth => self.deform.ribcage_width = v,
            SliderId::WaistWidth => self.deform.waist_width = v,
            SliderId::PelvisWidth => self.deform.pelvis_width = v,
            SliderId::TorsoLength => self.deform.torso_length = v,
            SliderId::NeckLength => self.deform.neck_length = v,
            SliderId::ArmLength => self.deform.arm_length = v,
            SliderId::ForearmRatio => self.deform.forearm_ratio = v,
            SliderId::HandSize => self.deform.hand_size = v,
            SliderId::StanceIn => self.deform.stance_in = v,
            SliderId::LimbTaper => self.deform.limb_taper = v,
            SliderId::LegLength => self.deform.leg_length = v,
            SliderId::ThighShinRatio => self.deform.thigh_shin_ratio = v,
            SliderId::HeadSize => self.deform.head_size = v,
            SliderId::HeadWidth => self.deform.head_width = v,
            SliderId::HeadElongation => self.deform.head_elongation = v,
            SliderId::JawWidth => self.deform.jaw_width = v,
            SliderId::ChinLength => self.deform.chin_length = v,
            SliderId::FootSize => self.deform.foot_size = v,
            SliderId::ShoulderAbd => self.deform.shoulder_abduction_deg = v,
            SliderId::ElbowFlex => self.deform.elbow_flex_deg = v,
            SliderId::SpineArch => self.deform.spine_arch_deg = v,
            SliderId::HipTilt => self.deform.hip_tilt_deg = v,
            SliderId::TorsoLean => self.deform.torso_lean_deg = v,
            SliderId::HeadYaw => self.deform.head_yaw_deg = v,
            SliderId::HeadPitch => self.deform.head_pitch_deg = v,
            SliderId::MuscleMass => self.deform.muscle_mass = v,
            SliderId::ChestMuscle => self.deform.chest_muscle = v,
            SliderId::ArmMuscle => self.deform.arm_muscle = v,
            SliderId::CoreMuscle => self.deform.core_muscle = v,
            SliderId::BackMuscle => self.deform.back_muscle = v,
            SliderId::LegMuscle => self.deform.leg_muscle = v,
            SliderId::GluteMuscle => self.deform.glute_muscle = v,
            SliderId::BellySize => self.deform.belly_size = v,
            SliderId::WaistFat => self.deform.waist_fat = v,
            SliderId::ThighFat => self.deform.thigh_fat = v,
            SliderId::ArmFat => self.deform.arm_fat = v,
            SliderId::BustSize => self.deform.bust_size = v,
            SliderId::BustFullness => self.deform.bust_fullness = v,
            SliderId::BustPtosis => self.deform.bust_ptosis = v,
            SliderId::BustSeparation => self.deform.bust_separation = v,
            SliderId::BustHeight => self.deform.bust_height = v,
            SliderId::BustBaseWidth => self.deform.bust_base_width = v,
            SliderId::BustLowerFullness => self.deform.bust_lower_fullness = v,
            SliderId::BustTail => self.deform.bust_tail = v,
            SliderId::BustAsymmetry => self.deform.bust_asymmetry = v,
            SliderId::BustFirmness => self.deform.bust_firmness = v,
            SliderId::GluteVolume => self.deform.glute_volume = v,
            SliderId::GluteLift => self.deform.glute_lift = v,
            SliderId::GluteWidth => self.deform.glute_width = v,
            SliderId::GluteUpperFullness => self.deform.glute_upper_fullness = v,
            SliderId::GluteFold => self.deform.glute_fold = v,
            SliderId::HipRoundness => self.deform.hip_roundness = v,
            SliderId::BodyFat => self.deform.body_fat = v,
            SliderId::SkinThickness => self.deform.skin_thickness_mm = v,
            SliderId::SkinSmoothness => self.deform.skin_smoothness = v,
            SliderId::EyeHue => self.deform.eye_hue_deg = v,
            SliderId::ExprIntensity => self.deform.expression_intensity = v,
            SliderId::BlinkWeight => self.deform.blink_weight = v,
            SliderId::JawOpen => self.deform.jaw_open = v,
            SliderId::EyeYaw => self.deform.eye_yaw_deg = v,
            SliderId::EyePitch => self.deform.eye_pitch_deg = v,
            SliderId::ForeheadHeight => self.deform.face.forehead_height = v,
            SliderId::BrowRidge => self.deform.face.brow_ridge = v,
            SliderId::CheekboneProminence => self.deform.face.cheekbone_prominence = v,
            SliderId::CheekboneHeight => self.deform.face.cheekbone_height = v,
            SliderId::CheekFullness => self.deform.face.cheek_fullness = v,
            SliderId::JawAngle => self.deform.face.jaw_angle = v,
            SliderId::ChinWidth => self.deform.face.chin_width = v,
            SliderId::ChinProjection => self.deform.face.chin_projection = v,
            SliderId::NoseLength => self.deform.face.nose_length = v,
            SliderId::NoseProjection => self.deform.face.nose_projection = v,
            SliderId::NoseBridgeHeight => self.deform.face.nose_bridge_height = v,
            SliderId::NoseBridgeWidth => self.deform.face.nose_bridge_width = v,
            SliderId::NoseBridgeCurve => self.deform.face.nose_bridge_curve = v,
            SliderId::NoseTipSize => self.deform.face.nose_tip_size = v,
            SliderId::NoseTipUpturn => self.deform.face.nose_tip_upturn = v,
            SliderId::NoseWidth => self.deform.face.nose_width = v,
            SliderId::NostrilFlare => self.deform.face.nostril_flare = v,
            SliderId::NostrilHeight => self.deform.face.nostril_height = v,
            SliderId::NoseAsymmetry => self.deform.face.nose_asymmetry = v,
            SliderId::EyeSize => self.deform.face.eye_size = v,
            SliderId::EyeSpacing => self.deform.face.eye_spacing = v,
            SliderId::EyeHeight => self.deform.face.eye_height = v,
            SliderId::EyeDepth => self.deform.face.eye_depth = v,
            SliderId::EyeSlant => self.deform.face.eye_slant = v,
            SliderId::EyeOpenness => self.deform.face.eye_openness = v,
            SliderId::EyelidHood => self.deform.face.eyelid_hood = v,
            SliderId::IrisSize => self.deform.face.iris_size = v,
            SliderId::PupilSize => self.deform.face.pupil_size = v,
            SliderId::BrowHeight => self.deform.face.brow_height = v,
            SliderId::BrowArch => self.deform.face.brow_arch = v,
            SliderId::BrowTilt => self.deform.face.brow_tilt = v,
            SliderId::BrowThickness => self.deform.face.brow_thickness = v,
            SliderId::BrowSpacing => self.deform.face.brow_spacing = v,
            SliderId::BrowLength => self.deform.face.brow_length = v,
            SliderId::MouthWidth => self.deform.face.mouth_width = v,
            SliderId::MouthHeight => self.deform.face.mouth_height = v,
            SliderId::MouthProtrusion => self.deform.face.mouth_protrusion = v,
            SliderId::UpperLipFullness => self.deform.face.upper_lip_fullness = v,
            SliderId::LowerLipFullness => self.deform.face.lower_lip_fullness = v,
            SliderId::LipCupidsBow => self.deform.face.lip_cupids_bow = v,
            SliderId::MouthCorners => self.deform.face.mouth_corners = v,
            SliderId::EarSize => self.deform.face.ear_size = v,
            SliderId::EarFlare => self.deform.face.ear_flare = v,
            SliderId::EarPointed => self.deform.face.ear_pointed = v,
            // Pure shader detail sliders: instant 120+ FPS updates with zero CPU mesh rebuild!
            SliderId::FreckleDensity => {
                self.deform.face_detail.freckle_density = v;
                return;
            }
            SliderId::FreckleIntensity => {
                self.deform.face_detail.freckle_intensity = v;
                return;
            }
            SliderId::FreckleSize => {
                self.deform.face_detail.freckle_size = v;
                return;
            }
            SliderId::FreckleSpread => {
                self.deform.face_detail.freckle_spread = v;
                return;
            }
            SliderId::FreckleWarmth => {
                self.deform.face_detail.freckle_warmth = v;
                return;
            }
            SliderId::FreckleSeed => {
                self.deform.face_detail.freckle_seed = v;
                return;
            }
            SliderId::MoleIntensity => {
                self.deform.face_detail.mole_intensity = v;
                return;
            }
            SliderId::BlushIntensity => {
                self.deform.face_detail.blush_intensity = v;
                return;
            }
            SliderId::NoseBlush => {
                self.deform.face_detail.nose_blush = v;
                return;
            }
            SliderId::UnderEyeShade => {
                self.deform.face_detail.under_eye_shade = v;
                return;
            }
            SliderId::FacePoreDetail => {
                self.deform.face_detail.face_pore_detail = v;
                return;
            }
            SliderId::LipTintStrength => {
                self.deform.face_detail.lip_tint_strength = v;
                return;
            }
            SliderId::LipGloss => {
                self.deform.face_detail.lip_gloss = v;
                return;
            }
            SliderId::NoseDefinition => {
                self.deform.face_detail.nose_definition = v;
                return;
            }
            SliderId::PortraitCompact => self.deform.portrait.compact = v,
            SliderId::PortraitProfile => self.deform.portrait.profile = v,
            SliderId::PortraitOval => self.deform.portrait.oval = v,
            SliderId::PortraitTaper => self.deform.portrait.taper = v,
            SliderId::PortraitRoundEyes => self.deform.portrait.round_eyes = v,
            SliderId::PortraitRelief => self.deform.portrait.relief = v,
            SliderId::PortraitPetals => self.deform.portrait.petals = v,
            SliderId::Hem => self.deform.wardrobe.hem = v,
            SliderId::Tails => self.deform.wardrobe.tails = v,
            SliderId::Flare => self.deform.wardrobe.flare = v,
            SliderId::HairTips => self.deform.design.tips = v,
            SliderId::FingerCurl => self.deform.finger_curl[self.right_hand as usize] = v,
            SliderId::BandWidth => self.deform.wardrobe.hands[self.right_hand as usize].band = v,
            SliderId::BandPosition => {
                self.deform.wardrobe.hands[self.right_hand as usize].position = v
            }
            SliderId::GemSize => self.deform.wardrobe.hands[self.right_hand as usize].gem = v,
            SliderId::PortraitMotion => self.deform.portrait.motion = v,
            SliderId::Hair(measure) => self.shape_hair(measure, v),
            SliderId::Closet(measure) => self.tailor(measure, v),
            SliderId::Fitting(m) => self.fit_measure(m, v),
            SliderId::Tint(tint, channel) => self.mix_tint(tint, channel, v),
            SliderId::FaceRealismShading => {
                self.deform.face_detail.face_realism_shading = v;
                return;
            }
            SliderId::EyeHeterochromia => self.deform.face_detail.eye_heterochromia_deg = v,
            SliderId::EyeSaturation => self.deform.face_detail.eye_saturation = v,
            SliderId::SoftStiffness => {
                self.soft_cfg.stiffness = v;
                return;
            }
            SliderId::SoftDamping => {
                self.soft_cfg.damping = v;
                return;
            }
            SliderId::SoftGravity => {
                self.soft_cfg.gravity_scale = v;
                return;
            }
            SliderId::SoftJiggle => {
                self.soft_cfg.jiggle_scale = v;
                return;
            }
            SliderId::Divider => {
                self.divider = v.clamp(0.25, 0.75);
                self.reset_temporal_next = true;
                return;
            }
            SliderId::LayerPeeler => {
                self.ensure_single();
                self.peeler = v.clamp(0.0, 1.0);
                self.reset_temporal_next = true;
                return;
            }
            SliderId::OutlinePx => {
                self.outline_px = v.clamp(0.0, 2.8);
                return;
            }
            SliderId::LightAzimuth => {
                self.light_azimuth_deg = v.clamp(-180.0, 180.0);
                return;
            }
        }
        self.guard_fitting();
        self.dirty_character = true;
    }

    fn apply_preset(&mut self, id: &str) {
        self.return_to_desk();
        self.motion = LiveMotion::default();
        self.show_xray = false;
        self.show_tension = false;
        self.peeler = 1.0;
        self.divider = 0.5;
        if id == "female_hourglass" {
            self.overrides.rig.gender = CharacterGender::Female;
        }
        self.deform = CausalDeformParams {
            hair_style: if self.overrides.rig.gender == CharacterGender::Male {
                1
            } else {
                2
            },
            hair_color_linear: HAIR_LIN_PRESETS[0],
            skin_color_linear: SKIN_LIN_PRESETS[0],
            outfit_color_linear: OUTFIT_LIN_PRESETS[0],
            ..studio_model(self.overrides.rig.gender)
        };
        let msg = match id {
            "female_camellia" => {
                self.select_mira();
                self.deform = CausalDeformParams::camellia();
                self.right_hand = false;
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = 2;
                tr(
                    self.language,
                    "Камелия · сборка образа",
                    "Camellia · assembling look",
                )
            }
            "female_astra" => {
                self.select_mira();
                self.deform = CausalDeformParams::astra();
                self.hair_preset = 1;
                self.outfit_preset = 1;
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = 1;
                tr(
                    self.language,
                    "Астра · парадный костюм",
                    "Astra · Ceremonial outfit",
                )
            }
            "female_mira" => {
                self.select_mira();
                tr(self.language, "Мира · женский образ", "Mira · female model")
            }
            "female_hourglass" => {
                self.deform.waist_width = -0.08;
                self.deform.pelvis_width = 0.08;
                self.deform.spine_arch_deg = 7.0;
                self.deform.bust_size = 0.80;
                self.deform.bust_fullness = 0.28;
                self.deform.bust_ptosis = 0.12;
                self.deform.bust_separation = -0.10;
                self.deform.glute_volume = 0.85;
                self.deform.glute_lift = 0.38;
                self.deform.glute_width = 0.32;
                self.deform.hip_roundness = 0.35;
                self.deform.thigh_fat = 0.12;
                self.deform.skin_smoothness = 0.88;
                self.deform.hair_style = 3;
                self.deform.hair_color_linear = HAIR_LIN_PRESETS[0];
                self.deform.expression_preset = FacialExpressionPreset::Happy;
                self.deform.expression_intensity = 0.65;
                self.workspace_tab = WorkspaceLayerTab::L2Muscles;
                self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 0;
                self.view_mode = ViewStageMode::Single;
                tr(
                    self.language,
                    "Пресет: Женский песочные часы...",
                    "Preset: Female Hourglass...",
                )
            }
            "l3_expr_wink" => {
                self.deform.expression_preset = FacialExpressionPreset::Wink;
                self.deform.expression_intensity = 1.0;
                self.deform.hair_style = 2;
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = 0;
                self.camera
                    .fly_to_custom(0.08, 0.02, 0.78, Vec3::new(0.0, 1.535, 0.04), 0.42);
                tr(
                    self.language,
                    "Эмоция: Подмигивание + румянец...",
                    "Emotion: Wink & Blush...",
                )
            }
            "l1_tall_amp" => {
                self.deform.height_delta = 0.16;
                self.deform.shoulder_width = 0.25;
                self.deform.ribcage_width = 0.18;
                self.deform.leg_length = 0.16;
                self.deform.jaw_width = 0.22;
                self.deform.foot_size = 0.25;
                self.deform.limb_presence[0] = LimbState::Stump;
                self.deform.limb_presence[3] = LimbState::Stump;
                self.view_mode = ViewStageMode::Triad;
                self.workspace_tab = WorkspaceLayerTab::L1Skeleton;
                self.sub_tabs[WorkspaceLayerTab::L1Skeleton as usize] = 0;
                tr(
                    self.language,
                    "Пресет: L1 Высокий + культи...",
                    "Preset: L1 Tall + Stumps...",
                )
            }
            "l2_belly_bust" => {
                self.deform.belly_size = 1.15;
                self.deform.waist_fat = 0.48;
                self.deform.bust_size = 1.05;
                self.deform.bust_ptosis = 0.25;
                self.deform.glute_volume = 0.80;
                self.deform.body_fat = 0.35;
                self.workspace_tab = WorkspaceLayerTab::L2Muscles;
                self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 0;
                tr(
                    self.language,
                    "Пресет: L2 Пузо + Грудь...",
                    "Preset: L2 Belly + Bust...",
                )
            }
            "l2_athlete" => {
                self.deform.muscle_mass = 0.85;
                self.deform.chest_muscle = 0.72;
                self.deform.arm_muscle = 0.88;
                self.deform.core_muscle = 0.78;
                self.deform.back_muscle = 0.72;
                self.deform.leg_muscle = 0.80;
                self.deform.glute_muscle = 0.65;
                self.deform.elbow_flex_deg = 108.0;
                self.deform.skin_smoothness = 0.18;
                self.workspace_tab = WorkspaceLayerTab::L2Muscles;
                self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 1;
                tr(
                    self.language,
                    "Пресет: L2 Атлет V=const...",
                    "Preset: L2 Athlete V=const...",
                )
            }
            "l3_look" => {
                self.deform.hair = HairDesign {
                    tip_color: HairDesign::DYES[8],
                    fade: 0.45,
                    streaks: 0.18,
                    ..HairDesign::haircut(Haircut::Wolf)
                };
                self.deform.hair_style = CausalDeformParams::DESIGNED_HAIR;
                let [r, g, b] = HairDesign::DYES[6];
                self.deform.hair_color_linear = [r, g, b, 1.0];
                self.deform.eye_hue_deg = 205.0;
                self.deform.choose_closet(Outfit::Street);
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = HAIR_PAGE;
                tr(
                    self.language,
                    "Своя причёска и вещи из гардероба...",
                    "Designed hair and clothes from the closet...",
                )
            }
            _ => tr(
                self.language,
                "Сброс к канону Blender...",
                "Resetting to Blender canon...",
            ),
        };
        self.screen = AppScreen::Workspace;
        self.fly_camera_for_screen(AppScreen::Workspace, false);
        self.trigger_heavy_rebuild(msg);
    }

    fn process_ipc_messages(&mut self, event_loop: &ActiveEventLoop) {
        let Some(rx) = &self.ipc_rx else {
            return;
        };
        for msg in rx.drain_all() {
            match msg {
                TestbenchToAppMessage::ApplyOverrides(bundle) => {
                    self.leave_developer();
                    self.return_to_desk();
                    if self.overrides.rig.gender != bundle.rig.gender {
                        self.motion = LiveMotion::default();
                        self.deform.soft_offsets = Default::default();
                    }
                    self.overrides = *bundle;
                    self.compiled_graph =
                        build_stage_render_graph(self.overrides.isolation.stage_id()).ok();
                    self.peeler = self.overrides.ux_stage.default_peeler();
                    self.show_xray = false;
                    self.reset_temporal_next = true;
                    self.deform.elbow_flex_deg = self.overrides.rig.elbow_flex_deg;
                    self.deform.shoulder_abduction_deg = self.overrides.rig.shoulder_abduction_deg;
                    self.deform.muscle_mass =
                        (self.overrides.anatomy.muscle_volume_scale - 1.0).clamp(-0.5, 1.0);
                    self.rebuild_sync();
                    emit_ipc_message(&AppToTestbenchMessage::OverrideAck {
                        preset_name: self.overrides.preset_name.clone(),
                        isolation: self.overrides.isolation,
                    });
                }
                TestbenchToAppMessage::FlyCamera(preset) => {
                    self.camera.fly_to(preset, 0.35);
                }
                TestbenchToAppMessage::SetTheme(theme) => {
                    self.overrides.theme = theme;
                }
                TestbenchToAppMessage::SelectUxStage(stage) => {
                    self.overrides.ux_stage = stage;
                    self.peeler = stage.default_peeler();
                    self.show_xray = false;
                    self.reset_temporal_next = true;
                }
                TestbenchToAppMessage::ExportAsset {
                    format,
                    output_path,
                } => match export_asset_from_overrides(&self.overrides, &format, &output_path) {
                    Ok(details) => emit_ipc_message(&AppToTestbenchMessage::ExportResult {
                        ok: true,
                        path: output_path,
                        details,
                    }),
                    Err(err) => emit_ipc_message(&AppToTestbenchMessage::ExportResult {
                        ok: false,
                        path: output_path,
                        details: err,
                    }),
                },
                TestbenchToAppMessage::Ping { seq } => {
                    emit_ipc_message(&AppToTestbenchMessage::Pong { seq });
                }
                TestbenchToAppMessage::Shutdown => {
                    emit_ipc_message(&AppToTestbenchMessage::ShuttingDown {
                        frames_rendered: self.frames_rendered,
                    });
                    event_loop.exit();
                }
            }
        }
    }

    fn poll_active_loader(&mut self) {
        let Some(loader) = &mut self.active_loader else {
            return;
        };
        if loader.pending.is_none() {
            if let Ok(res) = loader.rx.try_recv() {
                loader.pending = Some(res);
            }
        }
        if loader.pending.is_some() && loader.started_at.elapsed() >= loader.min_duration {
            let done = self.active_loader.take().expect("checked");
            if let Some(res) = done.pending {
                match res {
                    HeavyJobResult::Rebuilt {
                        hero,
                        twin_male,
                        scene_mesh,
                    } => {
                        self.hero = *hero;
                        self.twin_male = twin_male.map(|b| *b);
                        self.note_fingerprints();
                        if let Some(gpu) = &mut self.gpu {
                            if let Err(e) = self.uploaded.update(&mut gpu.session, scene_mesh) {
                                error!("Mesh upload after rebuild failed: {e}");
                                self.status_line = format!("DX12: {e}");
                                self.dirty_mesh = true;
                                return;
                            }
                            self.dirty_mesh = false;
                        } else {
                            self.dirty_mesh = true;
                        }
                        self.status_line = format!("{} tris · OK", self.hero.total_tris);
                    }
                    HeavyJobResult::Exported(Ok(msg)) => self.status_line = msg,
                    HeavyJobResult::Exported(Err(e)) => self.status_line = format!("Ошибка: {e}"),
                }
            }
        }
    }

    fn cursor_ray(&self, width: f32, height: f32) -> (Vec3, Vec3) {
        let cam_u =
            self.camera
                .build_uniform(width, height, self.started_at.elapsed().as_secs_f32());
        let inv = Mat4::from_cols_array_2d(&cam_u.inv_view_proj);
        let ndc_x = (self.cursor_px[0] / width.max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - (self.cursor_px[1] / height.max(1.0)) * 2.0;
        let near4 = inv * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far4 = inv * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let near = near4.truncate() / near4.w.max(1e-6);
        let far = far4.truncate() / far4.w.max(1e-6);
        (near, (far - near).normalize_or_zero())
    }

    fn hit_test_panels(
        &self,
        width: f32,
        height: f32,
    ) -> Option<(u32, usize, [f32; 2], UiAction, bool)> {
        let (ro, rd) = self.cursor_ray(width, height);
        let mut best: Option<(f32, u32, usize, [f32; 2], UiAction, bool)> = None;
        for panel in &self.panels {
            if let Some((t, uv)) = ray_intersect_panel(ro, rd, panel.model) {
                for (hi, h) in panel.hits.iter().enumerate().rev() {
                    if uv[0] >= h.uv_min[0]
                        && uv[0] <= h.uv_max[0]
                        && uv[1] >= h.uv_min[1]
                        && uv[1] <= h.uv_max[1]
                    {
                        let local_u = (uv[0] - h.uv_min[0]) / (h.uv_max[0] - h.uv_min[0]).max(1e-5);
                        if best.is_none_or(|(bt, ..)| t < bt) {
                            best = Some((t, panel.id, hi, [local_u, uv[1]], h.action, h.is_slider));
                        }
                        break;
                    }
                }
            }
        }
        best.map(|(_, pid, hi, uv, act, isl)| (pid, hi, uv, act, isl))
    }

    fn advance_capture_plan(&mut self, event_loop: &ActiveEventLoop) {
        let Some(plan) = &mut self.capture_plan else {
            return;
        };
        if plan.settle_frames < 4 {
            plan.settle_frames += 1;
            return;
        }
        let shot_name = match plan.step {
            0 => "dx12_01_start_menu.png",
            1 => "dx12_02_female_front_bust.png",
            2 => "dx12_03_female_back_glutes.png",
            3 => "dx12_04_muscles_fat_l2.png",
            4 => "dx12_05_skeleton_l1_triad.png",
            5 => "dx12_06_physics_bounce.png",
            6 => "dx12_07_expr_happy.png",
            7 => "dx12_08_expr_angry.png",
            8 => "dx12_09_expr_surprised.png",
            9 => "dx12_10_expr_wink_shy.png",
            10 => "dx12_11_face_freckles_front.png",
            11 => "dx12_12_face_nose_profile.png",
            12 => "dx12_13_face_aristocrat_34.png",
            13 => "dx12_14_face_elf_34.png",
            14 => "dx12_15_face_male_real_34.png",
            15 => "dx12_16_developer_jump.png",
            16 => "dx12_17_developer_run.png",
            17 => "dx12_18_hair_short.png",
            18 => "dx12_19_hair_bob.png",
            19 => "dx12_20_hair_long.png",
            20 => "dx12_21_mira.png",
            21 => "dx12_22_mira_profile.png",
            22 => "dx12_23_mira_hips.png",
            23 => "dx12_24_mira_face.png",
            24 => "dx12_25_mira_layers.png",
            25 => "dx12_26_mira_tension.png",
            26 => "dx12_27_mira_skeleton.png",
            27 => "dx12_28_mira_rim.png",
            28 => "dx12_29_mira_portrait.png",
            29 => "dx12_30_run_layers.png",
            30 => "dx12_31_canon_female.png",
            31 => "dx12_32_canon_female_turn.png",
            32 => "dx12_33_canon_male.png",
            33 => "dx12_34_canon_male_turn.png",
            34 => "dx12_35_canon_female_ultra.png",
            35 => "dx12_36_canon_male_ultra.png",
            36 => "dx12_37_canon_pair.png",
            37 => "dx12_38_long_front.png",
            38 => "dx12_39_short_turn.png",
            39 => "dx12_40_bob_turn.png",
            40 => "dx12_41_long_profile.png",
            41 => "dx12_42_smile.png",
            42 => "dx12_43_blink.png",
            43 => "dx12_44_astra.png",
            44 => "dx12_45_astra_portrait.png",
            45 => "dx12_46_astra_back.png",
            46 => "dx12_47_astra_detail.png",
            47 => "dx12_48_astra_profile.png",
            48 => "dx12_49_astra_editor.png",
            49 => "dx12_50_astra_menu.png",
            50 => "dx12_51_face_style.png",
            51 => "dx12_52_face_front.png",
            52 => "dx12_53_face_turn.png",
            53 => "dx12_54_face_blink.png",
            54 => "dx12_55_face_gaze.png",
            56 => "dx12_57_camellia.png",
            57 => "dx12_58_look.png",
            58 => "dx12_59_wardrobe.png",
            59 => "dx12_60_hands.png",
            60 => "dx12_61_left.png",
            61 => "dx12_62_right.png",
            62 => "dx12_63_mix.png",
            63 => "dx12_64_star.png",
            64 => "dx12_65_diamond.png",
            65 => "dx12_66_crescent.png",
            66 => "dx12_67_face_shape.png",
            67 => "dx12_68_front_shape.png",
            68 => "dx12_69_profile_shape.png",
            69 => "dx12_70_run_shape.png",
            70 => "dx12_71_camellia_portrait.png",
            71 => "dx12_72_face_profile.png",
            72 => "dx12_73_camellia_pose.png",
            73 => "dx12_74_jump_shape.png",
            74 => "dx12_75_face_turn.png",
            75 => "dx12_76_profile_hair.png",
            76 => "dx12_77_profile_editor.png",
            77 => "dx12_78_profile_expression.png",
            55 => "dx12_56_face_transfer.png",
            _ => {
                event_loop.exit();
                return;
            }
        };
        if let Some(gpu) = &mut self.gpu {
            match gpu.session.capture_backbuffer_rgba8() {
                Ok((w, h, rgba)) => {
                    if let Err(e) = fs::create_dir_all(&plan.dir) {
                        self.exit_error =
                            Some(format!("Create capture folder {}: {e}", plan.dir.display()));
                        event_loop.exit();
                        return;
                    }
                    if plan.step == 56 {
                        if let Err(e) = studio_io::gltf_export::export_assembly_to_path(
                            &self.hero,
                            &plan.dir.join("Camellia.glb"),
                        ) {
                            self.exit_error = Some(format!("Export assembly failed: {e}"));
                            event_loop.exit();
                            return;
                        }
                    }
                    let out = plan.dir.join(shot_name);
                    if let Err(e) = image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8) {
                        self.exit_error = Some(format!("save PNG failed: {e}"));
                        event_loop.exit();
                        return;
                    }
                    info!(file = %out.display(), w, h, "Captured native DX12 screenshot");
                }
                Err(e) => {
                    self.exit_error = Some(format!("DX12 capture failed: {e}"));
                    event_loop.exit();
                    return;
                }
            }
        }

        if !plan.advance() {
            self.capture_plan = None;
            event_loop.exit();
            return;
        }
        self.reset_temporal_next = true;
        self.physics_frozen_for_shot = false;
        let next_step = plan.step;
        match next_step {
            1 => {
                // Female Hourglass sculpted breasts & waist, front-3/4, L2 Body -> Bust & Glutes tab
                self.screen = AppScreen::Workspace;
                self.workspace_tab = WorkspaceLayerTab::L2Muscles;
                self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 0;
                self.view_mode = ViewStageMode::Single;
                self.overrides.theme = StudioThemeMode::Dark;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.rig.gender = CharacterGender::Female;
                self.overrides.render.quality = QualityPreset::High;
                self.overrides.render.aa_mode = AaMode::Smaa1x;
                self.dof_enabled = false;
                self.deform = CausalDeformParams {
                    waist_width: -0.08,
                    pelvis_width: 0.08,
                    spine_arch_deg: 7.0,
                    bust_size: 0.80,
                    bust_fullness: 0.28,
                    bust_ptosis: 0.12,
                    bust_separation: -0.10,
                    glute_volume: 0.85,
                    glute_lift: 0.38,
                    glute_width: 0.32,
                    hip_roundness: 0.35,
                    thigh_fat: 0.12,
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    skin_smoothness: 0.88,
                    hair_style: 2,
                    hair_color_linear: HAIR_LIN_PRESETS[0],
                    expression_preset: FacialExpressionPreset::Happy,
                    expression_intensity: 0.55,
                    ..studio_model(self.overrides.rig.gender)
                };
                self.camera
                    .fly_to_custom(0.32, 0.05, 2.35, Vec3::new(0.0, 1.06, 0.0), 0.0);
                self.motion = LiveMotion::default();
                self.rebuild_sync();
            }
            2 => {
                // Back-3/4 sculpted glutes & hips in Real PBR!
                self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 2;
                self.overrides.rig.style = StyleProfile::Real;
                self.overrides.render.aa_mode = AaMode::Taa;
                self.deform.hair_style = 2;
                self.light_azimuth_deg = 152.0;
                self.camera.fly_to_custom(
                    std::f32::consts::PI - 0.42,
                    0.04,
                    2.35,
                    Vec3::new(0.0, 0.92, 0.0),
                    0.0,
                );
                self.rebuild_sync();
            }
            3 => {
                // L2 Muscles & Fat tab: athletic + belly + regional muscle hypertrophy
                self.light_azimuth_deg = 32.0;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.aa_mode = AaMode::Smaa1x;
                self.workspace_tab = WorkspaceLayerTab::L2Muscles;
                self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 1;
                self.deform = CausalDeformParams {
                    muscle_mass: 0.72,
                    chest_muscle: 0.75,
                    arm_muscle: 0.88,
                    core_muscle: 0.75,
                    back_muscle: 0.65,
                    leg_muscle: 0.72,
                    glute_muscle: 0.65,
                    belly_size: 0.55,
                    waist_fat: 0.25,
                    bust_size: 0.45,
                    glute_volume: 0.55,
                    elbow_flex_deg: 105.0,
                    shoulder_abduction_deg: 14.0,
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    skin_smoothness: 0.22,
                    hair_style: 2,
                    hair_color_linear: HAIR_LIN_PRESETS[0],
                    ..studio_model(self.overrides.rig.gender)
                };
                self.camera
                    .fly_to_custom(0.22, 0.06, 2.75, Vec3::new(0.0, 0.98, 0.0), 0.0);
                self.rebuild_sync();
            }
            4 => {
                // Triad L1 | L2 | L3 showing L1 tall + wide ribcage/pelvis + stumps cascade
                self.view_mode = ViewStageMode::Triad;
                self.workspace_tab = WorkspaceLayerTab::L1Skeleton;
                self.sub_tabs[WorkspaceLayerTab::L1Skeleton as usize] = 0;
                self.overrides.rig.style = StyleProfile::Real;
                self.overrides.render.aa_mode = AaMode::Taa;
                self.deform = CausalDeformParams {
                    height_delta: 0.14,
                    shoulder_width: 0.26,
                    ribcage_width: 0.18,
                    pelvis_width: 0.22,
                    leg_length: 0.14,
                    jaw_width: 0.18,
                    bust_size: 0.65,
                    glute_volume: 0.60,
                    limb_presence: [
                        LimbState::Stump,
                        LimbState::Full,
                        LimbState::Full,
                        LimbState::Stump,
                    ],
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    hair_style: 2,
                    hair_color_linear: HAIR_LIN_PRESETS[0],
                    ..studio_model(self.overrides.rig.gender)
                };
                self.fly_camera_for_screen(AppScreen::Workspace, true);
                self.rebuild_sync();
            }
            5 => {
                // Sample the same jump and solver used by the interactive preview.
                self.view_mode = ViewStageMode::Single;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.aa_mode = AaMode::Smaa1x;
                self.workspace_tab = WorkspaceLayerTab::PosePhysics;
                self.motion = LiveMotion::default();
                self.motion.select(PhysicsMotionMode::Bounce);
                self.deform = CausalDeformParams {
                    waist_width: -0.08,
                    spine_arch_deg: 8.0,
                    bust_size: 0.85,
                    bust_ptosis: 0.15,
                    glute_volume: 0.85,
                    glute_lift: 0.35,
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    skin_smoothness: 0.88,
                    hair_style: 2,
                    hair_color_linear: HAIR_LIN_PRESETS[0],
                    ..studio_model(self.overrides.rig.gender)
                };
                let asset = self.active_asset();
                for _ in 0..41 {
                    self.motion
                        .advance(1.0 / 60.0, &asset, &mut self.deform, &self.soft_cfg);
                }
                self.physics_frozen_for_shot = true;
                self.camera
                    .fly_to_custom(0.30, 0.05, 2.38, Vec3::new(0.0, 1.08, 0.0), 0.0);
                self.rebuild_sync();
            }
            6 => {
                // Portrait Emotion: Happy
                self.motion = LiveMotion::default();
                self.physics_frozen_for_shot = true;
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = 0;
                self.deform = CausalDeformParams {
                    expression_preset: FacialExpressionPreset::Happy,
                    expression_intensity: 1.0,
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    hair_style: 2,
                    hair_color_linear: HAIR_LIN_PRESETS[0],
                    ..studio_model(self.overrides.rig.gender)
                };
                self.camera
                    .fly_to_custom(0.08, 0.02, 0.88, Vec3::new(0.0, 1.535, 0.04), 0.0);
                self.rebuild_sync();
            }
            7 => {
                // Portrait Emotion: Angry
                self.deform.expression_preset = FacialExpressionPreset::Angry;
                self.deform.expression_intensity = 1.0;
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
            }
            8 => {
                // Portrait Emotion: Surprised
                self.deform.expression_preset = FacialExpressionPreset::Surprised;
                self.deform.expression_intensity = 1.0;
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
            }
            9 => {
                // Portrait Emotion: Wink + Blush
                self.deform.expression_preset = FacialExpressionPreset::Wink;
                self.deform.expression_intensity = 1.0;
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
            }
            10 => {
                // Female Sun-Kissed Freckles + Upturned Button Nose + Lip Gloss (Face -> Freckles)
                self.overrides.rig.gender = CharacterGender::Female;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.aa_mode = AaMode::Smaa1x;
                self.workspace_tab = WorkspaceLayerTab::Face;
                self.sub_tabs[WorkspaceLayerTab::Face as usize] = 4;
                self.light_azimuth_deg = 28.0;
                self.deform = CausalDeformParams {
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    hair_style: 2,
                    hair_color_linear: HAIR_LIN_PRESETS[0],
                    expression_preset: FacialExpressionPreset::Happy,
                    expression_intensity: 0.35,
                    ..studio_model(self.overrides.rig.gender)
                };
                apply_face_archetype_preset(
                    studio_schema::FaceArchetypePreset::SunKissedFreckles,
                    &mut self.deform,
                );
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
                let fy = self.hero.eye_world_y;
                self.camera
                    .fly_to_custom(0.08, 0.02, 0.72, Vec3::new(0.0, fy - 0.015, 0.04), 0.0);
            }
            11 => {
                // Female Aristocrat Aquiline Dorsal Hump Nose + Beauty Mark (Side Profile, Real PBR)
                self.overrides.rig.gender = CharacterGender::Female;
                self.overrides.rig.style = StyleProfile::Real;
                self.overrides.render.aa_mode = AaMode::Taa;
                self.workspace_tab = WorkspaceLayerTab::Face;
                self.sub_tabs[WorkspaceLayerTab::Face as usize] = 1;
                self.light_azimuth_deg = 62.0;
                self.deform = CausalDeformParams {
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    hair_style: 0,
                    hair_color_linear: HAIR_LIN_PRESETS[1],
                    ..studio_model(self.overrides.rig.gender)
                };
                apply_face_archetype_preset(
                    studio_schema::FaceArchetypePreset::Aristocrat,
                    &mut self.deform,
                );
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
                let fy = self.hero.eye_world_y;
                self.camera
                    .fly_to_custom(1.42, 0.00, 0.74, Vec3::new(0.0, fy - 0.015, 0.02), 0.0);
            }
            12 => {
                // Same Aristocrat in 3/4 portrait, Real PBR
                self.light_azimuth_deg = 32.0;
                self.deform.hair_style = 2;
                self.workspace_tab = WorkspaceLayerTab::Face;
                self.sub_tabs[WorkspaceLayerTab::Face as usize] = 0;
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
                let fy = self.hero.eye_world_y;
                self.camera
                    .fly_to_custom(0.38, 0.03, 0.76, Vec3::new(0.0, fy - 0.015, 0.03), 0.0);
            }
            13 => {
                // Female High Elf (Pointed Ears + Heterochromia + Arched Brows, Anime NPR)
                self.overrides.rig.gender = CharacterGender::Female;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.aa_mode = AaMode::Smaa1x;
                self.workspace_tab = WorkspaceLayerTab::Face;
                self.sub_tabs[WorkspaceLayerTab::Face as usize] = 5;
                self.light_azimuth_deg = 34.0;
                self.deform = CausalDeformParams {
                    skin_color_linear: SKIN_LIN_PRESETS[0],
                    hair_style: 0,
                    hair_color_linear: HAIR_LIN_PRESETS[4],
                    ..studio_model(self.overrides.rig.gender)
                };
                apply_face_archetype_preset(
                    studio_schema::FaceArchetypePreset::HighElf,
                    &mut self.deform,
                );
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
                let fy = self.hero.eye_world_y;
                self.camera
                    .fly_to_custom(0.46, 0.04, 0.76, Vec3::new(0.0, fy - 0.012, 0.02), 0.0);
            }
            14 => {
                // Male Sculpted Real Face + Nose Bridge + Brow Ridge + Subtle Freckles (Real PBR)
                self.overrides.rig.gender = CharacterGender::Male;
                self.overrides.rig.style = StyleProfile::Real;
                self.overrides.render.aa_mode = AaMode::Taa;
                self.workspace_tab = WorkspaceLayerTab::Face;
                self.sub_tabs[WorkspaceLayerTab::Face as usize] = 2;
                self.light_azimuth_deg = 42.0;
                self.deform = CausalDeformParams {
                    skin_color_linear: SKIN_LIN_PRESETS[1],
                    hair_style: 1,
                    hair_color_linear: HAIR_LIN_PRESETS[1],
                    ..studio_model(self.overrides.rig.gender)
                };
                apply_face_archetype_preset(
                    studio_schema::FaceArchetypePreset::SculptedReal,
                    &mut self.deform,
                );
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
                let fy = self.hero.eye_world_y;
                self.camera
                    .fly_to_custom(0.36, 0.03, 0.78, Vec3::new(0.0, fy - 0.015, 0.03), 0.0);
            }
            15 => self.open_motion_capture(false),
            16 => {
                self.restart_scene(PhysicsMotionMode::Run);
                self.camera
                    .fly_to_custom(1.12, 0.045, 3.1, Vec3::new(0.0, 0.88, 0.0), 0.0);
                self.freeze_developer_frame(51);
            }
            17..=19 => {
                self.choose_hair((next_step - 16) as u8);
                self.restart_scene(PhysicsMotionMode::SpinTurn);
                self.freeze_developer_frame(118);
                if next_step == 19 {
                    self.camera
                        .fly_to_custom(2.81, 0.045, 1.30, Vec3::new(0.0, 1.35, -0.06), 0.0);
                } else {
                    self.camera.fly_to_custom(
                        if next_step == 17 { 0.24 } else { 1.04 },
                        0.045,
                        1.04,
                        Vec3::new(0.0, 1.50, 0.0),
                        0.0,
                    );
                }
            }
            20..=23 => {
                self.physics_frozen_for_shot = true;
                match next_step {
                    20 => {
                        self.leave_developer();
                        self.light_azimuth_deg = 26.0;
                        self.apply_preset("female_mira");
                    }
                    21 => self.focus_sculpt(2),
                    22 => {
                        self.light_azimuth_deg = 145.0;
                        self.apply_action(UiAction::SelectSubTab(2), 0.0);
                        self.focus_sculpt(1);
                    }
                    _ => {
                        self.light_azimuth_deg = 25.0;
                        self.workspace_tab = WorkspaceLayerTab::Face;
                        self.sub_tabs[WorkspaceLayerTab::Face as usize] = 2;
                        self.camera.fly_to_custom(
                            0.17,
                            0.02,
                            0.76,
                            Vec3::new(0.0, self.hero.eye_world_y - 0.012, 0.04),
                            0.0,
                        );
                    }
                }
            }
            24..=27 => {
                self.physics_frozen_for_shot = true;
                match next_step {
                    24 => {
                        self.workspace_tab = WorkspaceLayerTab::L2Muscles;
                        self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 1;
                        self.apply_slider_value(SliderId::ElbowFlex, 106.0);
                        self.apply_slider_value(SliderId::ShoulderAbd, 8.0);
                        self.apply_action(UiAction::ToggleXray, 0.0);
                        self.camera
                            .fly_to_custom(0.0, 0.04, 3.70, Vec3::new(0.0, 0.88, 0.0), 0.0);
                    }
                    25 => {
                        self.apply_action(UiAction::ToggleTension, 0.0);
                        self.apply_slider_value(SliderId::Divider, 0.50);
                        self.camera
                            .fly_to_custom(0.04, 0.05, 2.60, Vec3::new(0.0, 1.14, 0.0), 0.0);
                    }
                    26 => {
                        self.apply_action(
                            UiAction::SelectLayer(studio_schema::UxStage::Muscles3),
                            0.0,
                        );
                        self.apply_slider_value(SliderId::Divider, 0.50);
                    }
                    _ => {
                        self.apply_preset("female_mira");
                        self.apply_slider_value(SliderId::LightAzimuth, -73.0);
                        self.camera.fly_to_custom(
                            -0.51,
                            0.045,
                            1.17,
                            Vec3::new(0.0, self.hero.eye_world_y - 0.088, 0.04),
                            0.0,
                        );
                    }
                }
            }
            28 => {
                self.physics_frozen_for_shot = true;
                self.toggle_preview();
                self.apply_slider_value(SliderId::LightAzimuth, 46.0);
                self.camera.fly_to_custom(
                    0.30,
                    0.045,
                    0.83,
                    Vec3::new(0.0, self.hero.eye_world_y - 0.022, 0.04),
                    0.0,
                );
            }
            29 => {
                self.physics_frozen_for_shot = true;
                self.restart_scene(PhysicsMotionMode::Run);
                for _ in 0..40 {
                    self.advance_motion(1.0 / 60.0);
                }
                self.apply_action(UiAction::ToggleXray, 0.0);
                self.apply_action(UiAction::ToggleTension, 0.0);
                self.camera
                    .fly_to_custom(0.26, 0.02, 3.03, Vec3::new(0.0, 0.88, 0.0), 0.0);
            }
            30..=35 => {
                self.physics_frozen_for_shot = true;
                self.motion = LiveMotion::default();
                self.show_xray = false;
                self.show_tension = false;
                self.peeler = 1.0;
                let male = matches!(next_step, 32 | 33 | 35);
                let gender = if male {
                    CharacterGender::Male
                } else {
                    CharacterGender::Female
                };
                self.overrides.rig.gender = gender;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.detail_level = if next_step >= 34 {
                    studio_schema::MeshDetailLevel::Ultra
                } else {
                    studio_schema::MeshDetailLevel::Standard
                };
                self.deform = canon(gender);
                self.rebuild_sync();
                let eye = self.hero.eye_world_y;
                let (yaw, distance, focus, azimuth) = match next_step {
                    31 | 33 => (-0.68, 1.36, eye - 0.235, -59.0),
                    34 | 35 => (0.63, 0.54, eye - 0.012, 64.0),
                    _ => (0.08, 0.55, eye - 0.012, 36.0),
                };
                self.light_azimuth_deg = azimuth;
                self.camera
                    .fly_to_custom(yaw, 0.02, distance, Vec3::new(0.0, focus, 0.04), 0.0);
            }
            36 => {
                self.physics_frozen_for_shot = true;
                self.light_azimuth_deg = 36.0;
                self.overrides.render.detail_level = studio_schema::MeshDetailLevel::Standard;
                if self.preview {
                    self.toggle_preview();
                }
                self.apply_action(UiAction::Navigate(AppScreen::NewCharacter), 0.0);
            }
            56..=77 => {
                use studio_anatomy::blender_asset::atelier::Garment;
                self.screen = AppScreen::Workspace;
                self.ensure_single();
                self.physics_frozen_for_shot = true;
                self.motion = LiveMotion::default();
                self.deform = CausalDeformParams::camellia();
                self.overrides.rig.gender = CharacterGender::Female;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.detail_level = studio_schema::MeshDetailLevel::Ultra;
                self.right_hand = next_step == 61;
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[self.workspace_tab as usize] = match next_step {
                    58 => 3,
                    59..=61 => 4,
                    _ => 2,
                };
                if next_step == 76 {
                    self.workspace_tab = WorkspaceLayerTab::Face;
                    self.sub_tabs[self.workspace_tab as usize] = 6;
                }
                if self.preview != !matches!(next_step, 57..=59 | 76) {
                    self.toggle_preview();
                }
                if next_step == 61 {
                    self.apply_action(UiAction::TogglePhalanx, 0.);
                    self.deform.action.elbow[1] = 16.;
                    self.deform.finger_curl[1] = 0.34;
                }
                if next_step == 62 {
                    self.apply_action(UiAction::SetOutfitStyle(1), 0.);
                    for g in [Garment::Hat, Garment::BootLeft, Garment::BootRight] {
                        self.apply_action(UiAction::ToggleGarment(g), 0.);
                    }
                    self.deform.hair_style = 2;
                }
                if matches!(next_step, 66..=68 | 71 | 74 | 76) {
                    self.apply_action(UiAction::SetOutfitStyle(1), 0.);
                    self.deform.hair_style = if matches!(next_step, 67 | 68) { 2 } else { 0 };
                }
                if matches!(next_step, 69 | 73) {
                    let (mode, frames) = if next_step == 69 {
                        (PhysicsMotionMode::Run, 40)
                    } else {
                        (PhysicsMotionMode::Bounce, 44)
                    };
                    self.motion.select(mode);
                    for _ in 0..frames {
                        self.advance_motion(1. / 60.);
                    }
                }
                if next_step == 77 {
                    self.deform.expression_preset = FacialExpressionPreset::Happy;
                    self.deform.expression_intensity = 0.85;
                    self.deform.jaw_open = 0.38;
                    self.deform.blink_weight = 1.;
                }
                if next_step == 72 {
                    self.deform.shoulder_abduction_deg = 27.;
                }
                if (63..=65).contains(&next_step) {
                    self.apply_action(UiAction::SetMotif(Motif::ALL[next_step - 62]), 0.);
                    self.deform.eye_hue_deg = [178., 258., 340.][next_step - 63];
                }
                self.rebuild_sync();
                self.light_azimuth_deg = match next_step {
                    59 | 60 => 78.,
                    61 => -65.,
                    _ => 32.,
                };
                match next_step {
                    73 => self
                        .camera
                        .fly_to_custom(-0.42, 0.035, 3.78, Vec3::new(0., 1., 0.), 0.),
                    70 => self.camera.fly_to_custom(
                        -0.18,
                        0.,
                        0.94,
                        Vec3::new(0., self.hero.eye_world_y + 0.035, 0.025),
                        0.,
                    ),
                    74 | 76 => self.camera.fly_to_custom(
                        if next_step == 74 { 0.96 } else { 1.27 },
                        0.,
                        0.74,
                        Vec3::new(0., self.hero.eye_world_y, 0.025),
                        0.,
                    ),
                    75 | 77 => self.camera.fly_to_custom(
                        if next_step == 75 {
                            std::f32::consts::FRAC_PI_2
                        } else {
                            -0.74
                        },
                        0.,
                        0.96,
                        Vec3::new(0., self.hero.eye_world_y + 0.035, 0.025),
                        0.,
                    ),
                    67..=69 | 72 => {
                        let yaw = match next_step {
                            68 => std::f32::consts::FRAC_PI_2,
                            69 => 0.86,
                            _ => 0.,
                        };
                        self.camera
                            .fly_to_custom(yaw, 0., 3.5, Vec3::new(0., 0.91, 0.), 0.)
                    }
                    66 | 71 => {
                        let yaw = if next_step == 71 {
                            std::f32::consts::FRAC_PI_2
                        } else {
                            0.
                        };
                        self.camera.fly_to_custom(
                            yaw,
                            0.,
                            0.74,
                            Vec3::new(0., self.hero.eye_world_y, 0.025),
                            0.,
                        )
                    }
                    56 | 58 | 62 => {
                        self.camera
                            .fly_to_custom(-0.13, 0.03, 3.49, Vec3::new(0., 0.91, 0.), 0.)
                    }
                    59..=61 => self.focus_hand(0.),
                    _ => self.camera.fly_to_custom(
                        0.045,
                        0.015,
                        if next_step == 57 { 0.74 } else { 0.52 },
                        Vec3::new(0., self.hero.eye_world_y - 0.01, 0.028),
                        0.,
                    ),
                }
            }
            50..=55 => {
                self.screen = AppScreen::Workspace;
                self.physics_frozen_for_shot = true;
                self.motion = LiveMotion::default();
                self.deform = if next_step == 55 {
                    CausalDeformParams::mira()
                } else {
                    CausalDeformParams::astra()
                };
                self.apply_action(UiAction::SelectWorkspaceTab(WorkspaceLayerTab::Face), 0.);
                self.apply_action(UiAction::SelectSubTab(6), 0.);
                if next_step == 55 {
                    self.deform.hair_style = 2;
                    self.apply_action(UiAction::AstraFace, 0.);
                }
                if next_step == 53 {
                    self.deform.blink_weight = 1.;
                }
                if next_step == 54 {
                    self.deform.eye_pitch_deg = -9.;
                    self.deform.eye_yaw_deg = 12.;
                    self.deform.expression_preset = FacialExpressionPreset::Happy;
                    self.deform.expression_intensity = 0.48;
                }
                if self.preview != (next_step != 50) {
                    self.toggle_preview();
                }
                self.rebuild_sync();
                let yaw = if next_step == 52 { 0.72 } else { 0. };
                let distance = if next_step == 50 { 0.74 } else { 0.56 };
                self.light_azimuth_deg = if next_step == 52 { 65. } else { 32. };
                self.camera.fly_to_custom(
                    yaw,
                    0.,
                    distance,
                    Vec3::new(0., self.hero.eye_world_y - 0.01, 0.028),
                    0.,
                );
            }
            48 | 49 => {
                self.physics_frozen_for_shot = true;
                self.light_azimuth_deg = 36.;
                if self.preview {
                    self.toggle_preview();
                }
                if next_step == 48 {
                    self.apply_action(UiAction::ApplyPreset("female_astra"), 0.);
                } else {
                    self.apply_action(UiAction::Navigate(AppScreen::Presets), 0.);
                }
            }
            43..=47 => {
                self.deform = CausalDeformParams::astra();
                self.physics_frozen_for_shot = true;
                self.rebuild_sync();
                let (yaw, pitch, distance, y, light) = match next_step {
                    43 => (-0.13, 0.035, 3.46, 0.91, 34.0),
                    44 => (0.29, 0.025, 0.92, self.hero.eye_world_y - 0.021, 41.0),
                    45 => (2.86, 0.02, 3.46, 0.91, 132.0),
                    46 => (-0.42, 0.05, 2.22, 1.218, 24.0),
                    _ => (1.50, 0.01, 3.46, 0.91, 73.0),
                };
                self.light_azimuth_deg = light;
                self.camera
                    .fly_to_custom(yaw, pitch, distance, Vec3::new(0., y, 0.), 0.);
            }
            37..=42 => {
                self.screen = AppScreen::Workspace;
                self.ensure_single();
                if !self.preview {
                    self.toggle_preview();
                }
                self.physics_frozen_for_shot = true;
                self.motion = LiveMotion::default();
                let gender = if next_step == 38 {
                    CharacterGender::Male
                } else {
                    CharacterGender::Female
                };
                self.overrides.rig.gender = gender;
                self.overrides.rig.style = StyleProfile::Anime;
                self.overrides.render.detail_level = studio_schema::MeshDetailLevel::Ultra;
                self.deform = if matches!(next_step, 37 | 40 | 42) {
                    CausalDeformParams::mira()
                } else {
                    canon(gender)
                };
                let (cut, tint, yaw, distance, light) = match next_step {
                    37 => (3, 0, 0.02, 0.62, 32.0),
                    38 => (1, 1, -0.45, 0.65, -42.0),
                    39 => (2, 2, 0.63, 0.66, 54.0),
                    40 => (3, 0, -1.34, 0.94, -108.0),
                    41 => {
                        self.deform.expression_preset = FacialExpressionPreset::Happy;
                        self.deform.expression_intensity = 0.78;
                        (1, 4, -0.27, 0.54, 27.0)
                    }
                    _ => {
                        self.deform.expression_preset = FacialExpressionPreset::Wink;
                        self.deform.expression_intensity = 1.0;
                        (3, 0, 0.15, 0.43, 60.0)
                    }
                };
                self.deform.hair_style = cut;
                self.deform.hair_color_linear = HAIR_LIN_PRESETS[tint];
                self.rebuild_sync();
                self.light_azimuth_deg = light;
                self.camera.fly_to_custom(
                    yaw,
                    0.02,
                    distance,
                    Vec3::new(0.0, self.hero.eye_world_y - 0.013, 0.035),
                    0.0,
                );
            }
            _ => {
                event_loop.exit();
            }
        }
    }

    /// Everything the panels show, taken from the studio as it is now.
    fn ui_snapshot(&self, elapsed: f32) -> DiegeticSnapshot {
        DiegeticSnapshot {
            screen: self.screen,
            settings_tab: self.settings_tab,
            workspace_tab: self.workspace_tab,
            workspace_sub_tab: self.sub_tabs[(self.workspace_tab as usize).min(4)],
            view_mode: self.view_mode,
            theme: self.overrides.theme,
            accent: self.overrides.accent.preset,
            language: self.language,
            quality: self.overrides.render.quality,
            aa_mode: self.overrides.render.aa_mode,
            style: self.overrides.rig.style,
            detail: self.overrides.render.detail_level,
            shadows_enabled: self.shadows_enabled,
            ssao_enabled: self.ssao_enabled,
            ssr_enabled: self.ssr_enabled,
            bloom_enabled: self.bloom_enabled,
            dof_enabled: self.dof_enabled,
            oidn_enabled: self.oidn_enabled,
            normal_maps_enabled: self.normal_maps_enabled,
            auto_exposure_enabled: self.auto_exposure_enabled,
            dust_enabled: self.dust_enabled,
            render_res: self
                .gpu
                .as_ref()
                .map_or([0; 2], |g| g.session.render_resolution()),
            shadow_res: self
                .overrides
                .render
                .quality
                .pipeline_profile()
                .shadow_resolution,
            show_grid: self.show_grid,
            show_xray: self.show_xray,
            show_tension: self.show_tension,
            activation: if self.show_tension {
                let mut peak = [0.0_f32; 2];
                for sm in &self.hero.submeshes {
                    let band = match sm.material_id {
                        3 => 0,
                        7 => 1,
                        _ => continue,
                    };
                    peak[band] = sm
                        .vertices
                        .iter()
                        .map(|v| v.tension)
                        .fold(peak[band], f32::max);
                }
                peak.map(|x| (x * 100.0).round() as u8)
            } else {
                [0; 2]
            },
            gender: self.overrides.rig.gender,
            limb_presence: self.deform.limb_presence,
            height_delta: self.deform.height_delta,
            shoulder_width: self.deform.shoulder_width,
            ribcage_width: self.deform.ribcage_width,
            waist_width: self.deform.waist_width,
            pelvis_width: self.deform.pelvis_width,
            torso_length: self.deform.torso_length,
            neck_length: self.deform.neck_length,
            arm_length: self.deform.arm_length,
            forearm_ratio: self.deform.forearm_ratio,
            hand_size: self.deform.hand_size,
            stance_in: self.deform.stance_in,
            limb_taper: self.deform.limb_taper,
            leg_length: self.deform.leg_length,
            thigh_shin_ratio: self.deform.thigh_shin_ratio,
            head_size: self.deform.head_size,
            head_width: self.deform.head_width,
            head_elongation: self.deform.head_elongation,
            jaw_width: self.deform.jaw_width,
            chin_length: self.deform.chin_length,
            foot_size: self.deform.foot_size,
            shoulder_abd_deg: self.deform.shoulder_abduction_deg,
            elbow_flex_deg: self.deform.elbow_flex_deg,
            spine_arch_deg: self.deform.spine_arch_deg,
            hip_tilt_deg: self.deform.hip_tilt_deg,
            torso_lean_deg: self.deform.torso_lean_deg,
            head_yaw_deg: self.deform.head_yaw_deg,
            head_pitch_deg: self.deform.head_pitch_deg,
            muscle_mass: self.deform.muscle_mass,
            chest_muscle: self.deform.chest_muscle,
            arm_muscle: self.deform.arm_muscle,
            core_muscle: self.deform.core_muscle,
            back_muscle: self.deform.back_muscle,
            leg_muscle: self.deform.leg_muscle,
            glute_muscle: self.deform.glute_muscle,
            belly_size: self.deform.belly_size,
            waist_fat: self.deform.waist_fat,
            thigh_fat: self.deform.thigh_fat,
            arm_fat: self.deform.arm_fat,
            bust_size: self.deform.bust_size,
            bust_fullness: self.deform.bust_fullness,
            bust_ptosis: self.deform.bust_ptosis,
            bust_separation: self.deform.bust_separation,
            bust_height: self.deform.bust_height,
            bust_base_width: self.deform.bust_base_width,
            bust_lower_fullness: self.deform.bust_lower_fullness,
            bust_tail: self.deform.bust_tail,
            bust_asymmetry: self.deform.bust_asymmetry,
            bust_firmness: self.deform.bust_firmness,
            glute_volume: self.deform.glute_volume,
            glute_lift: self.deform.glute_lift,
            glute_width: self.deform.glute_width,
            glute_upper_fullness: self.deform.glute_upper_fullness,
            glute_fold: self.deform.glute_fold,
            hip_roundness: self.deform.hip_roundness,
            body_fat: self.deform.body_fat,
            skin_thickness_mm: self.deform.skin_thickness_mm,
            skin_smoothness: self.deform.skin_smoothness,
            eye_hue_deg: self.deform.eye_hue_deg,
            expression_preset: self.deform.expression_preset,
            expression_intensity: self.deform.expression_intensity,
            blink_weight: self.deform.blink_weight,
            jaw_open: self.deform.jaw_open,
            eye_yaw_deg: self.deform.eye_yaw_deg,
            eye_pitch_deg: self.deform.eye_pitch_deg,
            face: self.deform.face.clone(),
            face_detail: self.deform.face_detail.clone(),
            finger_curl: self.deform.finger_curl,
            right_hand: self.right_hand,
            fitting: self.fitting_state(),
            show_lore: self.show_lore,
            wardrobe: self.deform.wardrobe,
            motif: self.deform.motif,
            design: self.deform.design,
            hair: styling::hair_in_hand(&self.deform),
            hair_color: {
                let [r, g, b, _] = self.deform.hair_color_linear;
                [r, g, b]
            },
            closet: self.deform.closet,
            edit_tips: self.edit_tips,
            edit_dye: self.edit_dye,
            portrait: self.deform.portrait,
            lip_color_preset: model_io::match_color_preset(
                &LIP_LIN_PRESETS,
                self.deform.face_detail.lip_color_linear,
            )
            .unwrap_or(u8::MAX),
            brow_color_preset: model_io::match_color_preset(
                &BROW_LIN_PRESETS,
                self.deform.face_detail.brow_color_linear,
            )
            .unwrap_or(u8::MAX),
            soft_physics_enabled: self.soft_cfg.enabled,
            physics_motion: self.motion.mode,
            bust_preset: self.deform.bust_preset(),
            paused: self.motion.paused,
            slow: self.motion.slow,
            tissue_mm: [
                self.deform.soft_offsets.breast_l.disp_m.y * 1000.0,
                self.deform.soft_offsets.breast_r.disp_m.y * 1000.0,
            ],
            hair_tip_mm: self
                .deform
                .hair_offsets
                .iter()
                .filter_map(|chain| chain.last())
                .map(|p| p.length_squared())
                .fold(0.0, f32::max)
                .sqrt()
                * 1000.0,
            soft_stiffness: self.soft_cfg.stiffness,
            soft_damping: self.soft_cfg.damping,
            soft_gravity: self.soft_cfg.gravity_scale,
            soft_jiggle: self.soft_cfg.jiggle_scale,
            hair_style: self.deform.hair_style,
            outfit_style: self.deform.outfit_style,
            skin_preset: model_io::match_color_preset(
                &SKIN_LIN_PRESETS,
                self.deform.skin_color_linear,
            )
            .unwrap_or(u8::MAX),
            // A colour of its own is none of the five.
            hair_preset: model_io::match_color_preset(
                &HAIR_LIN_PRESETS,
                self.deform.hair_color_linear,
            )
            .unwrap_or(u8::MAX),
            outfit_preset: model_io::match_color_preset(
                &OUTFIT_LIN_PRESETS,
                self.deform.outfit_color_linear,
            )
            .unwrap_or(u8::MAX),
            peeler: self.peeler,
            divider: self.divider,
            outline_px: self.outline_px,
            light_azimuth_deg: self.light_azimuth_deg,
            hash_l1: self.causal.l1,
            hash_l2: self.causal.l2,
            hash_l3: self.causal.l3,
            height_m: self.hero.total_height_m,
            tri_count: self.hero.total_tris,
            fps: self.last_ui_telemetry.0 as f32,
            frame_ms: self.last_ui_telemetry.2 as f32 / 10.0,
            low_1_fps: self.last_ui_telemetry.1,
            fps_history: self.telemetry.fps_history(),
            adapter_name: self
                .gpu
                .as_ref()
                .map_or_else(String::new, |g| g.session.adapter_info.name.clone()),
            last_picked: self.last_picked.clone(),
            status_line: self.status_line.clone(),
            hovered_hit: self.hovered_hit,
            elapsed_sec: elapsed,
        }
    }

    pub(crate) fn initial_screen_state(
        overrides: &mut StudioOverrideBundle,
        is_automated: bool,
        with_desk: bool,
    ) -> (AppScreen, CausalDeformParams, Option<menu::Desk>) {
        let screen = if is_automated && with_desk {
            AppScreen::Workspace
        } else {
            overrides.ux_stage = UxStage::Look5;
            AppScreen::StartMenu
        };
        let mut deform = CausalDeformParams {
            skin_color_linear: SKIN_LIN_PRESETS[0],
            hair_style: 2,
            hair_color_linear: HAIR_LIN_PRESETS[0],
            outfit_color_linear: OUTFIT_LIN_PRESETS[0],
            ..studio_model(overrides.rig.gender)
        };
        if is_automated {
            deform.elbow_flex_deg = overrides.rig.elbow_flex_deg;
            deform.shoulder_abduction_deg = overrides.rig.shoulder_abduction_deg;
            deform.muscle_mass = (overrides.anatomy.muscle_volume_scale - 1.0).clamp(-0.5, 1.0);
        }
        let mut desk = None;
        if screen == AppScreen::StartMenu {
            overrides.rig.gender = CharacterGender::Female;
            let (greeting, waiting) = menu::opening();
            deform = greeting;
            desk = with_desk.then_some(waiting);
        }
        (screen, deform, desk)
    }

    /// Constructs a live [`StudioApp`] from assets and GPU pipelines prepared by the startup loader.
    pub(crate) fn from_booted(mut payload: BootedPayload) -> Result<Self, String> {
        let mut camera = OrbitCamera::default();
        camera.set_fov_deg(36.0);
        if payload.screen == AppScreen::StartMenu {
            let (yaw, pitch, distance, target) = menu::CAMERA;
            camera.fly_to_custom(yaw, pitch, distance, target, 0.0);
        } else {
            camera.fly_to(payload.overrides.camera_preset, 0.0);
        }

        let compiled_graph = build_stage_render_graph(payload.overrides.isolation.stage_id()).ok();
        let mut uploaded = UploadedTopology::default();
        if !payload.start_developer {
            uploaded
                .update(&mut payload.gpu.session, payload.scene_mesh)
                .map_err(|e| format!("Initial DX12 scene upload failed: {e}"))?;
        }
        let mut atlas = looks::PaintedAtlas::default();
        if let Some((key, size, rgba8)) = payload.pre_atlas {
            if !payload.start_developer {
                atlas.install_precomputed(&mut payload.gpu.session, key, size, rgba8);
            }
        }
        if payload.startup_fade.is_none() {
            payload.gpu.session.free_texture(TEX_STARTUP_LOADER_CARD);
            payload.gpu.session.free_texture(TEX_LOADER_EMBLEM);
        }

        let skin_preset =
            model_io::match_color_preset(&SKIN_LIN_PRESETS, payload.deform.skin_color_linear)
                .unwrap_or(0);
        let hair_preset =
            model_io::match_color_preset(&HAIR_LIN_PRESETS, payload.deform.hair_color_linear)
                .unwrap_or(0);
        let outfit_preset =
            model_io::match_color_preset(&OUTFIT_LIN_PRESETS, payload.deform.outfit_color_linear)
                .unwrap_or(0);
        let lip_color_preset = model_io::match_color_preset(
            &LIP_LIN_PRESETS,
            payload.deform.face_detail.lip_color_linear,
        )
        .unwrap_or(1);
        let brow_color_preset = model_io::match_color_preset(
            &BROW_LIN_PRESETS,
            payload.deform.face_detail.brow_color_linear,
        )
        .unwrap_or(0);
        let ipc_rx = payload.ipc_enabled.then(IpcReceiver::spawn_stdin_reader);
        let now = Instant::now();
        let mut app = Self {
            overrides: payload.overrides,
            ipc_enabled: payload.ipc_enabled,
            ipc_rx,
            camera,
            telemetry: FrameTelemetry::default(),
            compiled_graph,
            gpu: Some(payload.gpu),
            fonts: payload.fonts,
            loader_cache: LoaderTextureCache::default(),
            female_asset: payload.female_asset,
            male_asset: payload.male_asset,
            deform: payload.deform,
            hero: payload.hero,
            twin_male: None,
            dirty_mesh: payload.start_developer,
            dirty_character: payload.start_developer,
            started_at: now,
            last_frame_at: now,
            last_telemetry_at: now - TELEMETRY_INTERVAL,
            frames_rendered: 0,
            smoke_frames: None,
            window_hint: payload.window_hint,
            screen: payload.screen,
            settings_tab: SettingsTab::Graphics,
            workspace_tab: WorkspaceLayerTab::L1Skeleton,
            sub_tabs: [0; 5],
            view_mode: ViewStageMode::Single,
            language: UiLanguage::Ru,
            shadows_enabled: true,
            ssao_enabled: true,
            ssr_enabled: true,
            bloom_enabled: true,
            dof_enabled: false,
            oidn_enabled: true,
            normal_maps_enabled: true,
            auto_exposure_enabled: true,
            dust_enabled: true,
            show_grid: true,
            show_xray: false,
            show_tension: false,
            skin_preset,
            hair_preset,
            outfit_preset,
            lip_color_preset,
            right_hand: false,
            fitting: Default::default(),
            show_lore: false,
            edit_tips: false,
            edit_dye: Dye::Top,
            brow_color_preset,
            light_azimuth_deg: payload.light_azimuth_deg,
            outline_px: payload.outline_px,
            peeler: 1.0,
            divider: 0.5,
            last_picked: "—".to_owned(),
            status_line: payload.status_line,
            last_model_dir: payload.last_model_dir,
            last_model_path: payload.last_model_path,
            modifiers: winit::keyboard::ModifiersState::empty(),
            active_loader: None,
            forced_loader_shot: None,
            startup_fade: payload.startup_fade,
            startup_loader_cache: payload.startup_loader_cache,
            taa_frame_index: 0,
            reset_temporal_next: true,
            developer: None,
            desk: payload.desk,
            hostess: hostess::Hostess::default(),
            assembly: assembly::Assembly::default(),
            causal: payload.causal,
            motion: LiveMotion::default(),
            soft_cfg: payload.soft_physics,
            uploaded,
            physics_frozen_for_shot: false,
            capture_plan: None,
            panels: Vec::new(),
            preview: false,
            atlas,
            look_sheet: None,
            hovered_hit: None,
            active_slider: None,
            cursor_px: [0.0, 0.0],
            cursor_inside: false,
            cursor_stirred: false,
            orbit_dragging: false,
            pan_dragging: false,
            pointer_moved_while_down: false,
            pending_pick_uv: None,
            ui_panel_fps: [0; 4],
            last_ui_fps_tick: u32::MAX,
            last_ui_telemetry: (0, 0, 0),
            exit_error: None,
        };
        if payload.start_developer {
            app.enter_developer();
        }
        if app.ipc_enabled {
            if let Some(gpu) = &app.gpu {
                emit_ipc_message(&AppToTestbenchMessage::Ready {
                    pid: std::process::id(),
                    adapter: gpu.session.adapter_info.name.clone(),
                    backend: gpu.session.adapter_info.backend.label().to_owned(),
                    surface_size: [gpu.session.width, gpu.session.height],
                    isolation: app.overrides.isolation,
                    preset_name: app.overrides.preset_name.clone(),
                });
            }
        }
        if let Some(gpu) = &app.gpu {
            info!(adapter = %gpu.session.adapter_info.name, "studio-app native DX12 booted via async loader");
        }
        Ok(app)
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let frame_dt = (now - self.last_frame_at).as_secs_f32();
        let dt = frame_dt.clamp(0.001, 0.1);
        self.last_frame_at = now;
        let elapsed = (now - self.started_at).as_secs_f32();
        self.telemetry.push_dt(dt);
        self.camera.update(dt);
        self.poll_active_loader();
        self.poll_print();

        let awake = !self.physics_frozen_for_shot
            && (self.smoke_frames.is_none() || self.developer.is_some())
            && self.active_loader.is_none();
        if awake {
            self.enliven(frame_dt);
        }
        let run_live = awake
            && !self.motion.paused
            && match self.screen {
                AppScreen::Workspace | AppScreen::Developer => true,
                AppScreen::NewCharacter => false,
                _ => !self.overrides.reduced_motion,
            };
        let live_update = run_live
            && self.advance_motion(if self.motion.slow {
                frame_dt * 0.25
            } else {
                frame_dt
            });
        let scene = self.next_scene(now, live_update);
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        self.atlas
            .sync(&mut gpu.session, &self.deform, self.active_slider.is_some());
        if let Some(scene_mesh) = scene {
            if let Err(e) = self.uploaded.update(&mut gpu.session, scene_mesh) {
                error!("Scene upload failed: {e}");
                self.exit_error = Some(format!("Scene upload failed: {e}"));
                event_loop.exit();
                return;
            }
            self.dirty_mesh = false;
        }

        let w = gpu.session.width.max(1);
        let h = gpu.session.height.max(1);
        let aspect = w as f32 / h as f32;
        let prof = self.overrides.render.quality.pipeline_profile();
        let rw = ((w as f32) * prof.render_scale).round().max(1.0) as u32;
        let rh = ((h as f32) * prof.render_scale).round().max(1.0) as u32;
        let use_taa_jitter = self.overrides.render.aa_mode == AaMode::Taa
            && self.view_mode != ViewStageMode::Drafting2D;
        let (jitter_px, jitter_ndc) = if use_taa_jitter {
            let idx = (self.taa_frame_index % 32) + 1;
            let jx = halton(idx, 2) - 0.5;
            let jy = halton(idx, 3) - 0.5;
            ([jx, jy], [jx * 2.0 / (rw as f32), -jy * 2.0 / (rh as f32)])
        } else {
            ([0.0, 0.0], [0.0, 0.0])
        };
        let mats = self.camera.build_matrices(w as f32, h as f32, jitter_ndc);
        let cam_scene_u = self
            .camera
            .build_uniform_from_matrices(&mats, rw as f32, rh as f32, elapsed, false);
        let cam_ui_u = self
            .camera
            .build_uniform_from_matrices(&mats, w as f32, h as f32, elapsed, true);
        let cam_pos = Vec3::new(
            cam_ui_u.camera_pos_time[0],
            cam_ui_u.camera_pos_time[1],
            cam_ui_u.camera_pos_time[2],
        );
        let eye_to_target = {
            let inv = mats.inv_unjittered_view_proj;
            let f4 = inv * Vec4::new(0.0, 0.0, 1.0, 1.0);
            let fwd = (f4.truncate() / f4.w.max(1e-6) - cam_pos).normalize_or_zero();
            cam_pos + fwd * cam_ui_u.viewport_params[2].max(0.5)
        };

        let tel_snap = self.telemetry.snapshot();
        let fps_tick = (elapsed * 4.0) as u32;
        if self.last_ui_fps_tick != fps_tick {
            self.last_ui_fps_tick = fps_tick;
            if tel_snap.fps > 0 {
                self.telemetry.push_fps_sample(tel_snap.fps);
            }
            self.last_ui_telemetry = (
                tel_snap.fps,
                tel_snap.low_1_fps,
                (tel_snap.frame_ms * 10.0).round() as u32,
            );
        }
        let ui_snap = self.ui_snapshot(elapsed);
        let Some(gpu) = &mut self.gpu else {
            return;
        };

        let new_fps = compute_diegetic_fingerprints(&ui_snap);
        let mut dirty_mask = 0u8;
        for (i, (&new_h, &old_h)) in new_fps.iter().zip(self.ui_panel_fps.iter()).enumerate() {
            if new_h != old_h {
                dirty_mask |= 1u8 << i;
            }
        }
        let diegetic = if self.preview {
            studio_ui::DiegeticSceneFrame::default()
        } else {
            build_diegetic_ui(
                &ui_snap,
                cam_pos,
                eye_to_target,
                aspect,
                &self.fonts,
                dirty_mask,
            )
        };
        self.panels = diegetic.panels;
        if !self.preview && dirty_mask != 0 {
            self.ui_panel_fps = new_fps;
            for up in diegetic.texture_updates {
                gpu.session.upload_texture(up);
            }
        }

        // Theme-reactive backdrop & spatial grid uniform
        let pal = StudioThemePalette::for_mode(self.overrides.theme);
        let accent_hex = self.overrides.accent.resolve_hex(self.overrides.theme);
        let back_col = hex_to_linear_rgba(pal.floor_back, 1.0).unwrap_or([0.04, 0.05, 0.05, 1.0]);
        let grid_col = hex_to_linear_rgba(pal.floor_grid, 0.85).unwrap_or([0.15, 0.19, 0.18, 1.0]);
        let accent_col = hex_to_linear_rgba(accent_hex, 1.0).unwrap_or([0.18, 0.50, 0.37, 1.0]);

        let mut grid_flags = 0u32;
        if !self.show_grid {
            grid_flags |= GRID_FLAG_HIDE_GRID;
        }
        if self.overrides.grid.show_reference_frame && self.ipc_enabled {
            grid_flags |= GRID_FLAG_SHOW_REFERENCE_FRAME;
        }
        if self.view_mode == ViewStageMode::Drafting2D {
            grid_flags |= GRID_FLAG_SHOW_M2_QUAD_GUIDES;
        }
        let stage_layout = if self.screen == AppScreen::NewCharacter {
            1.0
        } else if self.view_mode == ViewStageMode::Triad {
            2.0
        } else {
            0.0
        };
        let grid_u = GpuGridUniform {
            back_color: back_col,
            grid_color: grid_col,
            accent_color: accent_col,
            grid_params: [0.5, 1.25, 0.0, stage_layout],
            character_params: [self.hero.total_height_m, 7.0, 0.38, grid_flags as f32],
        };

        let az = self.light_azimuth_deg.to_radians();
        let ldir = Vec3::new(az.sin() * 0.78, 0.62, az.cos() * 0.78).normalize();
        let mut mat_flags = MAT_FLAG_ANIME_FACE_SDF;
        if self.show_xray && self.screen == AppScreen::Workspace {
            mat_flags |= MAT_FLAG_XRAY;
        }
        if self.show_tension && self.screen == AppScreen::Workspace {
            mat_flags |= MAT_FLAG_TENSION_MAP;
        }
        if self.view_mode == ViewStageMode::Triad || self.screen == AppScreen::NewCharacter {
            mat_flags |= MAT_FLAG_TRIAD_MODE;
        }
        if self.overrides.reduced_motion {
            mat_flags |= MAT_FLAG_REDUCED_MOTION;
        }
        // Both models of the opening page have drawn faces.
        if self.deform.design.is_drawn() || self.screen == AppScreen::NewCharacter {
            mat_flags |= MAT_FLAG_DRAWN_FACE;
        }
        let is_anime = self.overrides.rig.style == StyleProfile::Anime;
        // The UV face terminator needs the same live head frame as the fringe.
        let asset = match self.overrides.rig.gender {
            CharacterGender::Female => &self.female_asset,
            CharacterGender::Male => &self.male_asset,
        };
        let head = asset.hair_pose(&self.deform, asset.torso_pose(&self.deform));
        let local_light = head.rotation.conjugate() * ldir;
        let mat_u = GpuMaterialUniform {
            light_dir_azimuth: [ldir.x, ldir.y, ldir.z, az],
            accent_color: accent_col,
            skin_base: self.deform.skin_color_linear,
            skin_shadow: [0.54, 0.40, 0.38, 1.0],
            render_params: [
                self.peeler,
                -1.0,
                self.outline_px,
                if is_anime { 1.0 } else { 0.0 },
            ],
            flags_fx: [
                mat_flags as f32,
                0.0,
                self.divider,
                local_light.x.atan2(local_light.z),
            ],
            bg_params: [0.0, 0.0, 0.0, 0.0],
        };
        let post_u = GpuPostUniform {
            viewport_inv: [
                1.0 / (rw as f32),
                1.0 / (rh as f32),
                match self.overrides.render.aa_mode {
                    AaMode::Smaa1x => 0.0,
                    AaMode::Taa => 1.0,
                    AaMode::Fxaa => 2.0,
                    AaMode::Off => 3.0,
                },
                if is_anime { 0.0 } else { 1.0 },
            ],
            grade_params: [
                prof.rcas_sharpness,
                if is_anime { 1.04 } else { 1.00 },
                elapsed,
                0.0,
            ],
        };

        let ortho_arr = (self.view_mode == ViewStageMode::Drafting2D).then(|| {
            let rig = OrthoCameraRig::new(self.hero.total_height_m);
            OrthoViewKind::ALL
                .map(|v| rig.build_uniform(v, w as f32 * 0.5, h as f32 * 0.5, elapsed))
        });

        let dpr = gpu.window.scale_factor() as f32;
        let active_theme = self.overrides.theme;
        let active_accent_hex = self.overrides.accent.resolve_hex(active_theme).to_owned();
        let active_lang = self.language;
        let reduced_motion = self.overrides.reduced_motion;

        let loader_batch = if let Some((t_sec, ref reason)) = self.forced_loader_shot {
            Some(build_atelier_loader_overlay(
                w,
                h,
                dpr,
                reason,
                LoaderThemeStyle {
                    theme: active_theme,
                    accent_hex: &active_accent_hex,
                    language: active_lang,
                    reduced_motion,
                    elapsed_sec: t_sec,
                },
                &self.fonts,
                &mut self.loader_cache,
            ))
        } else if let Some(ref loader) = self.active_loader {
            if self.startup_fade.take().is_some() {
                gpu.session.free_texture(TEX_STARTUP_LOADER_CARD);
                gpu.session.free_texture(TEX_LOADER_EMBLEM);
                self.loader_cache = LoaderTextureCache::default();
            }
            Some(build_atelier_loader_overlay(
                w,
                h,
                dpr,
                &loader.reason,
                LoaderThemeStyle {
                    theme: active_theme,
                    accent_hex: &active_accent_hex,
                    language: active_lang,
                    reduced_motion,
                    elapsed_sec: loader.started_at.elapsed().as_secs_f32(),
                },
                &self.fonts,
                &mut self.loader_cache,
            ))
        } else if let Some(ref fade) = self.startup_fade {
            let t = (fade.started_at.elapsed().as_secs_f32() / fade.duration.as_secs_f32())
                .clamp(0.0, 1.0);
            if t >= 1.0 {
                gpu.session.free_texture(TEX_STARTUP_LOADER_CARD);
                gpu.session.free_texture(TEX_LOADER_EMBLEM);
                self.loader_cache = LoaderTextureCache::default();
                self.startup_fade = None;
                None
            } else {
                let alpha = (1.0 - t) * (1.0 - t);
                let snap = StartupLoaderSnapshot {
                    title: &fade.title,
                    subtitle: &fade.subtitle,
                    active_detail: &fade.active_detail,
                    progress: 1.0,
                    stages: &fade.stages,
                    adapter_name: &fade.adapter_name,
                    elapsed_sec: fade.boot_elapsed_sec,
                    theme: active_theme,
                    accent_hex: &active_accent_hex,
                    reduced_motion,
                    fade_alpha: alpha,
                };
                Some(build_startup_loader_overlay(
                    w,
                    h,
                    dpr,
                    &snap,
                    &self.fonts,
                    &mut self.startup_loader_cache,
                ))
            }
        } else {
            None
        };

        let stage_half_ext = if self.view_mode == ViewStageMode::Triad {
            2.45
        } else if self.screen == AppScreen::NewCharacter {
            1.95
        } else {
            1.55
        };

        let dof_active = self.dof_enabled || (self.camera.active_preset() == CameraPresetId::Face);
        let reset_temporal = self.reset_temporal_next;
        self.reset_temporal_next = false;
        let fd = &self.deform.face_detail;
        let uvs = asset.face_uv_anchors;
        let expr_blush = evaluate_expression_blush(
            self.deform.expression_preset,
            self.deform.expression_intensity,
        );
        let face_detail_u = GpuFaceDetailUniform {
            freckle_params: [
                fd.freckle_density,
                fd.freckle_intensity,
                fd.freckle_size,
                fd.freckle_spread,
            ],
            freckle_style: [
                fd.freckle_pattern as u8 as f32,
                fd.freckle_warmth,
                fd.freckle_seed,
                expr_blush,
            ],
            complexion_params: [
                fd.blush_intensity,
                fd.nose_blush,
                fd.under_eye_shade,
                fd.face_pore_detail,
            ],
            feature_shade: [
                fd.lip_tint_strength,
                fd.lip_gloss,
                fd.nose_definition,
                fd.face_realism_shading,
            ],
            lip_color_mole_preset: [
                fd.lip_color_linear[0],
                fd.lip_color_linear[1],
                fd.lip_color_linear[2],
                fd.mole_preset as u8 as f32,
            ],
            blush_color_mole_int: [
                fd.blush_color_linear[0],
                fd.blush_color_linear[1],
                fd.blush_color_linear[2],
                fd.mole_intensity,
            ],
            uv_anchors_a: [
                uvs.uv_sym_v,
                uvs.uv_nose_tip_u,
                uvs.uv_eye_u,
                uvs.uv_mouth_u,
            ],
            uv_anchors_b: [
                uvs.uv_eye_dv,
                uvs.uv_chin_u,
                uvs.uv_forehead_u,
                (1.0 + self.deform.face.mouth_width * 0.24).clamp(0.70, 1.35),
            ],
            drawn_eye: asset.drawn_eye(&self.deform),
            drawn_marks: asset.drawn_marks(&self.deform),
        };

        let frame_params = StudioFrameParams {
            camera: &cam_scene_u,
            unjittered_camera: &cam_ui_u,
            view_matrix: mats.view.to_cols_array_2d(),
            proj_matrix: mats.proj.to_cols_array_2d(),
            inv_proj_matrix: mats.inv_proj.to_cols_array_2d(),
            proj_scale: mats.proj_scale,
            near_z: mats.near_z,
            far_z: mats.far_z,
            focus_distance: mats.focus_distance,
            jitter_px,
            reset_temporal,
            grid: &grid_u,
            material: &mat_u,
            face_detail: &face_detail_u,
            post: &post_u,
            ortho_views: ortho_arr.as_ref(),
            shadow_enabled: self.shadows_enabled,
            shadow_resolution: prof.shadow_resolution,
            render_scale: prof.render_scale,
            gtao_scale: prof.gtao_scale,
            gtao_slices: if self.ssao_enabled {
                prof.gtao_slices.max(2)
            } else {
                0
            },
            gtao_steps: if self.ssao_enabled {
                prof.gtao_steps.max(4)
            } else {
                0
            },
            ssao_strength: if self.ssao_enabled {
                prof.gtao_intensity.max(0.65)
            } else {
                0.0
            },
            contact_steps: if self.ssao_enabled && self.shadows_enabled {
                prof.contact_steps
            } else {
                0
            },
            contact_strength: if self.ssao_enabled && self.shadows_enabled {
                prof.contact_strength * if is_anime { 0.48 } else { 1.0 }
            } else {
                0.0
            },
            ssr_steps: if self.ssr_enabled { prof.ssr_steps } else { 0 },
            ssr_binary_steps: prof.ssr_binary_steps,
            ssr_max_roughness: prof.ssr_max_roughness,
            ssr_strength: if self.ssr_enabled {
                prof.ssr_strength
            } else {
                0.0
            },
            bloom_levels: if self.bloom_enabled {
                prof.bloom_levels
            } else {
                0
            },
            bloom_strength: if self.bloom_enabled {
                prof.bloom_strength
            } else {
                0.0
            },
            bloom_warm_core: prof.bloom_warm_core,
            streak_taps: if self.bloom_enabled {
                prof.streak_taps
            } else {
                0
            },
            streak_strength: if self.bloom_enabled {
                prof.streak_strength
            } else {
                0.0
            },
            oidn_passes: if self.oidn_enabled {
                prof.oidn_passes
            } else {
                0
            },
            oidn_strength: prof.oidn_strength,
            dof_enabled: dof_active,
            dof_aperture: prof.dof_aperture.max(0.012),
            dof_max_radius: prof.dof_max_radius.max(8.0),
            catmull_rom_final: prof.catmull_rom_final,
            split_tone: prof.split_tone,
            auto_exposure: self.auto_exposure_enabled,
            vignette: prof.vignette,
            ca_strength: prof.ca_strength,
            normal_maps_enabled: self.normal_maps_enabled,
            skin_smoothness: self.deform.skin_smoothness,
            dust_count: if self.dust_enabled {
                prof.dust_count.max(180)
            } else {
                0
            },
            rim_haze_strength: prof.rim_haze_strength,
            is_light_theme: pal.is_light,
            stage_half_extent_m: stage_half_ext,
            pick_query_uv: self.pending_pick_uv.take(),
            diegetic_solid_vertices: &diegetic.solid_vertices,
            diegetic_solid_indices: &diegetic.solid_indices,
            diegetic_panels: &diegetic.quads,
            overlay: loader_batch.as_ref(),
        };

        self.taa_frame_index = self.taa_frame_index.wrapping_add(1);

        match gpu.session.render_studio_frame(&frame_params) {
            Ok(Some(part_id)) => {
                self.last_picked = format!("#{} {}", part_id, picking_part_name(part_id));
            }
            Ok(None) => {}
            Err(e) => {
                error!("DX12 render_studio_frame failed: {e}");
                self.exit_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        }

        self.frames_rendered += 1;
        if self.ipc_enabled && now.duration_since(self.last_telemetry_at) >= TELEMETRY_INTERVAL {
            self.last_telemetry_at = now;
            let pass_names = self
                .compiled_graph
                .as_ref()
                .map(|g| g.execution_order.iter().map(|p| p.name.clone()).collect())
                .unwrap_or_default();
            emit_ipc_message(&AppToTestbenchMessage::Telemetry {
                fps: tel_snap.fps,
                frame_ms: tel_snap.frame_ms,
                low_1_fps: tel_snap.low_1_fps,
                frame_index: self.frames_rendered,
                active_preset: self.camera.active_preset(),
                active_theme: self.overrides.theme,
                isolation: self.overrides.isolation,
                preset_name: self.overrides.preset_name.clone(),
                render_graph_passes: pass_names,
            });
        }

        if let Some(limit) = self.smoke_frames {
            if self.frames_rendered >= limit {
                if self.ipc_enabled {
                    emit_ipc_message(&AppToTestbenchMessage::ShuttingDown {
                        frames_rendered: self.frames_rendered,
                    });
                }
                event_loop.exit();
                return;
            }
        }
        if self.capture_plan.is_some() {
            self.advance_capture_plan(event_loop);
        }
        match self.advance_look_sheet() {
            Ok(false) => {}
            Ok(true) => event_loop.exit(),
            Err(e) => {
                self.exit_error = Some(e);
                event_loop.exit();
            }
        }
    }

    pub(crate) fn take_exit_error(&mut self) -> Option<String> {
        self.exit_error.take()
    }

    pub(crate) fn handle_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        self.window_event(event_loop, window_id, event);
    }

    pub(crate) fn handle_about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.about_to_wait(event_loop);
    }
}

impl ApplicationHandler for StudioApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_visible(self.capture_plan.is_none())
            .with_title("AnatomicBodyCreatorStudio — DX12 Native")
            .with_inner_size(LogicalSize::new(
                f64::from(self.window_hint.width),
                f64::from(self.window_hint.height),
            ));
        if let (Some(x), Some(y)) = (self.window_hint.x, self.window_hint.y) {
            attrs = attrs.with_position(LogicalPosition::new(f64::from(x), f64::from(y)));
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.exit_error = Some(format!("create_window failed: {e}"));
                event_loop.exit();
                return;
            }
        };
        let sz = window.inner_size();
        let emb = StudioShaderSources::embedded();
        let src = StudioPipelineSources {
            shadow_depth: emb.shadow_depth,
            grid: emb.grid,
            pencil: emb.pencil,
            character_pbr_npr: emb.character_pbr_npr,
            outline_npr: emb.outline_npr,
            diegetic_ui_3d: emb.diegetic_ui_3d,
            ssao: emb.ssao,
            ssr_compose: emb.ssr_compose,
            oidn_denoise: emb.oidn_denoise,
            taa: emb.taa,
            dof: emb.dof,
            bloom_streak: emb.bloom_streak,
            aa_post: emb.aa_post,
            studio_dust: emb.studio_dust,
            picking: emb.picking,
            post_process: emb.post_process,
            overlay_2d: emb.overlay_2d,
        };
        let proc_assets = StudioProceduralAssets::generate();
        let dark_mips: Vec<(u32, &[Vec<[f32; 4]>; 6])> = proc_assets
            .env_dark_mips
            .iter()
            .map(|m| (m.size, &m.faces_rgba32f))
            .collect();
        let light_mips: Vec<(u32, &[Vec<[f32; 4]>; 6])> = proc_assets
            .env_light_mips
            .iter()
            .map(|m| (m.size, &m.faces_rgba32f))
            .collect();
        let proc_tex = StudioProceduralTextures {
            normal_size: proc_assets.normal_size,
            skin_normal_rgba8: &proc_assets.skin_normal_rgba8,
            muscle_normal_rgba8: &proc_assets.muscle_normal_rgba8,
            fabric_normal_rgba8: &proc_assets.fabric_normal_rgba8,
            env_dark_mips: &dark_mips,
            env_light_mips: &light_mips,
            noise_3d_size: proc_assets.noise_3d_size,
            noise_3d_r8: &proc_assets.noise_3d_r8,
        };
        match Dx12SurfaceSession::new_studio(&window, sz.width, sz.height, src, &proc_tex) {
            Ok(session) => {
                if self.ipc_enabled {
                    emit_ipc_message(&AppToTestbenchMessage::Ready {
                        pid: std::process::id(),
                        adapter: session.adapter_info.name.clone(),
                        backend: session.adapter_info.backend.label().to_owned(),
                        surface_size: [sz.width, sz.height],
                        isolation: self.overrides.isolation,
                        preset_name: self.overrides.preset_name.clone(),
                    });
                }
                info!(adapter = %session.adapter_info.name, "studio-app native DX12 initialized");
                self.gpu = Some(GpuState { window, session });
            }
            Err(e) => {
                self.exit_error = Some(format!("DX12 init failed: {e}"));
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        self.process_ipc_messages(event_loop);
        let (w, h) = self.gpu.as_ref().map_or((1280.0, 720.0), |g| {
            (g.session.width as f32, g.session.height as f32)
        });

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),
            WindowEvent::DroppedFile(path) => self.handle_dropped_file(path),
            // Windows sends a zero client area on minimize. Capture runs
            // keep the original target size throughout the full sequence.
            WindowEvent::Resized(size)
                if self.capture_plan.is_none() && size.width > 0 && size.height > 0 =>
            {
                if let Some(gpu) = &mut self.gpu {
                    if let Err(e) = gpu.session.resize(size.width, size.height) {
                        self.exit_error = Some(format!("DX12 resize failed: {e}"));
                        event_loop.exit();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::Tab if !event.repeat => self.toggle_preview(),
                        KeyCode::Escape if self.preview => self.toggle_preview(),
                        KeyCode::Escape if self.developer.is_some() => self.leave_developer(),
                        KeyCode::Space
                            if matches!(
                                self.screen,
                                AppScreen::Workspace | AppScreen::Developer
                            ) && !event.repeat =>
                        {
                            self.apply_action(UiAction::PauseScene, 0.0)
                        }
                        KeyCode::Period
                            if matches!(
                                self.screen,
                                AppScreen::Workspace | AppScreen::Developer
                            ) =>
                        {
                            self.apply_action(UiAction::StepScene, 0.0)
                        }
                        KeyCode::Escape => {
                            if self.screen != AppScreen::StartMenu {
                                self.apply_action(UiAction::Navigate(AppScreen::StartMenu), 0.0);
                            }
                        }
                        KeyCode::KeyS
                            if !event.repeat
                                && self.active_loader.is_none()
                                && self.modifiers.control_key()
                                && !self.modifiers.alt_key() =>
                        {
                            self.prompt_export_model_config();
                        }
                        KeyCode::KeyO
                            if !event.repeat
                                && self.active_loader.is_none()
                                && self.modifiers.control_key()
                                && !self.modifiers.alt_key() =>
                        {
                            self.prompt_import_model_config();
                        }
                        KeyCode::Digit1 => self
                            .camera
                            .fly_to(studio_schema::CameraPresetId::Front, 0.35),
                        KeyCode::Digit2 => self
                            .camera
                            .fly_to(studio_schema::CameraPresetId::Side, 0.35),
                        KeyCode::Digit3 => self
                            .camera
                            .fly_to(studio_schema::CameraPresetId::Back, 0.35),
                        KeyCode::Digit4 => {
                            self.camera.fly_to(studio_schema::CameraPresetId::Top, 0.35)
                        }
                        KeyCode::Digit5 => self
                            .camera
                            .fly_to(studio_schema::CameraPresetId::ThreeQuarter, 0.35),
                        KeyCode::Digit6 => self
                            .camera
                            .fly_to(studio_schema::CameraPresetId::Face, 0.35),
                        _ => {}
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor_inside = false;
                self.hovered_hit = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_inside = true;
                self.cursor_stirred = true;
                let prev = self.cursor_px;
                self.cursor_px = [position.x as f32, position.y as f32];
                let dx = self.cursor_px[0] - prev[0];
                let dy = self.cursor_px[1] - prev[1];

                if self.active_loader.is_none() {
                    if let Some((pid, hi, sid, min, max)) = self.active_slider {
                        if let Some(panel) = self.panels.iter().find(|p| p.id == pid) {
                            let (ro, rd) = self.cursor_ray(w, h);
                            if let Some((_, uv)) = ray_intersect_panel(ro, rd, panel.model) {
                                if let Some(hit) = panel.hits.get(hi) {
                                    let lu = (uv[0] - hit.uv_min[0])
                                        / (hit.uv_max[0] - hit.uv_min[0]).max(1e-5);
                                    self.apply_slider_value(
                                        sid,
                                        min + lu.clamp(0.0, 1.0) * (max - min),
                                    );
                                }
                            }
                        }
                    } else if self.orbit_dragging {
                        if dx.abs() + dy.abs() > 0.5 {
                            self.pointer_moved_while_down = true;
                        }
                        self.camera.orbit_delta(-dx * 0.007, dy * 0.006);
                    } else if self.pan_dragging {
                        self.camera.pan_delta(dx, dy);
                    } else {
                        let hit = self.hit_test_panels(w, h);
                        self.hovered_hit = hit.map(|(pid, hi, ..)| (pid, hi));
                        if menu::is_menu(self.screen) {
                            let nx = (self.cursor_px[0] / w.max(1.0)) * 2.0 - 1.0;
                            let ny = (self.cursor_px[1] / h.max(1.0)) * 2.0 - 1.0;
                            self.camera.set_parallax(nx * 0.055, -ny * 0.032);
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.active_loader.is_some() {
                    return;
                }
                match button {
                    MouseButton::Left => {
                        if state == ElementState::Pressed {
                            self.pointer_moved_while_down = false;
                            if let Some((pid, hi, uv, act, is_slider)) = self.hit_test_panels(w, h)
                            {
                                if is_slider {
                                    if let UiAction::SetSlider(sid, min, max) = act {
                                        self.active_slider = Some((pid, hi, sid, min, max));
                                    }
                                }
                                self.apply_action(act, uv[0]);
                            } else {
                                self.orbit_dragging = true;
                            }
                        } else {
                            if self.orbit_dragging && !self.pointer_moved_while_down {
                                self.pending_pick_uv = Some([
                                    self.cursor_px[0] / w.max(1.0),
                                    self.cursor_px[1] / h.max(1.0),
                                ]);
                            }
                            self.orbit_dragging = false;
                            self.active_slider = None;
                        }
                    }
                    MouseButton::Right => {
                        self.pan_dragging = state == ElementState::Pressed;
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.active_loader.is_none() {
                    let steps = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y as f32) * 0.02,
                    };
                    self.camera.zoom_delta(steps);
                }
            }
            WindowEvent::RedrawRequested if self.capture_plan.is_none() => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.process_ipc_messages(event_loop);
        if event_loop.exiting() {
            return;
        }
        if self.capture_plan.is_some() {
            // Hidden Win32 windows do not receive WM_PAINT. Advance the
            // finite capture plan directly at the end of each event batch.
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
            self.render_frame(event_loop);
        } else if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}
