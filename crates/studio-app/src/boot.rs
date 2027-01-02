//! Non-blocking async startup loader for `studio-app`.
//!
//! Creates a hidden Win32 window, brings up a minimal `new_ui_only` DX12 session (~60–100 ms),
//! draws Frame 0 of the Atelier startup loader before revealing the window, compiles all 42 HLSL
//! SM 5.1 stages + generates procedural textures + loads both `.abcs` sculpted models and the
//! initial painted atlas on parallel background threads, then runs incremental 4-step DX12
//! pipeline creation without starving the UI pump.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use studio_anatomy::blender_asset::couture::Atlas;
use studio_anatomy::{
    deform_sculpted_character, CausalDeformParams, CausalHashes, EvaluatedSculptedCharacter,
    SculptedCharacterAsset,
};
use studio_io::ResolvedStudioModel;
use studio_physics::SoftTissuePhysicsConfig;
use studio_render::{
    build_sculpted_stage_mesh, StudioProceduralAssets, StudioSceneMesh, StudioShaderSources,
};
use studio_rhi_dx12::{
    compile_studio_shaders, CompiledStudioShaders, Dx12SurfaceSession, StudioInitProgress,
    StudioPipelineSources, StudioProceduralTextures, STUDIO_INIT_TOTAL_STEPS,
};
use studio_schema::{AppScreen, CharacterGender, StudioOverrideBundle, UiLanguage, ViewStageMode};
use studio_ui::{
    build_startup_loader_overlay, startup_loader_clear_srgb, BootStageItem, BootStageStatus,
    StartupLoaderCache, StartupLoaderSnapshot, StudioFontSet,
};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::app::{
    find_asset_path, tr, BootedPayload, Desk, GpuState, StartupFade, StudioApp, WindowHint,
};

const FADE_OUT_DURATION: Duration = Duration::from_millis(240);

pub(crate) enum BootEvent {
    ShaderCompiled {
        done: usize,
        total: usize,
        label: &'static str,
    },
    ShadersReady(Box<CompiledStudioShaders>),
    ProceduralReady(Box<StudioProceduralAssets>),
    AbcsLoaded,
    SceneReady(Box<PreparedScene>),
    Failed(String),
}

pub(crate) struct PreparedScene {
    female_asset: Arc<SculptedCharacterAsset>,
    male_asset: Arc<SculptedCharacterAsset>,
    overrides: StudioOverrideBundle,
    screen: AppScreen,
    deform: CausalDeformParams,
    desk: Option<Desk>,
    hero: EvaluatedSculptedCharacter,
    causal: CausalHashes,
    scene_mesh: StudioSceneMesh,
    pre_atlas: Option<(u32, u32, Arc<[u8]>)>,
    outline_px: f32,
    light_azimuth_deg: f32,
    soft_physics: SoftTissuePhysicsConfig,
    last_model_path: Option<PathBuf>,
    last_model_dir: Option<PathBuf>,
    status_line: String,
}

/// Pure-Rust progress state machine for the 5-stage startup loader checklist.
pub(crate) struct BootProgressTracker {
    language: UiLanguage,
    adapter_name: String,
    started_at: Instant,
    shaders_done: usize,
    shaders_total: usize,
    shaders_ready: bool,
    last_shader_label: &'static str,
    procedural_ready: bool,
    abcs_loaded: bool,
    scene_ready: bool,
    gpu_steps_done: usize,
    gpu_steps_total: usize,
    gpu_ready: bool,
    failed: Option<String>,
    displayed_progress: f32,
}

impl BootProgressTracker {
    pub(crate) fn new(language: UiLanguage, adapter_name: String) -> Self {
        Self {
            language,
            adapter_name,
            started_at: Instant::now(),
            shaders_done: 0,
            shaders_total: 42,
            shaders_ready: false,
            last_shader_label: "",
            procedural_ready: false,
            abcs_loaded: false,
            scene_ready: false,
            gpu_steps_done: 0,
            gpu_steps_total: STUDIO_INIT_TOTAL_STEPS,
            gpu_ready: false,
            failed: None,
            displayed_progress: 0.08,
        }
    }

    pub(crate) fn apply_event(&mut self, ev: &BootEvent) {
        match ev {
            BootEvent::ShaderCompiled { done, total, label } => {
                self.shaders_done = *done;
                self.shaders_total = (*total).max(1);
                self.last_shader_label = label;
            }
            BootEvent::ShadersReady(_) => {
                self.shaders_done = self.shaders_total;
                self.shaders_ready = true;
            }
            BootEvent::ProceduralReady(_) => {
                self.procedural_ready = true;
            }
            BootEvent::AbcsLoaded => {
                self.abcs_loaded = true;
            }
            BootEvent::SceneReady(_) => {
                self.abcs_loaded = true;
                self.scene_ready = true;
            }
            BootEvent::Failed(msg) => {
                self.failed = Some(msg.clone());
            }
        }
    }

    pub(crate) fn set_gpu_step(&mut self, completed_steps: usize, total_steps: usize) {
        self.gpu_steps_done = completed_steps;
        self.gpu_steps_total = total_steps.max(1);
        if completed_steps >= self.gpu_steps_total {
            self.gpu_ready = true;
        }
    }

    pub(crate) fn mark_gpu_ready(&mut self) {
        self.gpu_steps_done = self.gpu_steps_total;
        self.gpu_ready = true;
    }

    #[must_use]
    pub(crate) fn target_progress(&self) -> f32 {
        let core = 0.08_f32;
        let shaders = if self.shaders_ready {
            0.38
        } else {
            0.38 * (self.shaders_done as f32 / self.shaders_total.max(1) as f32).clamp(0.0, 1.0)
        };
        let proc_tex = if self.procedural_ready { 0.12 } else { 0.0 };
        let assets = if self.scene_ready {
            0.26
        } else if self.abcs_loaded {
            0.16
        } else {
            0.0
        };
        let gpu = if self.gpu_ready {
            0.16
        } else {
            0.16 * (self.gpu_steps_done as f32 / self.gpu_steps_total.max(1) as f32).clamp(0.0, 1.0)
        };
        (core + shaders + proc_tex + assets + gpu).clamp(0.0, 1.0)
    }

    pub(crate) fn update_display(&mut self, dt_sec: f32, reduced_motion: bool) {
        let target = self.target_progress();
        if reduced_motion {
            self.displayed_progress = target;
            return;
        }
        let k = (dt_sec.clamp(0.001, 0.1) * 9.0).clamp(0.0, 1.0);
        self.displayed_progress += (target - self.displayed_progress) * k;
        if (target - self.displayed_progress).abs() < 0.002 {
            self.displayed_progress = target;
        }
    }

    #[must_use]
    pub(crate) fn active_detail(&self) -> String {
        let lang = self.language;
        if let Some(ref err) = self.failed {
            return format!("{}: {err}", tr(lang, "Ошибка", "Error"));
        }
        if !self.shaders_ready {
            if self.last_shader_label.is_empty() {
                return tr(
                    lang,
                    "Компиляция шейдеров HLSL SM 5.1...",
                    "Compiling HLSL SM 5.1 shaders...",
                )
                .to_owned();
            }
            return format!(
                "{} ({})...",
                tr(lang, "Компиляция HLSL", "Compiling HLSL"),
                self.last_shader_label
            );
        }
        if !self.procedural_ready {
            return tr(
                lang,
                "Генерация PMREM и карт микрорельефа...",
                "Generating PMREM & micro-normal maps...",
            )
            .to_owned();
        }
        if !self.gpu_ready {
            return format!(
                "{} ({}/{})...",
                tr(lang, "Создание пайплайнов DX12", "Building DX12 pipelines"),
                self.gpu_steps_done.min(self.gpu_steps_total),
                self.gpu_steps_total
            );
        }
        if !self.abcs_loaded {
            return tr(
                lang,
                "Загрузка скульпт-моделей ABCS...",
                "Loading ABCS sculpted models...",
            )
            .to_owned();
        }
        if !self.scene_ready {
            return tr(
                lang,
                "Сборка персонажа, скелета и атласа...",
                "Building character rig & atlas...",
            )
            .to_owned();
        }
        tr(lang, "Запуск студии...", "Launching studio...").to_owned()
    }

    #[must_use]
    pub(crate) fn stages(&self) -> Vec<BootStageItem> {
        let lang = self.language;
        let done_lbl = tr(lang, "Готово", "Done");

        let shader_item = if self.shaders_ready {
            BootStageItem {
                label: tr(lang, "Шейдеры HLSL SM 5.1", "HLSL SM 5.1 shaders").to_owned(),
                detail: format!("{} / {}", self.shaders_total, self.shaders_total),
                status: BootStageStatus::Done,
            }
        } else {
            BootStageItem {
                label: tr(lang, "Шейдеры HLSL SM 5.1", "HLSL SM 5.1 shaders").to_owned(),
                detail: format!("{} / {}", self.shaders_done, self.shaders_total),
                status: BootStageStatus::Active,
            }
        };

        let proc_item = if self.procedural_ready {
            BootStageItem {
                label: tr(
                    lang,
                    "Процедурные текстуры и IBL",
                    "Procedural textures & IBL",
                )
                .to_owned(),
                detail: done_lbl.to_owned(),
                status: BootStageStatus::Done,
            }
        } else {
            BootStageItem {
                label: tr(
                    lang,
                    "Процедурные текстуры и IBL",
                    "Procedural textures & IBL",
                )
                .to_owned(),
                detail: tr(lang, "PMREM · Sobel · 3D", "PMREM · Sobel · 3D").to_owned(),
                status: BootStageStatus::Active,
            }
        };

        let asset_item = if self.scene_ready {
            BootStageItem {
                label: tr(lang, "Модели ABCS и сцена", "ABCS models & scene").to_owned(),
                detail: done_lbl.to_owned(),
                status: BootStageStatus::Done,
            }
        } else if self.abcs_loaded {
            BootStageItem {
                label: tr(lang, "Модели ABCS и сцена", "ABCS models & scene").to_owned(),
                detail: tr(lang, "Атлас и сетки", "Atlas & meshes").to_owned(),
                status: BootStageStatus::Active,
            }
        } else {
            BootStageItem {
                label: tr(lang, "Модели ABCS и сцена", "ABCS models & scene").to_owned(),
                detail: "female / male".to_owned(),
                status: BootStageStatus::Active,
            }
        };

        let gpu_item = if self.gpu_ready {
            BootStageItem {
                label: tr(lang, "Конвейер DX12 и VRAM", "DX12 pipelines & VRAM").to_owned(),
                detail: done_lbl.to_owned(),
                status: BootStageStatus::Done,
            }
        } else if self.shaders_ready && self.procedural_ready {
            BootStageItem {
                label: tr(lang, "Конвейер DX12 и VRAM", "DX12 pipelines & VRAM").to_owned(),
                detail: format!("{} / {}", self.gpu_steps_done, self.gpu_steps_total),
                status: BootStageStatus::Active,
            }
        } else {
            BootStageItem {
                label: tr(lang, "Конвейер DX12 и VRAM", "DX12 pipelines & VRAM").to_owned(),
                detail: tr(lang, "Ожидание", "Pending").to_owned(),
                status: BootStageStatus::Pending,
            }
        };

        vec![
            BootStageItem {
                label: tr(lang, "DirectX 12 и окно", "DirectX 12 & window").to_owned(),
                detail: "DX12 Native".to_owned(),
                status: BootStageStatus::Done,
            },
            shader_item,
            proc_item,
            asset_item,
            gpu_item,
        ]
    }

    #[must_use]
    pub(crate) fn elapsed_sec(&self) -> f32 {
        self.started_at.elapsed().as_secs_f32()
    }
}

struct BootSession {
    window: Arc<Window>,
    session: Dx12SurfaceSession,
    fonts: StudioFontSet,
    cache: StartupLoaderCache,
    tracker: BootProgressTracker,
    rx: Receiver<BootEvent>,
    last_frame_at: Instant,
    compiled_shaders: Option<CompiledStudioShaders>,
    proc_assets: Option<Box<StudioProceduralAssets>>,
    scene_data: Option<Box<PreparedScene>>,
    gpu_init_started: bool,
    overrides: StudioOverrideBundle,
    ipc_enabled: bool,
    start_developer: bool,
    window_hint: WindowHint,
}

impl BootSession {
    fn render_loader(&mut self, alpha: f32) -> Result<(), String> {
        let lang = self.tracker.language;
        let theme = self.overrides.theme;
        let accent_hex = self.overrides.accent.resolve_hex(theme);
        let stages = self.tracker.stages();
        let active_detail = self.tracker.active_detail();
        let snap = StartupLoaderSnapshot {
            title: "AnatomicBodyCreatorStudio",
            subtitle: tr(
                lang,
                "Загрузка графического движка и ресурсов",
                "Loading graphics engine & assets",
            ),
            active_detail: &active_detail,
            progress: self.tracker.displayed_progress,
            stages: &stages,
            adapter_name: &self.tracker.adapter_name,
            elapsed_sec: self.tracker.elapsed_sec(),
            theme,
            accent_hex,
            reduced_motion: self.overrides.reduced_motion,
            fade_alpha: alpha,
        };
        let dpr = self.window.scale_factor() as f32;
        let batch = build_startup_loader_overlay(
            self.session.width,
            self.session.height,
            dpr,
            &snap,
            &self.fonts,
            &mut self.cache,
        );
        self.session
            .render_ui_only_frame(startup_loader_clear_srgb(theme), &batch)
            .map_err(|e| format!("DX12 startup loader frame failed: {e}"))
    }
}

enum ShellPhase {
    Pending {
        overrides: Box<StudioOverrideBundle>,
        has_override_overlay: bool,
        ipc_enabled: bool,
        start_developer: bool,
        initial_model: Option<Box<(PathBuf, ResolvedStudioModel)>>,
        window_hint: WindowHint,
    },
    Booting(Box<BootSession>),
    Running(Box<StudioApp>),
}

struct StudioLauncher {
    phase: ShellPhase,
    exit_error: Option<String>,
}

fn spawn_boot_workers(
    tx: mpsc::Sender<BootEvent>,
    overrides: StudioOverrideBundle,
    is_automated: bool,
    start_developer: bool,
    initial_model: Option<(PathBuf, ResolvedStudioModel)>,
) {
    // 1. Parallel HLSL SM 5.1 compilation
    let tx_sh = tx.clone();
    let _ = thread::Builder::new()
        .name("boot-shaders".to_owned())
        .spawn(move || {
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
            let tx_cb = tx_sh.clone();
            match compile_studio_shaders(src, move |done, total, label| {
                let _ = tx_cb.send(BootEvent::ShaderCompiled { done, total, label });
            }) {
                Ok(compiled) => {
                    let _ = tx_sh.send(BootEvent::ShadersReady(Box::new(compiled)));
                }
                Err(e) => {
                    let _ = tx_sh.send(BootEvent::Failed(format!("HLSL compile error: {e}")));
                }
            }
        });

    // 2. Procedural PMREM cubemaps, Sobel micro-normals & 3D noise
    let tx_pr = tx.clone();
    let _ = thread::Builder::new()
        .name("boot-procedural".to_owned())
        .spawn(move || {
            let assets = StudioProceduralAssets::generate();
            let _ = tx_pr.send(BootEvent::ProceduralReady(Box::new(assets)));
        });

    // 3. Sculpted ABCS models (parallel) + initial character evaluation + painted atlas
    let tx_ab = tx;
    let _ = thread::Builder::new()
        .name("boot-assets".to_owned())
        .spawn(move || {
            let female_path = match find_asset_path("female_canon.abcs") {
                Ok(p) => p,
                Err(e) => {
                    let _ = tx_ab.send(BootEvent::Failed(e));
                    return;
                }
            };
            let male_path = match find_asset_path("male_canon.abcs") {
                Ok(p) => p,
                Err(e) => {
                    let _ = tx_ab.send(BootEvent::Failed(e));
                    return;
                }
            };
            let (female_res, male_res) = thread::scope(|scope| {
                let m = scope.spawn(|| SculptedCharacterAsset::load_studio(&male_path));
                let f = SculptedCharacterAsset::load_studio(&female_path);
                let m = m
                    .join()
                    .map_err(|_| "male_canon.abcs loader thread panicked".to_owned())
                    .and_then(|r| r.map_err(|e| format!("failed to load male_canon.abcs: {e}")));
                let f = f.map_err(|e| format!("failed to load female_canon.abcs: {e}"));
                (f, m)
            });
            let female_asset = match female_res {
                Ok(a) => Arc::new(a),
                Err(e) => {
                    let _ = tx_ab.send(BootEvent::Failed(e));
                    return;
                }
            };
            let male_asset = match male_res {
                Ok(a) => Arc::new(a),
                Err(e) => {
                    let _ = tx_ab.send(BootEvent::Failed(e));
                    return;
                }
            };
            let _ = tx_ab.send(BootEvent::AbcsLoaded);

            let mut overrides = overrides;
            let (
                screen,
                deform,
                desk,
                outline_px,
                light_azimuth_deg,
                soft_physics,
                last_model_path,
                last_model_dir,
                status_line,
            ) = if let Some((path, model)) = initial_model {
                overrides.rig.gender = model.gender;
                overrides.rig.style = model.style;
                overrides.render.aa_mode = overrides.render.quality.default_aa(model.style);
                overrides.render.detail_level = model.detail_level;
                let file_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("model.json");
                let status = format!("{}: {file_name}", tr(UiLanguage::Ru, "Загружено", "Loaded"));
                let dir = path.parent().map(Path::to_path_buf);
                (
                    AppScreen::Workspace,
                    model.deform,
                    None,
                    model.outline_px,
                    model.light_azimuth_deg,
                    model.soft_physics,
                    Some(path),
                    dir,
                    status,
                )
            } else {
                let (screen, deform, desk) =
                    StudioApp::initial_screen_state(&mut overrides, is_automated, true);
                (
                    screen,
                    deform,
                    desk,
                    1.15,
                    32.0,
                    SoftTissuePhysicsConfig::default(),
                    None,
                    None,
                    "Готово · DX12".to_owned(),
                )
            };
            let detail = overrides.render.detail_level;
            let active_asset = match overrides.rig.gender {
                CharacterGender::Female => &female_asset,
                CharacterGender::Male => &male_asset,
            };
            let hero = deform_sculpted_character(active_asset, &deform, detail);
            let causal = desk.as_ref().map_or(hero.causal_hashes, |waiting| {
                deform_sculpted_character(active_asset, &waiting.deform, detail).causal_hashes
            });
            let scene_mesh = if start_developer {
                StudioSceneMesh::default()
            } else {
                build_sculpted_stage_mesh(ViewStageMode::Single, false, &hero, None)
            };
            let pre_atlas = if !start_developer && deform.needs_atlas() {
                let key = Atlas::key(&deform);
                let atlas = Atlas::render(&deform, 2048);
                Some((key, atlas.size, Arc::from(atlas.rgba8)))
            } else {
                None
            };
            let _ = tx_ab.send(BootEvent::SceneReady(Box::new(PreparedScene {
                female_asset,
                male_asset,
                overrides,
                screen,
                deform,
                desk,
                hero,
                causal,
                scene_mesh,
                pre_atlas,
                outline_px,
                light_azimuth_deg,
                soft_physics,
                last_model_path,
                last_model_dir,
                status_line,
            })));
        });
}

impl ApplicationHandler for StudioLauncher {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let ShellPhase::Pending {
            overrides,
            has_override_overlay,
            ipc_enabled,
            start_developer,
            initial_model,
            window_hint,
        } = &mut self.phase
        else {
            return;
        };
        let overrides = overrides.as_ref().clone();
        let has_override_overlay = *has_override_overlay;
        let ipc_enabled = *ipc_enabled;
        let start_developer = *start_developer;
        let initial_model = initial_model.take().map(|b| *b);
        let window_hint = *window_hint;

        let mut attrs = Window::default_attributes()
            .with_visible(false)
            .with_title("AnatomicBodyCreatorStudio — DX12 Native")
            .with_inner_size(LogicalSize::new(
                f64::from(window_hint.width),
                f64::from(window_hint.height),
            ));
        if let (Some(x), Some(y)) = (window_hint.x, window_hint.y) {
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
        let session =
            match Dx12SurfaceSession::new_ui_only(&window, sz.width, sz.height, emb.overlay_2d) {
                Ok(s) => s,
                Err(e) => {
                    self.exit_error = Some(format!("DX12 init failed: {e}"));
                    event_loop.exit();
                    return;
                }
            };

        let (tx, rx) = mpsc::channel();
        let is_automated = has_override_overlay || ipc_enabled;
        spawn_boot_workers(
            tx,
            overrides.clone(),
            is_automated,
            start_developer,
            initial_model,
        );

        let tracker = BootProgressTracker::new(UiLanguage::Ru, session.adapter_info.name.clone());
        let mut boot = Box::new(BootSession {
            window: Arc::clone(&window),
            session,
            fonts: StudioFontSet::load_system(),
            cache: StartupLoaderCache::default(),
            tracker,
            rx,
            last_frame_at: Instant::now(),
            compiled_shaders: None,
            proc_assets: None,
            scene_data: None,
            gpu_init_started: false,
            overrides,
            ipc_enabled,
            start_developer,
            window_hint,
        });

        // Paint Frame 0 BEFORE revealing the Win32 window so there is zero white/black flash.
        if let Err(e) = boot.render_loader(1.0) {
            self.exit_error = Some(e);
            event_loop.exit();
            return;
        }
        window.set_visible(true);
        window.request_redraw();
        self.phase = ShellPhase::Booting(boot);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        match &mut self.phase {
            ShellPhase::Pending { .. } => {}
            ShellPhase::Running(app) => {
                app.handle_window_event(event_loop, window_id, event);
                if let Some(err) = app.take_exit_error() {
                    self.exit_error = Some(err);
                }
            }
            ShellPhase::Booting(boot) => match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                    if let Err(e) = boot.session.resize(size.width, size.height) {
                        self.exit_error = Some(format!("DX12 resize failed: {e}"));
                        event_loop.exit();
                    }
                }
                WindowEvent::RedrawRequested => {
                    let now = Instant::now();
                    let dt = (now - boot.last_frame_at).as_secs_f32();
                    boot.last_frame_at = now;

                    while let Ok(ev) = boot.rx.try_recv() {
                        boot.tracker.apply_event(&ev);
                        match ev {
                            BootEvent::ShadersReady(c) => boot.compiled_shaders = Some(*c),
                            BootEvent::ProceduralReady(p) => boot.proc_assets = Some(p),
                            BootEvent::SceneReady(s) => boot.scene_data = Some(s),
                            BootEvent::Failed(msg) => {
                                self.exit_error = Some(msg);
                                event_loop.exit();
                                return;
                            }
                            BootEvent::ShaderCompiled { .. } | BootEvent::AbcsLoaded => {}
                        }
                    }

                    if !boot.gpu_init_started {
                        if let (Some(compiled), true) =
                            (boot.compiled_shaders.take(), boot.proc_assets.is_some())
                        {
                            boot.session.begin_studio_init(compiled);
                            boot.gpu_init_started = true;
                        }
                    }

                    if boot.gpu_init_started && !boot.session.is_studio_ready() {
                        if let Some(ref pa) = boot.proc_assets {
                            let dark_mips: Vec<(u32, &[Vec<[f32; 4]>; 6])> = pa
                                .env_dark_mips
                                .iter()
                                .map(|m| (m.size, &m.faces_rgba32f))
                                .collect();
                            let light_mips: Vec<(u32, &[Vec<[f32; 4]>; 6])> = pa
                                .env_light_mips
                                .iter()
                                .map(|m| (m.size, &m.faces_rgba32f))
                                .collect();
                            let proc_tex = StudioProceduralTextures {
                                normal_size: pa.normal_size,
                                skin_normal_rgba8: &pa.skin_normal_rgba8,
                                muscle_normal_rgba8: &pa.muscle_normal_rgba8,
                                fabric_normal_rgba8: &pa.fabric_normal_rgba8,
                                env_dark_mips: &dark_mips,
                                env_light_mips: &light_mips,
                                noise_3d_size: pa.noise_3d_size,
                                noise_3d_r8: &pa.noise_3d_r8,
                            };
                            match boot.session.step_studio_init(&proc_tex) {
                                Ok(StudioInitProgress::InProgress {
                                    completed_steps,
                                    total_steps,
                                }) => {
                                    boot.tracker.set_gpu_step(completed_steps, total_steps);
                                }
                                Ok(StudioInitProgress::Ready) => {
                                    boot.tracker.mark_gpu_ready();
                                }
                                Err(e) => {
                                    self.exit_error =
                                        Some(format!("DX12 pipeline init failed: {e}"));
                                    event_loop.exit();
                                    return;
                                }
                            }
                        }
                    }

                    boot.tracker
                        .update_display(dt, boot.overrides.reduced_motion);

                    if boot.session.is_studio_ready() && boot.scene_data.is_some() {
                        let placeholder = ShellPhase::Pending {
                            overrides: Box::new(boot.overrides.clone()),
                            has_override_overlay: false,
                            ipc_enabled: false,
                            start_developer: false,
                            initial_model: None,
                            window_hint: boot.window_hint,
                        };
                        let ShellPhase::Booting(done) =
                            std::mem::replace(&mut self.phase, placeholder)
                        else {
                            unreachable!("checked Booting");
                        };
                        let scene = *done.scene_data.expect("checked");
                        let fade =
                            (!done.overrides.reduced_motion && !done.ipc_enabled).then(|| {
                                let lang = done.tracker.language;
                                StartupFade {
                                    started_at: Instant::now(),
                                    duration: FADE_OUT_DURATION,
                                    title: "AnatomicBodyCreatorStudio".to_owned(),
                                    subtitle: tr(
                                        lang,
                                        "Загрузка графического движка и ресурсов",
                                        "Loading graphics engine & assets",
                                    )
                                    .to_owned(),
                                    active_detail: tr(lang, "Готово", "Ready").to_owned(),
                                    stages: done.tracker.stages(),
                                    adapter_name: done.tracker.adapter_name.clone(),
                                    boot_elapsed_sec: done.tracker.elapsed_sec(),
                                }
                            });
                        let window_clone = Arc::clone(&done.window);
                        let payload = BootedPayload {
                            female_asset: scene.female_asset,
                            male_asset: scene.male_asset,
                            overrides: scene.overrides,
                            screen: scene.screen,
                            deform: scene.deform,
                            desk: scene.desk,
                            hero: scene.hero,
                            causal: scene.causal,
                            scene_mesh: scene.scene_mesh,
                            pre_atlas: scene.pre_atlas,
                            gpu: GpuState {
                                window: done.window,
                                session: done.session,
                            },
                            fonts: done.fonts,
                            startup_loader_cache: done.cache,
                            startup_fade: fade,
                            ipc_enabled: done.ipc_enabled,
                            start_developer: done.start_developer,
                            window_hint: done.window_hint,
                            outline_px: scene.outline_px,
                            light_azimuth_deg: scene.light_azimuth_deg,
                            soft_physics: scene.soft_physics,
                            last_model_path: scene.last_model_path,
                            last_model_dir: scene.last_model_dir,
                            status_line: scene.status_line,
                        };
                        match StudioApp::from_booted(payload) {
                            Ok(app) => {
                                self.phase = ShellPhase::Running(Box::new(app));
                                window_clone.request_redraw();
                            }
                            Err(e) => {
                                self.exit_error = Some(e);
                                event_loop.exit();
                            }
                        }
                        return;
                    }

                    if let Err(e) = boot.render_loader(1.0) {
                        self.exit_error = Some(e);
                        event_loop.exit();
                    }
                }
                _ => {}
            },
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match &mut self.phase {
            ShellPhase::Pending { .. } => {}
            ShellPhase::Booting(boot) => {
                boot.window.request_redraw();
            }
            ShellPhase::Running(app) => {
                app.handle_about_to_wait(event_loop);
                if let Some(err) = app.take_exit_error() {
                    self.exit_error = Some(err);
                }
            }
        }
    }
}

/// Runs `studio-app` through the non-blocking native DX12 startup loader.
pub(crate) fn run_with_startup_loader(
    overrides: StudioOverrideBundle,
    has_override_overlay: bool,
    ipc_enabled: bool,
    start_developer: bool,
    initial_model: Option<(PathBuf, ResolvedStudioModel)>,
    window_hint: WindowHint,
) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("EventLoop init failed: {e}"))?;
    let mut launcher = StudioLauncher {
        phase: ShellPhase::Pending {
            overrides: Box::new(overrides),
            has_override_overlay,
            ipc_enabled,
            start_developer,
            initial_model: initial_model.map(Box::new),
            window_hint,
        },
        exit_error: None,
    };
    event_loop
        .run_app(&mut launcher)
        .map_err(|e| format!("EventLoop run failed: {e}"))?;
    if let Some(err) = launcher.exit_error {
        Err(err)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_tracker_progress_is_monotonic_and_covers_all_stages() {
        let mut t = BootProgressTracker::new(UiLanguage::Ru, "Test Adapter".to_owned());
        let p0 = t.target_progress();
        assert!(p0 > 0.0 && p0 < 0.2);

        t.apply_event(&BootEvent::ShaderCompiled {
            done: 21,
            total: 42,
            label: "char_ps",
        });
        let p1 = t.target_progress();
        assert!(p1 > p0);
        assert!(t.active_detail().contains("char_ps"));

        let (tx, _rx) = mpsc::channel::<()>();
        drop(tx);
        t.shaders_done = 42;
        t.shaders_ready = true;
        let p2 = t.target_progress();
        assert!(p2 > p1);

        t.apply_event(&BootEvent::ProceduralReady(Box::new(
            StudioProceduralAssets::generate(),
        )));
        let p3 = t.target_progress();
        assert!(p3 > p2);

        t.apply_event(&BootEvent::AbcsLoaded);
        let p4 = t.target_progress();
        assert!(p4 > p3);

        t.scene_ready = true;
        let p5 = t.target_progress();
        assert!(p5 > p4);

        t.set_gpu_step(2, 4);
        let p6 = t.target_progress();
        assert!(p6 > p5);

        t.mark_gpu_ready();
        let p7 = t.target_progress();
        assert!((p7 - 1.0).abs() < 1e-5);
        assert!(t.stages().iter().all(|s| s.status == BootStageStatus::Done));
    }

    #[test]
    fn boot_tracker_reduced_motion_snaps_and_reports_errors() {
        let mut t = BootProgressTracker::new(UiLanguage::En, "WARP".to_owned());
        t.shaders_done = 42;
        t.shaders_ready = true;
        t.update_display(0.016, true);
        assert!((t.displayed_progress - t.target_progress()).abs() < 1e-5);

        t.apply_event(&BootEvent::Failed("missing abcs".to_owned()));
        assert!(t.active_detail().contains("missing abcs"));
    }
}
