use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use egui::{Color32, RichText, ScrollArea};
use studio_io::{
    load_override_bundle, load_signoff_report, render_markdown_report, save_signoff_report,
};
use studio_render::OVERLAY_2D_HLSL;
use studio_rhi::{OverlayDrawBatch, OverlayDrawCmd, OverlayTextureUpdate, OverlayVertex};
use studio_rhi_dx12::Dx12SurfaceSession;
use studio_schema::{
    hex_to_linear_rgba, AaMode, AccentPreset, AppToTestbenchMessage, BackgroundSource,
    BlenderMcpRole, CameraPresetId, CheckExecutionStatus, CheckResultSummary, HairstylePreset,
    OutfitPreset, QualityPreset, StageGateSummary, StageId, StageIsolationMode, StageSignoffReport,
    StudioOverrideBundle, StudioThemeMode, StudioThemePalette, StyleProfile, TestbenchManifest,
    TestbenchToAppMessage, UserVerdict, UxStage,
};
use studio_ui::{apply_studio_theme, configure_studio_fonts};
use tracing::{error, info};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::checks::{run_all_checks, run_checks_for_stage, CheckOptions};
use crate::runner::{
    resolve_studio_app_binary, AppProcessController, LaunchWindowHint, ProcessPollResult,
};

const OVERRIDE_PRESET_FILES: [(StageId, &str); 8] = [
    (StageId::M0, "m0_baseline.ron"),
    (StageId::M1, "m1_rig_isolation.ron"),
    (StageId::M2, "m2_drafting_board.ron"),
    (StageId::M3, "m3_muscles_xpbd.ron"),
    (StageId::M4, "m4_skin_layer_peeler.ron"),
    (StageId::M5, "m5_anime_npr.ron"),
    (StageId::M6, "m6_export_roundtrip.ron"),
    (StageId::M7, "m7_python_bridge.ron"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CenterTab {
    Overrides,
    Requirements,
    Checks,
    BlenderMcp,
}

#[derive(Clone, Debug, Default)]
struct LiveAppTelemetry {
    adapter: String,
    backend: String,
    fps: u32,
    frame_ms: f32,
    low_1_fps: u32,
    frame_index: u64,
    active_preset: Option<CameraPresetId>,
    active_theme: Option<StudioThemeMode>,
    isolation: Option<StageIsolationMode>,
    preset_name: String,
    render_graph_passes: Vec<String>,
    last_override_ack: String,
    last_ping_rtt_ms: Option<f64>,
}

struct GpuUiState {
    window: Arc<Window>,
    session: Dx12SurfaceSession,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_textures: BTreeMap<u64, (u32, u32, Vec<u8>)>,
    pending_textures_delta: egui::TexturesDelta,
}

fn map_egui_tex_id(id: egui::TextureId) -> u64 {
    match id {
        egui::TextureId::Managed(v) => v + 1000,
        egui::TextureId::User(v) => v + 1_000_000,
    }
}

fn egui_to_overlay_batch(
    egui_textures: &mut BTreeMap<u64, (u32, u32, Vec<u8>)>,
    pending_delta: &mut egui::TexturesDelta,
    paint_jobs: &[egui::ClippedPrimitive],
    ppp: f32,
    surf_w: u32,
    surf_h: u32,
) -> OverlayDrawBatch {
    let mut batch = OverlayDrawBatch::default();

    for (id, deltas) in pending_delta.set.drain() {
        let tid = map_egui_tex_id(id);
        for delta in deltas {
            let (dw, dh, src_rgba) = match delta.image {
                egui::ImageData::Color(ref img) => {
                    let pixels = img.pixels();
                    let size = img.resolution();
                    let mut buf = Vec::with_capacity(pixels.len() * 4);
                    for p in pixels {
                        buf.extend_from_slice(&p.to_array());
                    }
                    (size[0] as u32, size[1] as u32, buf)
                }
            };
            if let Some([px, py]) = delta.pos {
                if let Some((tw, th, dst)) = egui_textures.get_mut(&tid) {
                    for row in 0..dh {
                        let dy = py as u32 + row;
                        if dy >= *th {
                            break;
                        }
                        for col in 0..dw {
                            let dx = px as u32 + col;
                            if dx >= *tw {
                                break;
                            }
                            let si = ((row * dw + col) * 4) as usize;
                            let di = ((dy * (*tw) + dx) * 4) as usize;
                            dst[di..di + 4].copy_from_slice(&src_rgba[si..si + 4]);
                        }
                    }
                    batch.texture_updates.push(OverlayTextureUpdate {
                        texture_id: tid,
                        width: *tw,
                        height: *th,
                        rgba8: dst.clone(),
                    });
                }
            } else {
                egui_textures.insert(tid, (dw, dh, src_rgba.clone()));
                batch.texture_updates.push(OverlayTextureUpdate {
                    texture_id: tid,
                    width: dw,
                    height: dh,
                    rgba8: src_rgba,
                });
            }
        }
    }

    for id in pending_delta.free.drain() {
        let tid = map_egui_tex_id(id);
        egui_textures.remove(&tid);
        batch.freed_textures.push(tid);
    }

    for job in paint_jobs {
        if let egui::epaint::Primitive::Mesh(mesh) = &job.primitive {
            if mesh.indices.is_empty() || mesh.vertices.is_empty() {
                continue;
            }
            let min_x = (job.clip_rect.min.x * ppp).floor().max(0.0) as u32;
            let min_y = (job.clip_rect.min.y * ppp).floor().max(0.0) as u32;
            let max_x = (job.clip_rect.max.x * ppp).ceil().min(surf_w as f32) as u32;
            let max_y = (job.clip_rect.max.y * ppp).ceil().min(surf_h as f32) as u32;
            if max_x <= min_x || max_y <= min_y {
                continue;
            }
            let base = batch.vertices.len() as u32;
            let idx_off = batch.indices.len() as u32;
            for v in &mesh.vertices {
                batch.vertices.push(OverlayVertex {
                    pos: [v.pos.x * ppp, v.pos.y * ppp],
                    uv: [v.uv.x, v.uv.y],
                    color: v.color.to_array(),
                });
            }
            for &i in &mesh.indices {
                batch.indices.push(base + i);
            }
            batch.cmds.push(OverlayDrawCmd {
                texture_id: map_egui_tex_id(mesh.texture_id),
                scissor_px: [min_x, min_y, max_x, max_y],
                index_offset: idx_off,
                index_count: mesh.indices.len() as u32,
            });
        }
    }

    batch
}

pub struct TestbenchApp {
    workspace_root: PathBuf,
    report_dir: PathBuf,
    app_bin_override: Option<PathBuf>,
    manifest: TestbenchManifest,
    signoff: StageSignoffReport,
    checks: Vec<CheckResultSummary>,
    selected_stage: StageId,
    active_tab: CenterTab,
    overrides: StudioOverrideBundle,
    auto_send_overrides: bool,
    child_app: Option<AppProcessController>,
    last_exit_status: String,
    live_telemetry: LiveAppTelemetry,
    ipc_log: VecDeque<String>,
    ping_seq: u64,
    pending_ping_sent_at: Option<(u64, Instant)>,
    gpu: Option<GpuUiState>,
    status_message: String,
    smoke_mode: bool,
    smoke_frames_rendered: u32,
    exit_error: Option<String>,
}

impl TestbenchApp {
    pub fn new(
        workspace_root: PathBuf,
        report_dir: PathBuf,
        app_bin_override: Option<PathBuf>,
        manifest: TestbenchManifest,
        smoke_mode: bool,
    ) -> Self {
        let signoff_path = report_dir.join("signoff.json");
        let (signoff, status_message) = match load_signoff_report(&signoff_path) {
            Ok(s) => (
                s,
                "Готово. Нажмите «Запустить studio-app», чтобы открыть 3D-приложение с подменёнными данными."
                    .to_owned(),
            ),
            Err(e) => (
                StageSignoffReport::default(),
                format!("Ошибка чтения signoff.json ({e}). Используется пустой отчёт."),
            ),
        };
        let overrides = Self::load_stage_fixture(&workspace_root, StageId::M0);
        Self {
            workspace_root,
            report_dir,
            app_bin_override,
            manifest,
            signoff,
            checks: Vec::new(),
            selected_stage: StageId::M0,
            active_tab: CenterTab::Overrides,
            overrides,
            auto_send_overrides: true,
            child_app: None,
            last_exit_status: "Остановлено".to_owned(),
            live_telemetry: LiveAppTelemetry::default(),
            ipc_log: VecDeque::with_capacity(48),
            ping_seq: 0,
            pending_ping_sent_at: None,
            gpu: None,
            status_message,
            smoke_mode,
            smoke_frames_rendered: 0,
            exit_error: None,
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("EventLoop init failed: {e}"))?;
        event_loop
            .run_app(&mut self)
            .map_err(|e| format!("EventLoop run failed: {e}"))?;
        if let Some(ctrl) = self.child_app.as_mut() {
            ctrl.stop();
        }
        if let Some(err) = self.exit_error {
            Err(err)
        } else {
            Ok(())
        }
    }

    fn load_stage_fixture(workspace_root: &Path, stage: StageId) -> StudioOverrideBundle {
        if let Some((_, file_name)) = OVERRIDE_PRESET_FILES.iter().find(|(id, _)| *id == stage) {
            let path = workspace_root
                .join("assets")
                .join("testbench")
                .join("overrides")
                .join(file_name);
            if let Ok(bundle) = load_override_bundle(&path) {
                return bundle;
            }
        }
        StudioOverrideBundle::for_stage(stage)
    }

    fn push_log(&mut self, line: String) {
        if self.ipc_log.len() >= 48 {
            self.ipc_log.pop_front();
        }
        self.ipc_log.push_back(line);
    }

    fn check_options(&self) -> CheckOptions {
        CheckOptions {
            allow_gpu: true,
            app_bin_override: self.app_bin_override.clone(),
            report_dir: self.report_dir.clone(),
        }
    }

    fn launch_studio_app(&mut self) {
        if let Some(ctrl) = self.child_app.as_mut() {
            ctrl.stop();
        }
        self.child_app = None;
        self.live_telemetry = LiveAppTelemetry::default();

        let app_bin =
            match resolve_studio_app_binary(&self.workspace_root, self.app_bin_override.as_deref())
            {
                Ok(p) => p,
                Err(e) => {
                    self.status_message = e.clone();
                    self.push_log(format!("ERR: {e}"));
                    return;
                }
            };
        match AppProcessController::launch(
            &app_bin,
            &self.overrides,
            &self.report_dir,
            Some(LaunchWindowHint {
                x: 995,
                y: 40,
                width: 900,
                height: 860,
            }),
            None,
        ) {
            Ok(ctrl) => {
                let pid = ctrl.pid();
                self.child_app = Some(ctrl);
                self.last_exit_status = format!("Запущено (PID {pid})");
                self.status_message = format!(
                    "studio-app запущен (PID {pid}) с пресетом '{}'.",
                    self.overrides.preset_name
                );
                self.push_log(format!("SPAWN: {} (PID {pid})", app_bin.display()));
            }
            Err(e) => {
                self.last_exit_status = "Ошибка запуска".to_owned();
                self.status_message = e.clone();
                self.push_log(format!("ERR: {e}"));
            }
        }
    }

    fn stop_studio_app(&mut self) {
        if let Some(mut ctrl) = self.child_app.take() {
            ctrl.stop();
            self.last_exit_status = "Остановлено пользователем".to_owned();
            self.status_message = "Процесс studio-app остановлен.".to_owned();
            self.push_log("STOP: sent Shutdown".to_owned());
        }
    }

    fn send_ipc(&mut self, msg: TestbenchToAppMessage) {
        let Some(ctrl) = self.child_app.as_mut() else {
            return;
        };
        if let Err(e) = ctrl.send(&msg) {
            self.status_message = e.clone();
            self.push_log(format!("IPC ERR: {e}"));
        }
    }

    fn poll_child_app(&mut self) {
        let Some(ctrl) = self.child_app.as_mut() else {
            return;
        };
        let ProcessPollResult::Messages {
            ipc,
            stderr_lines,
            exited,
        } = ctrl.poll();

        for line in stderr_lines {
            self.push_log(format!("stderr: {line}"));
        }
        for msg in ipc {
            match msg {
                AppToTestbenchMessage::Ready {
                    pid,
                    adapter,
                    backend,
                    surface_size,
                    isolation,
                    preset_name,
                } => {
                    self.live_telemetry.adapter = adapter.clone();
                    self.live_telemetry.backend = backend.clone();
                    self.live_telemetry.isolation = Some(isolation);
                    self.live_telemetry.preset_name = preset_name.clone();
                    self.push_log(format!(
                        "READY pid={pid} {backend} ({adapter}) {}x{} preset={preset_name}",
                        surface_size[0], surface_size[1]
                    ));
                }
                AppToTestbenchMessage::Telemetry {
                    fps,
                    frame_ms,
                    low_1_fps,
                    frame_index,
                    active_preset,
                    active_theme,
                    isolation,
                    preset_name,
                    render_graph_passes,
                } => {
                    self.live_telemetry.fps = fps;
                    self.live_telemetry.frame_ms = frame_ms;
                    self.live_telemetry.low_1_fps = low_1_fps;
                    self.live_telemetry.frame_index = frame_index;
                    self.live_telemetry.active_preset = Some(active_preset);
                    self.live_telemetry.active_theme = Some(active_theme);
                    self.live_telemetry.isolation = Some(isolation);
                    self.live_telemetry.preset_name = preset_name;
                    self.live_telemetry.render_graph_passes = render_graph_passes;
                }
                AppToTestbenchMessage::OverrideAck {
                    preset_name,
                    isolation,
                } => {
                    self.live_telemetry.last_override_ack =
                        format!("{preset_name} ({})", isolation.label_ru());
                    self.push_log(format!("ACK override={preset_name}"));
                }
                AppToTestbenchMessage::ExportResult { ok, path, details } => {
                    let tag = if ok { "EXPORT OK" } else { "EXPORT ERR" };
                    self.push_log(format!("{tag}: {path} — {details}"));
                    self.status_message = format!("{tag}: {details}");
                }
                AppToTestbenchMessage::Pong { seq } => {
                    if let Some((expected, sent_at)) = self.pending_ping_sent_at {
                        if seq == expected {
                            let rtt = sent_at.elapsed().as_secs_f64() * 1000.0;
                            self.live_telemetry.last_ping_rtt_ms = Some(rtt);
                            self.pending_ping_sent_at = None;
                            self.push_log(format!("PONG seq={seq} rtt={rtt:.1} ms"));
                        }
                    }
                }
                AppToTestbenchMessage::Error { message } => {
                    self.push_log(format!("APP ERR: {message}"));
                    self.status_message = format!("studio-app error: {message}");
                }
                AppToTestbenchMessage::ShuttingDown { frames_rendered } => {
                    self.push_log(format!("SHUTDOWN frames={frames_rendered}"));
                }
            }
        }
        if let Some(status) = exited {
            self.child_app = None;
            self.last_exit_status = format!("Завершён ({status})");
            self.status_message = format!("studio-app завершился: {status}");
            self.push_log(format!("EXIT: {status}"));
        }
    }

    fn signoff_path(&self) -> PathBuf {
        self.report_dir.join("signoff.json")
    }

    fn markdown_report_path(&self) -> PathBuf {
        self.report_dir.join("MVP_VERIFICATION_REPORT.md")
    }

    fn replace_stage_checks(&mut self, stage_id: StageId, new_results: Vec<CheckResultSummary>) {
        self.checks.retain(|c| c.stage_id != stage_id);
        self.checks.extend(new_results);
    }

    fn set_verdict(&mut self, req_id: &str, verdict: UserVerdict) {
        let now = Utc::now().to_rfc3339();
        let entry = self
            .signoff
            .requirement_signoffs
            .entry(req_id.to_owned())
            .or_default();
        entry.verdict = verdict;
        entry.updated_at = now.clone();
        self.signoff.updated_at = now;
    }

    fn set_note(&mut self, req_id: &str, note: String) {
        let now = Utc::now().to_rfc3339();
        let entry = self
            .signoff
            .requirement_signoffs
            .entry(req_id.to_owned())
            .or_default();
        entry.notes = note;
        entry.updated_at = now.clone();
        self.signoff.updated_at = now;
    }

    fn save_signoff(&mut self) {
        let path = self.signoff_path();
        match save_signoff_report(&path, &self.signoff) {
            Ok(()) => self.status_message = format!("Сохранено: {}", path.display()),
            Err(e) => self.status_message = format!("Ошибка сохранения sign-off: {e}"),
        }
    }

    fn export_markdown(&mut self) {
        let path = self.markdown_report_path();
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                self.status_message = format!("Ошибка создания каталога отчётов: {e}");
                return;
            }
        }
        let md = render_markdown_report(&self.manifest, &self.signoff, &self.checks);
        match std::fs::write(&path, md) {
            Ok(()) => self.status_message = format!("Отчёт экспортирован: {}", path.display()),
            Err(e) => self.status_message = format!("Ошибка записи Markdown-отчёта: {e}"),
        }
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        self.poll_child_app();

        let Some(mut gpu) = self.gpu.take() else {
            return;
        };
        let (surf_w, surf_h) = (gpu.session.width, gpu.session.height);
        if surf_w == 0 || surf_h == 0 {
            self.gpu = Some(gpu);
            return;
        }

        apply_studio_theme(&gpu.egui_ctx, StudioThemeMode::Dark);
        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);

        let mut want_launch = false;
        let mut want_stop = false;
        let mut want_ping = false;
        let mut want_send_now = false;
        let mut overrides_changed = false;
        let mut requested_fly: Option<CameraPresetId> = None;
        let mut requested_load_stage_fixture: Option<StageId> = None;
        let mut requested_stage_checks: Option<StageId> = None;
        let mut requested_all_checks = false;
        let mut requested_save_signoff = false;
        let mut requested_export_md = false;
        let mut requested_copy_prompt: Option<String> = None;
        let mut verdict_changes: Vec<(String, UserVerdict)> = Vec::new();
        let mut note_changes: Vec<(String, String)> = Vec::new();

        let app_running = self.child_app.is_some();

        let full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            let ctx = ui.ctx().clone();

            // Top process-control bar for the launched 3D studio-app.
            egui::Panel::top("tb_top_bar").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("MVP Testbench (внешний контроллер)");
                    ui.separator();
                    let status_color = if app_running {
                        Color32::from_rgb(95, 195, 130)
                    } else {
                        Color32::from_rgb(175, 185, 180)
                    };
                    ui.label(
                        RichText::new(&self.last_exit_status)
                            .color(status_color)
                            .strong(),
                    );
                    if !app_running {
                        if ui.button("▶ Запустить studio-app").clicked() {
                            want_launch = true;
                        }
                    } else {
                        if ui.button("↻ Перезапустить").clicked() {
                            want_launch = true;
                        }
                        if ui.button("■ Остановить").clicked() {
                            want_stop = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if app_running && self.live_telemetry.frame_index > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "studio-app: {} FPS · {:.1} ms · 1% low {} · {}",
                                    self.live_telemetry.fps,
                                    self.live_telemetry.frame_ms,
                                    self.live_telemetry.low_1_fps,
                                    self.live_telemetry.backend
                                ))
                                .monospace()
                                .small(),
                            );
                        } else {
                            ui.label(RichText::new("Нет живой телеметрии IPC").weak().small());
                        }
                    });
                });
            });

            egui::Panel::bottom("tb_status_bar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.status_message).small());
                });
            });

            egui::Panel::left("tb_stages_panel")
                .resizable(true)
                .default_size(255.0)
                .show(ui, |ui| {
                    ui.heading("Этапы MVP");
                    let total_reqs: usize = self
                        .manifest
                        .stages
                        .iter()
                        .map(|s| s.requirements.len())
                        .sum();
                    let passed_reqs: usize = self
                        .manifest
                        .stages
                        .iter()
                        .map(|s| {
                            StageGateSummary::compute(s, &self.signoff, &self.checks).passed_reqs
                        })
                        .sum();
                    ui.label(
                        RichText::new(format!("Прогресс приёмки: {passed_reqs}/{total_reqs}"))
                            .small(),
                    );
                    let progress = if total_reqs > 0 {
                        passed_reqs as f32 / total_reqs as f32
                    } else {
                        0.0
                    };
                    ui.add(egui::ProgressBar::new(progress).show_percentage());
                    ui.separator();

                    ScrollArea::vertical()
                        .id_salt("stages_scroll")
                        .show(ui, |ui| {
                            for stage in &self.manifest.stages {
                                let sum =
                                    StageGateSummary::compute(stage, &self.signoff, &self.checks);
                                let selected = self.selected_stage == stage.id;
                                if ui
                                    .selectable_label(
                                        selected,
                                        format!("{} · {}", stage.id, stage.title),
                                    )
                                    .clicked()
                                {
                                    self.selected_stage = stage.id;
                                    requested_load_stage_fixture = Some(stage.id);
                                }
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} | Авто {}/{} | Приёмка {}/{}",
                                            stage.impl_status.label_ru(),
                                            sum.auto_passed,
                                            sum.auto_total,
                                            sum.passed_reqs,
                                            sum.total_reqs
                                        ))
                                        .weak()
                                        .small(),
                                    );
                                });
                                ui.add_space(4.0);
                            }
                        });

                    ui.separator();
                    if ui.button("Сохранить sign-off (JSON)").clicked() {
                        requested_save_signoff = true;
                    }
                    if ui.button("Экспорт отчёта (.md)").clicked() {
                        requested_export_md = true;
                    }
                    if ui.button("Запустить автопроверки (все)").clicked() {
                        requested_all_checks = true;
                    }
                });

            egui::CentralPanel::default().show(ui, |ui| {
                let Some(stage) = self.manifest.stage(self.selected_stage) else {
                    return;
                };
                ui.heading(format!("{} — {}", stage.id, stage.title));
                ui.label(RichText::new(&stage.goal).small());
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(
                        &mut self.active_tab,
                        CenterTab::Overrides,
                        "Подмена данных (Overrides)",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CenterTab::Requirements,
                        "Требования и приёмка",
                    );
                    ui.selectable_value(&mut self.active_tab, CenterTab::Checks, "Автопроверки");
                    ui.selectable_value(&mut self.active_tab, CenterTab::BlenderMcp, "Blender MCP");
                });
                ui.separator();

                ScrollArea::vertical()
                    .id_salt("center_scroll")
                    .show(ui, |ui| match self.active_tab {
                        CenterTab::Overrides => {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Загрузить пресет этапа").clicked()
                                {
                                    requested_load_stage_fixture = Some(stage.id);
                                }
                                ui.checkbox(
                                    &mut self.auto_send_overrides,
                                    "Авто-отправка в studio-app",
                                );
                                if ui
                                    .add_enabled(app_running, egui::Button::new("Отправить сейчас"))
                                    .clicked()
                                {
                                    want_send_now = true;
                                }
                                if ui
                                    .add_enabled(app_running, egui::Button::new("Ping IPC"))
                                    .clicked()
                                {
                                    want_ping = true;
                                }
                                if let Some(rtt) = self.live_telemetry.last_ping_rtt_ms {
                                    ui.label(
                                        RichText::new(format!("RTT: {rtt:.1} мс"))
                                            .monospace()
                                            .small(),
                                    );
                                }
                            });
                            ui.add_space(6.0);

                            ui.group(|ui| {
                                ui.strong("Общие параметры и камера");
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Пресет:");
                                    ui.monospace(&self.overrides.preset_name);
                                    ui.separator();
                                    ui.label("Изоляция:");
                                    let iso_choices = [
                                        StageIsolationMode::FullStudio,
                                        StageIsolationMode::Stage(stage.id),
                                    ];
                                    for choice in iso_choices {
                                        if ui
                                            .selectable_label(
                                                self.overrides.isolation == choice,
                                                choice.label_ru(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.isolation = choice;
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Тема:");
                                    for mode in StudioThemeMode::ALL {
                                        if ui
                                            .selectable_label(
                                                self.overrides.theme == mode,
                                                mode.label_ru(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.theme = mode;
                                            overrides_changed = true;
                                        }
                                    }
                                    ui.separator();
                                    ui.label("Камера:");
                                    for preset in CameraPresetId::ALL {
                                        if ui
                                            .selectable_label(
                                                self.overrides.camera_preset == preset,
                                                preset.label(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.camera_preset = preset;
                                            requested_fly = Some(preset);
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("UX-этап:");
                                    for st in UxStage::ALL {
                                        if ui
                                            .selectable_label(
                                                self.overrides.ux_stage == st,
                                                st.label_ru(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.ux_stage = st;
                                            self.overrides.anatomy.layer_peeler =
                                                st.default_peeler();
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Акцент:");
                                    for preset in AccentPreset::ALL {
                                        let active = self.overrides.accent.custom_hex.is_none()
                                            && self.overrides.accent.preset == preset;
                                        if ui.selectable_label(active, preset.label_ru()).clicked()
                                        {
                                            self.overrides.accent.preset = preset;
                                            self.overrides.accent.custom_hex = None;
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Фон вьюпорта:");
                                    for src in [
                                        BackgroundSource::None,
                                        BackgroundSource::Image,
                                        BackgroundSource::Video,
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.overrides.background.source == src,
                                                src.label_ru(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.background.source = src;
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                if self.overrides.background.source != BackgroundSource::None {
                                    overrides_changed |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut self.overrides.background.opacity,
                                                0.0..=1.0,
                                            )
                                            .text("Прозрачность фона"),
                                        )
                                        .changed();
                                    overrides_changed |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut self.overrides.background.blur_px,
                                                0.0..=24.0,
                                            )
                                            .text("Размытие фона (px)"),
                                        )
                                        .changed();
                                    overrides_changed |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut self.overrides.background.dim,
                                                0.0..=0.85,
                                            )
                                            .text("Затемнение фона"),
                                        )
                                        .changed();
                                }
                            });
                            ui.add_space(4.0);

                            ui.group(|ui| {
                                ui.strong(
                                    "Сетка / 3D-вьюпорт (живой отклик в studio-app, M0 / M2)",
                                );
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.grid.spacing_m,
                                            0.1..=1.5,
                                        )
                                        .text("Шаг сетки (м)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.grid.line_width_px,
                                            0.6..=3.0,
                                        )
                                        .text("Толщина линий (px)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.grid.scan_pulse,
                                            0.0..=1.0,
                                        )
                                        .text("Волна сканирования"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .checkbox(
                                        &mut self.overrides.grid.show_reference_frame,
                                        "Показывать 3D-рамку пропорций",
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .checkbox(
                                        &mut self.overrides.grid.show_m2_quad_guides,
                                        "Направляющие 2×2 (превью M2)",
                                    )
                                    .changed();
                            });
                            ui.add_space(4.0);

                            ui.group(|ui| {
                                ui.strong("Подмена данных скелета / ParamGraph (M1)");
                                ui.horizontal(|ui| {
                                    ui.label("Профиль:");
                                    for st in [StyleProfile::Anime, StyleProfile::Real] {
                                        if ui
                                            .selectable_label(
                                                self.overrides.rig.style == st,
                                                st.label(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.rig.style = st;
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.rig.height_m,
                                            1.2..=2.2,
                                        )
                                        .text("Рост персонажа (м)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.rig.head_ratio,
                                            5.0..=9.0,
                                        )
                                        .text("Пропорция (голов)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.rig.shoulder_width_m,
                                            0.25..=0.60,
                                        )
                                        .text("Ширина плеч (м)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.rig.shoulder_abduction_deg,
                                            0.0..=170.0,
                                        )
                                        .text("Отведение плеча (°)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.rig.elbow_flex_deg,
                                            0.0..=155.0,
                                        )
                                        .text("Сгибание локтя (°)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.rig.forearm_twist_deg,
                                            -90.0..=90.0,
                                        )
                                        .text("Скручивание предплечья (°)"),
                                    )
                                    .changed();
                                ui.horizontal(|ui| {
                                    ui.label("Тестовая поза:");
                                    overrides_changed |= ui
                                        .text_edit_singleline(&mut self.overrides.rig.test_pose)
                                        .changed();
                                });
                                overrides_changed |= ui
                                    .checkbox(
                                        &mut self.overrides.rig.rom_clamping,
                                        "ROM-ограничения",
                                    )
                                    .changed();
                            });
                            ui.add_space(4.0);

                            ui.group(|ui| {
                                ui.strong("Подмена анатомии / физики (M3–M4)");
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.anatomy.muscle_volume_scale,
                                            0.6..=1.5,
                                        )
                                        .text("Масштаб мышц"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.anatomy.layer_peeler,
                                            0.0..=1.0,
                                        )
                                        .text("Layer Peeler (Скелет → Кожа)"),
                                    )
                                    .changed();
                                ui.horizontal_wrapped(|ui| {
                                    overrides_changed |= ui
                                        .checkbox(&mut self.overrides.anatomy.xpbd_enabled, "XPBD")
                                        .changed();
                                    overrides_changed |= ui
                                        .checkbox(
                                            &mut self.overrides.anatomy.show_xray_skeleton,
                                            "X-Ray скелета",
                                        )
                                        .changed();
                                    overrides_changed |= ui
                                        .checkbox(
                                            &mut self.overrides.anatomy.show_tension_map,
                                            "Tension map",
                                        )
                                        .changed();
                                });
                            });
                            ui.add_space(4.0);

                            ui.group(|ui| {
                                ui.strong("Подмена параметров рендера (M5)");
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Качество:");
                                    for q in [
                                        QualityPreset::Low,
                                        QualityPreset::Medium,
                                        QualityPreset::High,
                                        QualityPreset::Ultra,
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.overrides.render.quality == q,
                                                format!("{q:?}"),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.render.quality = q;
                                            overrides_changed = true;
                                        }
                                    }
                                    ui.separator();
                                    ui.label("AA:");
                                    for aa in
                                        [AaMode::Smaa1x, AaMode::Taa, AaMode::Fxaa, AaMode::Off]
                                    {
                                        if ui
                                            .selectable_label(
                                                self.overrides.render.aa_mode == aa,
                                                format!("{aa:?}"),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.render.aa_mode = aa;
                                            overrides_changed = true;
                                        }
                                    }
                                });
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.render.light_azimuth_deg,
                                            0.0..=360.0,
                                        )
                                        .text("Азимут света (°)"),
                                    )
                                    .changed();
                                overrides_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.overrides.render.outline_width_px,
                                            0.0..=3.0,
                                        )
                                        .text("Толщина обводки (px)"),
                                    )
                                    .changed();
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Причёска:");
                                    for hs in HairstylePreset::ALL {
                                        if ui
                                            .selectable_label(
                                                self.overrides.hairstyle == hs,
                                                hs.label_ru(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.hairstyle = hs;
                                            overrides_changed = true;
                                        }
                                    }
                                    ui.separator();
                                    ui.label("Одежда:");
                                    for outfit in OutfitPreset::ALL {
                                        if ui
                                            .selectable_label(
                                                self.overrides.outfit == outfit,
                                                outfit.label_ru(),
                                            )
                                            .clicked()
                                        {
                                            self.overrides.outfit = outfit;
                                            overrides_changed = true;
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);

                            ui.group(|ui| {
                                ui.strong("Ответ от запущенного studio-app (IPC)");
                                if !self.live_telemetry.adapter.is_empty() {
                                    ui.label(
                                        RichText::new(format!(
                                            "Адаптер: {} ({})",
                                            self.live_telemetry.adapter,
                                            self.live_telemetry.backend
                                        ))
                                        .small(),
                                    );
                                }
                                if !self.live_telemetry.last_override_ack.is_empty() {
                                    ui.label(
                                        RichText::new(format!(
                                            "Последний OverrideAck: {}",
                                            self.live_telemetry.last_override_ack
                                        ))
                                        .small(),
                                    );
                                }
                                if !self.live_telemetry.render_graph_passes.is_empty() {
                                    ui.label("Render Graph пассы в studio-app:");
                                    for (i, p) in
                                        self.live_telemetry.render_graph_passes.iter().enumerate()
                                    {
                                        ui.label(
                                            RichText::new(format!("  {}. {p}", i + 1))
                                                .monospace()
                                                .small(),
                                        );
                                    }
                                }
                                ui.collapsing("Журнал IPC / stderr", |ui| {
                                    for line in &self.ipc_log {
                                        ui.label(RichText::new(line).monospace().small());
                                    }
                                });
                            });
                        }
                        CenterTab::Requirements => {
                            ui.collapsing("Критерии входа и выхода", |ui| {
                                ui.strong("Вход:");
                                for e in &stage.entry_criteria {
                                    ui.label(format!("• {e}"));
                                }
                                ui.strong("Выход:");
                                for e in &stage.exit_criteria {
                                    ui.label(format!("• {e}"));
                                }
                            });
                            ui.separator();

                            for req in &stage.requirements {
                                let existing = self.signoff.requirement_signoffs.get(&req.id);
                                let current_verdict =
                                    existing.map_or(UserVerdict::Pending, |e| e.verdict);
                                let mut note_buf =
                                    existing.map_or_else(String::new, |e| e.notes.clone());

                                ui.group(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.strong(&req.id);
                                        ui.label(&req.title);
                                        if req.mandatory {
                                            ui.label(
                                                RichText::new("[обяз.]")
                                                    .small()
                                                    .color(Color32::from_rgb(220, 155, 80)),
                                            );
                                        }
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} · Метрика: {}",
                                            req.category.label_ru(),
                                            req.method.label_ru(),
                                            req.target_metric
                                        ))
                                        .small()
                                        .weak(),
                                    );
                                    ui.label(format!("Критерий: {}", req.acceptance_criteria));
                                    ui.collapsing(
                                        "Шаги проверки пользователем",
                                        |ui| {
                                            for (i, step) in req.user_steps.iter().enumerate() {
                                                ui.label(format!("{}. {step}", i + 1));
                                            }
                                        },
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        for v in [
                                            UserVerdict::Pending,
                                            UserVerdict::Pass,
                                            UserVerdict::Fail,
                                            UserVerdict::Blocked,
                                        ] {
                                            if ui
                                                .selectable_label(
                                                    current_verdict == v,
                                                    v.label_ru(),
                                                )
                                                .clicked()
                                            {
                                                verdict_changes.push((req.id.clone(), v));
                                            }
                                        }
                                    });
                                    let edit_resp = ui.add(
                                        egui::TextEdit::singleline(&mut note_buf)
                                            .hint_text("Заметка по проверке...")
                                            .desired_width(f32::INFINITY),
                                    );
                                    if edit_resp.changed() {
                                        note_changes.push((req.id.clone(), note_buf));
                                    }
                                });
                                ui.add_space(4.0);
                            }
                        }
                        CenterTab::Checks => {
                            if ui
                                .button(format!("Запустить проверки {}", stage.id))
                                .clicked()
                            {
                                requested_stage_checks = Some(stage.id);
                            }
                            ui.add_space(6.0);
                            for spec in &stage.automated_checks {
                                let res = self.checks.iter().find(|c| c.check_id == spec.id);
                                ui.group(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let (badge, color) = match res.map(|r| r.status) {
                                            Some(CheckExecutionStatus::Passed) => {
                                                ("PASS", Color32::from_rgb(95, 195, 130))
                                            }
                                            Some(CheckExecutionStatus::Failed) => {
                                                ("FAIL", Color32::from_rgb(230, 95, 95))
                                            }
                                            Some(CheckExecutionStatus::Skipped) => {
                                                ("SKIP", Color32::from_rgb(220, 185, 95))
                                            }
                                            Some(CheckExecutionStatus::NotImplemented) => {
                                                ("TODO", Color32::from_rgb(155, 165, 175))
                                            }
                                            None => ("—", Color32::GRAY),
                                        };
                                        ui.label(
                                            RichText::new(format!("[{badge}]"))
                                                .monospace()
                                                .color(color)
                                                .strong(),
                                        );
                                        ui.strong(&spec.id);
                                        ui.label(&spec.title);
                                    });
                                    if let Some(r) = res {
                                        ui.label(
                                            RichText::new(format!(
                                                "{:.1} мс · {}",
                                                r.duration_ms, r.details
                                            ))
                                            .small(),
                                        );
                                    } else {
                                        ui.label(RichText::new(&spec.description).small().weak());
                                    }
                                });
                                ui.add_space(3.0);
                            }
                        }
                        CenterTab::BlenderMcp => {
                            let role_color = match stage.blender_mcp.role {
                                BlenderMcpRole::NotNeeded => Color32::from_rgb(145, 160, 155),
                                BlenderMcpRole::Optional => Color32::from_rgb(120, 175, 220),
                                BlenderMcpRole::Recommended => Color32::from_rgb(225, 185, 90),
                                BlenderMcpRole::Critical => Color32::from_rgb(235, 115, 95),
                            };
                            ui.label(
                                RichText::new(format!(
                                    "Роль Blender MCP: {}",
                                    stage.blender_mcp.role.label_ru()
                                ))
                                .strong()
                                .color(role_color),
                            );
                            ui.label(&stage.blender_mcp.rationale);
                            ui.add_space(6.0);
                            ui.strong("Протокол проверки:");
                            for (i, step) in stage.blender_mcp.protocol_steps.iter().enumerate() {
                                ui.label(format!("{}. {step}", i + 1));
                            }
                            ui.add_space(6.0);
                            ui.strong("Готовый промпт:");
                            ui.group(|ui| {
                                ui.label(
                                    RichText::new(&stage.blender_mcp.suggested_prompt)
                                        .monospace()
                                        .small(),
                                );
                            });
                            if ui.button("Скопировать промпт").clicked() {
                                requested_copy_prompt =
                                    Some(stage.blender_mcp.suggested_prompt.clone());
                            }
                        }
                    });
            });

            if let Some(prompt) = requested_copy_prompt.take() {
                ctx.copy_text(prompt);
                self.status_message =
                    "Промпт для Blender MCP скопирован в буфер обмена.".to_owned();
            }
        });

        for (id, v) in verdict_changes {
            self.set_verdict(&id, v);
        }
        for (id, note) in note_changes {
            self.set_note(&id, note);
        }
        if let Some(stage_id) = requested_load_stage_fixture {
            self.overrides = Self::load_stage_fixture(&self.workspace_root, stage_id);
            overrides_changed = true;
            self.status_message =
                format!("Загружен пресет подмены '{}'.", self.overrides.preset_name);
        }
        if want_launch {
            self.launch_studio_app();
        }
        if want_stop {
            self.stop_studio_app();
        }
        if want_send_now || (overrides_changed && self.auto_send_overrides) {
            if let Some(preset) = requested_fly {
                self.send_ipc(TestbenchToAppMessage::FlyCamera(preset));
            }
            let payload = self.overrides.clone();
            self.send_ipc(TestbenchToAppMessage::ApplyOverrides(Box::new(payload)));
        } else if let Some(preset) = requested_fly {
            self.send_ipc(TestbenchToAppMessage::FlyCamera(preset));
        }
        if want_ping {
            self.ping_seq += 1;
            let seq = self.ping_seq;
            self.pending_ping_sent_at = Some((seq, Instant::now()));
            self.send_ipc(TestbenchToAppMessage::Ping { seq });
        }
        if let Some(stage_id) = requested_stage_checks {
            let opts = self.check_options();
            let out = run_checks_for_stage(&self.workspace_root, &self.manifest, stage_id, &opts);
            let pass_n = out
                .results
                .iter()
                .filter(|r| r.status == CheckExecutionStatus::Passed)
                .count();
            let fail_n = out
                .results
                .iter()
                .filter(|r| r.status == CheckExecutionStatus::Failed)
                .count();
            let total_n = out.results.len();
            self.replace_stage_checks(stage_id, out.results);
            self.status_message =
                format!("Проверки {stage_id}: {pass_n}/{total_n} PASS, {fail_n} FAIL.");
        }
        if requested_all_checks {
            let opts = self.check_options();
            let out = run_all_checks(&self.workspace_root, &self.manifest, &opts);
            let pass_n = out
                .results
                .iter()
                .filter(|r| r.status == CheckExecutionStatus::Passed)
                .count();
            self.checks = out.results;
            self.status_message = format!("Выполнены все проверки: {pass_n} PASS.");
        }
        if requested_save_signoff {
            self.save_signoff();
        }
        if requested_export_md {
            self.export_markdown();
        }

        gpu.egui_state
            .handle_platform_output(&gpu.window, full_output.platform_output);

        let ppp = gpu.egui_ctx.pixels_per_point();
        let paint_jobs = gpu
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        let pal = StudioThemePalette::for_mode(StudioThemeMode::Dark);
        let clear_lin = hex_to_linear_rgba(pal.bg, 1.0).unwrap_or([0.04, 0.05, 0.05, 1.0]);

        gpu.pending_textures_delta
            .append(full_output.textures_delta);
        let batch = egui_to_overlay_batch(
            &mut gpu.egui_textures,
            &mut gpu.pending_textures_delta,
            &paint_jobs,
            ppp,
            surf_w,
            surf_h,
        );
        let adapter_summary = gpu.session.adapter_info.clone();
        let render_result = gpu
            .session
            .render_ui_only_frame([clear_lin[0], clear_lin[1], clear_lin[2], 1.0], &batch);

        match render_result {
            Ok(()) => {
                if self.smoke_mode {
                    self.smoke_frames_rendered += 1;
                    if self.smoke_frames_rendered >= 5 {
                        info!(
                            frames = self.smoke_frames_rendered,
                            adapter = %adapter_summary.name,
                            "Testbench UI smoke window completed"
                        );
                        println!(
                            "SMOKE OK: rendered {} UI frames on {} ({})",
                            self.smoke_frames_rendered,
                            adapter_summary.name,
                            adapter_summary.backend.label()
                        );
                        event_loop.exit();
                    }
                }
            }
            Err(e) => {
                error!("Testbench frame error: {e}");
                if self.smoke_mode {
                    self.exit_error = Some(format!("Smoke render failed: {e}"));
                    event_loop.exit();
                }
            }
        }

        gpu.window.request_redraw();
        self.gpu = Some(gpu);
    }
}

impl ApplicationHandler for TestbenchApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("AnatomicBodyCreatorStudio — MVP Testbench Controller")
            .with_position(LogicalPosition::new(40, 40))
            .with_inner_size(LogicalSize::new(940.0, 860.0))
            .with_min_inner_size(LogicalSize::new(760.0, 560.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.exit_error = Some(format!("Failed to create window: {e}"));
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        let session = match Dx12SurfaceSession::new_ui_only(
            &window,
            size.width,
            size.height,
            OVERLAY_2D_HLSL,
        ) {
            Ok(s) => s,
            Err(e) => {
                self.exit_error = Some(format!("Failed to initialize DX12 UI session: {e}"));
                event_loop.exit();
                return;
            }
        };
        let egui_ctx = egui::Context::default();
        configure_studio_fonts(&egui_ctx);
        apply_studio_theme(&egui_ctx, StudioThemeMode::Dark);
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        self.gpu = Some(GpuUiState {
            window,
            session,
            egui_ctx,
            egui_state,
            egui_textures: BTreeMap::new(),
            pending_textures_delta: egui::TexturesDelta::default(),
        });
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(ctrl) = self.child_app.as_mut() {
            ctrl.stop();
        }
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.pending_textures_delta.clear();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let _ = gpu.egui_state.on_window_event(&gpu.window, &event);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                let _ = gpu.session.resize(size.width, size.height);
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }
}
