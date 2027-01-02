use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use studio_io::{save_override_bundle_json, validate_glb_bytes, validate_vrm_bytes};
use studio_schema::{
    AppToTestbenchMessage, StageId, StudioOverrideBundle, StudioThemeMode, TestbenchToAppMessage,
    UxStage,
};

#[derive(Clone, Copy, Debug)]
pub struct LaunchWindowHint {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
pub struct E2eProbeReport {
    pub adapter: String,
    pub backend: String,
    pub override_ack_preset: String,
    pub pong_seq: u64,
    pub telemetry_frames: usize,
    pub frames_rendered: u64,
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug)]
pub enum ProcessPollResult {
    Messages {
        ipc: Vec<AppToTestbenchMessage>,
        stderr_lines: Vec<String>,
        exited: Option<ExitStatus>,
    },
}

/// Resolves `studio-app` binary next to current executable, or builds it via `cargo build -p studio-app`.
pub fn resolve_studio_app_binary(
    workspace_root: &Path,
    explicit_override: Option<&Path>,
) -> Result<PathBuf, String> {
    if let Some(explicit) = explicit_override {
        if explicit.is_file() {
            return Ok(explicit.to_path_buf());
        }
        return Err(format!(
            "Указанный бинарник --app-bin не найден: {}",
            explicit.display()
        ));
    }

    let exe_name = if cfg!(target_os = "windows") {
        "studio-app.exe"
    } else {
        "studio-app"
    };

    let mut candidates = Vec::new();
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            candidates.push(dir.join(exe_name));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join(exe_name));
            }
        }
    }
    candidates.push(workspace_root.join("target").join("debug").join(exe_name));
    candidates.push(workspace_root.join("target").join("release").join(exe_name));

    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }

    // Build studio-app automatically matching current profile.
    let mut cmd = Command::new("cargo");
    cmd.current_dir(workspace_root)
        .args(["build", "-p", "studio-app"]);
    if !cfg!(debug_assertions) {
        cmd.arg("--release");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("Не удалось запустить cargo build -p studio-app: {e}"))?;
    if !status.success() {
        return Err(format!("Сборка studio-app завершилась с кодом {status}"));
    }

    let profile_dir = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let built = workspace_root
        .join("target")
        .join(profile_dir)
        .join(exe_name);
    if built.is_file() {
        Ok(built)
    } else {
        Err(format!("После сборки не найден файл {}", built.display()))
    }
}

/// Manages a launched `studio-app` child process and its JSON-lines IPC pipes.
pub struct AppProcessController {
    child: Child,
    stdin: Option<ChildStdin>,
    ipc_rx: Receiver<AppToTestbenchMessage>,
    stderr_rx: Receiver<String>,
    pid: u32,
}

impl AppProcessController {
    pub fn launch(
        app_bin: &Path,
        overrides: &StudioOverrideBundle,
        report_dir: &Path,
        window_hint: Option<LaunchWindowHint>,
        smoke_frames: Option<u64>,
    ) -> Result<Self, String> {
        let override_path = report_dir.join("active_override.json");
        save_override_bundle_json(&override_path, overrides)
            .map_err(|e| format!("Не удалось записать {}: {e}", override_path.display()))?;

        let mut cmd = Command::new(app_bin);
        cmd.arg("--testbench-ipc")
            .arg("--override-file")
            .arg(&override_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if let Some(hint) = window_hint {
            cmd.args([
                "--window-x",
                &hint.x.to_string(),
                "--window-y",
                &hint.y.to_string(),
                "--window-width",
                &hint.width.to_string(),
                "--window-height",
                &hint.height.to_string(),
            ]);
        }
        if let Some(n) = smoke_frames {
            cmd.args(["--smoke-frames", &n.to_string()]);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить '{}': {e}", app_bin.display()))?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Не удалось захватить stdout studio-app".to_owned())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "Не удалось захватить stderr studio-app".to_owned())?;

        let (ipc_tx, ipc_rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("testbench-ipc-stdout".to_owned())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<AppToTestbenchMessage>(trimmed) {
                        Ok(msg) => {
                            if ipc_tx.send(msg).is_err() {
                                break;
                            }
                        }
                        Err(err) => {
                            let _ = ipc_tx.send(AppToTestbenchMessage::Error {
                                message: format!("Unparsed stdout line '{trimmed}': {err}"),
                            });
                        }
                    }
                }
            });

        let (stderr_tx, stderr_rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("testbench-ipc-stderr".to_owned())
            .spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if stderr_tx.send(line).is_err() {
                        break;
                    }
                }
            });

        Ok(Self {
            child,
            stdin,
            ipc_rx,
            stderr_rx,
            pid,
        })
    }

    #[must_use]
    pub const fn pid(&self) -> u32 {
        self.pid
    }

    pub fn send(&mut self, msg: &TestbenchToAppMessage) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err("IPC stdin уже закрыт".to_owned());
        };
        let line =
            serde_json::to_string(msg).map_err(|e| format!("Ошибка сериализации IPC: {e}"))?;
        writeln!(stdin, "{line}").map_err(|e| format!("Ошибка записи в stdin studio-app: {e}"))?;
        stdin
            .flush()
            .map_err(|e| format!("Ошибка flush stdin studio-app: {e}"))?;
        Ok(())
    }

    pub fn poll(&mut self) -> ProcessPollResult {
        let mut ipc = Vec::new();
        while let Ok(msg) = self.ipc_rx.try_recv() {
            ipc.push(msg);
        }
        let mut stderr_lines = Vec::new();
        while let Ok(line) = self.stderr_rx.try_recv() {
            stderr_lines.push(line);
        }
        let exited = self.child.try_wait().ok().flatten();
        ProcessPollResult::Messages {
            ipc,
            stderr_lines,
            exited,
        }
    }

    pub fn stop(&mut self) {
        let _ = self.send(&TestbenchToAppMessage::Shutdown);
        drop(self.stdin.take());

        let deadline = Instant::now() + Duration::from_millis(600);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for AppProcessController {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Launches the real `studio-app` binary, injects live overrides via JSON-lines IPC,
/// verifies Ready/OverrideAck/Pong/Telemetry/ShuttingDown, and confirms clean exit code 0.
pub fn run_e2e_ipc_probe(
    workspace_root: &Path,
    app_bin_override: Option<&Path>,
    report_dir: &Path,
) -> Result<E2eProbeReport, String> {
    let start = Instant::now();
    let app_bin = resolve_studio_app_binary(workspace_root, app_bin_override)?;
    let initial = StudioOverrideBundle::for_stage(StageId::M0);
    let mut proc_ctrl = AppProcessController::launch(
        &app_bin,
        &initial,
        report_dir,
        Some(LaunchWindowHint {
            x: 80,
            y: 80,
            width: 800,
            height: 600,
        }),
        Some(20),
    )?;

    let mut ready_info: Option<(String, String)> = None;
    let mut override_sent = false;
    let mut override_ack_preset: Option<String> = None;
    let mut pong_seq: Option<u64> = None;
    let mut telemetry_frames = 0usize;
    let mut shutdown_frames: Option<u64> = None;
    let mut exit_status: Option<ExitStatus> = None;
    let mut errors = Vec::new();
    let mut stderr_tail = Vec::new();

    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        let ProcessPollResult::Messages {
            ipc,
            stderr_lines,
            exited,
        } = proc_ctrl.poll();
        stderr_tail.extend(stderr_lines);

        for msg in ipc {
            match msg {
                AppToTestbenchMessage::Ready {
                    adapter, backend, ..
                } => {
                    ready_info = Some((adapter, backend));
                    if !override_sent {
                        override_sent = true;
                        let mut injected = StudioOverrideBundle::for_stage(StageId::M4);
                        injected.preset_name = "e2e_probe_override".to_owned();
                        injected.theme = StudioThemeMode::Light;
                        injected.rig.height_m = 1.82;
                        proc_ctrl
                            .send(&TestbenchToAppMessage::ApplyOverrides(Box::new(injected)))?;
                        proc_ctrl.send(&TestbenchToAppMessage::Ping { seq: 1 })?;
                    }
                }
                AppToTestbenchMessage::OverrideAck { preset_name, .. } => {
                    override_ack_preset = Some(preset_name);
                }
                AppToTestbenchMessage::ExportResult { .. } => {}
                AppToTestbenchMessage::Pong { seq } => {
                    pong_seq = Some(seq);
                }
                AppToTestbenchMessage::Telemetry { .. } => {
                    telemetry_frames += 1;
                }
                AppToTestbenchMessage::ShuttingDown { frames_rendered } => {
                    shutdown_frames = Some(frames_rendered);
                }
                AppToTestbenchMessage::Error { message } => {
                    errors.push(message);
                }
            }
        }

        if let Some(status) = exited {
            exit_status = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(16));
    }

    let Some(status) = exit_status else {
        proc_ctrl.stop();
        return Err(format!(
            "Таймаут 15с ожидания выхода studio-app (ready={}, ack={}, pong={}, telemetry={}, stderr={})",
            ready_info.is_some(),
            override_ack_preset.is_some(),
            pong_seq.is_some(),
            telemetry_frames,
            stderr_tail.join(" | ")
        ));
    };

    if !status.success() {
        return Err(format!(
            "studio-app завершился с кодом {status}; stderr: {}",
            stderr_tail.join(" | ")
        ));
    }
    if !errors.is_empty() {
        return Err(format!(
            "studio-app прислал IPC Error: {}",
            errors.join("; ")
        ));
    }
    let (adapter, backend) =
        ready_info.ok_or_else(|| "Не получено сообщение Ready от studio-app".to_owned())?;
    let ack = override_ack_preset
        .ok_or_else(|| "Не получено подтверждение OverrideAck от studio-app".to_owned())?;
    if ack != "e2e_probe_override" {
        return Err(format!(
            "Неверный preset_name в OverrideAck: ожидалось e2e_probe_override, получено {ack}"
        ));
    }
    let seq = pong_seq.ok_or_else(|| "Не получен ответ Pong от studio-app".to_owned())?;
    if telemetry_frames == 0 {
        return Err("Не получено ни одного сообщения Telemetry от studio-app".to_owned());
    }
    let frames_rendered = shutdown_frames.unwrap_or(0);
    if frames_rendered == 0 {
        return Err("Не получено ShuttingDown с ненулевым числом кадров".to_owned());
    }

    Ok(E2eProbeReport {
        adapter,
        backend,
        override_ack_preset: ack,
        pong_seq: seq,
        telemetry_frames,
        frames_rendered,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Full M7-A3 E2E probe: spawns `studio-app`, cycles UX Stages 1→2→3→4→5, exports valid `.glb` and `.vrm`, exits 0.
pub fn run_e2e_full_mvp_probe(
    workspace_root: &Path,
    app_bin_override: Option<&Path>,
    report_dir: &Path,
) -> Result<String, String> {
    let start = Instant::now();
    let app_bin = resolve_studio_app_binary(workspace_root, app_bin_override)?;
    let _ = std::fs::create_dir_all(report_dir);
    let glb_path = report_dir.join("e2e_mvp_character.glb");
    let vrm_path = report_dir.join("e2e_mvp_character.vrm");
    let _ = std::fs::remove_file(&glb_path);
    let _ = std::fs::remove_file(&vrm_path);

    let initial = StudioOverrideBundle::for_stage(StageId::M7);
    let mut proc_ctrl = AppProcessController::launch(
        &app_bin,
        &initial,
        report_dir,
        Some(LaunchWindowHint {
            x: 80,
            y: 80,
            width: 960,
            height: 680,
        }),
        None,
    )?;

    let mut stage_sent = false;
    let mut export_results = Vec::<(bool, String, String)>::new();
    let mut exit_status: Option<ExitStatus> = None;
    let mut shutdown_sent = false;
    let mut errors = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);

    while Instant::now() < deadline {
        let ProcessPollResult::Messages {
            ipc,
            stderr_lines: _,
            exited,
        } = proc_ctrl.poll();
        for msg in ipc {
            match msg {
                AppToTestbenchMessage::Ready { .. } if !stage_sent => {
                    stage_sent = true;
                    for st in UxStage::ALL {
                        proc_ctrl.send(&TestbenchToAppMessage::SelectUxStage(st))?;
                    }
                    proc_ctrl.send(&TestbenchToAppMessage::ExportAsset {
                        format: "glb".to_owned(),
                        output_path: glb_path.to_string_lossy().into_owned(),
                    })?;
                    proc_ctrl.send(&TestbenchToAppMessage::ExportAsset {
                        format: "vrm".to_owned(),
                        output_path: vrm_path.to_string_lossy().into_owned(),
                    })?;
                }
                AppToTestbenchMessage::ExportResult { ok, path, details } => {
                    export_results.push((ok, path, details));
                    if export_results.len() >= 2 && !shutdown_sent {
                        shutdown_sent = true;
                        let _ = proc_ctrl.send(&TestbenchToAppMessage::Shutdown);
                    }
                }
                AppToTestbenchMessage::Error { message } => errors.push(message),
                _ => {}
            }
        }
        if let Some(st) = exited {
            exit_status = Some(st);
            break;
        }
        thread::sleep(Duration::from_millis(16));
    }
    let Some(st) = exit_status else {
        proc_ctrl.stop();
        return Err("Таймаут 20с E2E M7-A3".to_owned());
    };
    if !st.success() || !errors.is_empty() || export_results.len() < 2 {
        return Err(format!(
            "E2E M7-A3 failed: status={st}, exports={}, errors={errors:?}",
            export_results.len()
        ));
    }
    for (ok, p, d) in &export_results {
        if !ok {
            return Err(format!("Export failed for {p}: {d}"));
        }
    }
    let glb_bytes = std::fs::read(&glb_path).map_err(|e| format!("read glb: {e}"))?;
    let vrm_bytes = std::fs::read(&vrm_path).map_err(|e| format!("read vrm: {e}"))?;
    let g_rep = validate_glb_bytes(&glb_bytes).map_err(|e| e.to_string())?;
    let v_rep = validate_vrm_bytes(&vrm_bytes).map_err(|e| e.to_string())?;

    Ok(format!(
        "E2E Этапы 1→5 + экспорт OK за {:.1} мс: GLB ({} B, {} костей) + VRM ({} B, {} humanoid).",
        start.elapsed().as_secs_f64() * 1000.0,
        g_rep.byte_len,
        g_rep.joint_count,
        v_rep.byte_len,
        v_rep.vrm_humanoid_bones
    ))
}
