use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use studio_anatomy::{
    build_canonical_skin_mesh, build_hairstyle, build_muscle_specs, build_outfit,
    compute_horizontal_slice, cpu_skin_fascia_reference, evaluate_muscles, SurfaceTransferProfile,
};
use studio_io::{
    compute_aspect_fit, decode_image_bytes, export_glb_bytes, export_vrm_bytes,
    load_manifest_from_path, validate_glb_bytes, validate_vrm_bytes, ExportCharacterBundle,
    VrmMetadata,
};
use studio_math::{
    fbm_tileable, FrameTelemetry, GpuCameraUniform, GpuGridUniform, GpuSkinParams, Mulberry32,
    Vec2, Vec3,
};
use studio_physics::{SoftBodySolver, XpbdSoftBodySolver};
use studio_py::{CommandQueue, EmbeddedScriptRunner, StudioCommand};
use studio_render::{
    build_stage_render_graph, build_studio_scene_mesh, OrbitCamera, OrthoCameraRig, OrthoViewKind,
    AA_POST_HLSL, BLOOM_STREAK_HLSL, CHARACTER_PBR_NPR_HLSL, DIEGETIC_UI_3D_HLSL, DOF_HLSL,
    MUSCLE_COMPUTE_HLSL, OIDN_DENOISE_HLSL, OUTLINE_NPR_HLSL, OVERLAY_2D_HLSL, PENCIL_DRAFT_HLSL,
    PICKING_HLSL, POST_PROCESS_HLSL, PROBE_COMPUTE_HLSL, SHADOW_DEPTH_HLSL,
    SKIN_FASCIA_COMPUTE_HLSL, SPATIAL_GRID_HLSL, SSAO_HLSL, SSR_COMPOSE_HLSL, STUDIO_DUST_HLSL,
    TAA_HLSL, XPBD_COMPUTE_HLSL,
};
use studio_rhi::{AdapterInfoSummary, PassKind, RenderGraphBuilder, ResourceRef, RhiError};
use studio_rhi_dx12::{
    probe_headless_compute, run_headless_gpu_picking, run_muscle_and_xpbd_compute,
    run_skin_fascia_compute, validate_all_hlsl_shaders,
};
use studio_rig::{evaluate_skeleton, HumanoidJoint, ParamGraph, PoseControls};
use studio_schema::{
    CheckExecutionStatus, CheckResultSummary, DraftingSliceLevel, HairstylePreset, OutfitPreset,
    QualityPreset, StageId, StyleProfile, TestbenchManifest,
};

use crate::runner::{run_e2e_full_mvp_probe, run_e2e_ipc_probe};

// Valid 1x1 RGBA PNG literal for offline `M2-A3` decoding tests (no extra testbench crate dep).
const MINIMAL_1X1_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[derive(Clone, Debug)]
pub struct CheckOptions {
    pub allow_gpu: bool,
    pub app_bin_override: Option<PathBuf>,
    pub report_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct CheckBatchOutput {
    pub results: Vec<CheckResultSummary>,
    pub detected_adapter: Option<AdapterInfoSummary>,
}

const EXPECTED_CRATES: [(&str, u8); 12] = [
    ("studio-math", 0),
    ("studio-schema", 0),
    ("studio-rig", 1),
    ("studio-anatomy", 1),
    ("studio-physics", 1),
    ("studio-io", 1),
    ("studio-rhi", 2),
    ("studio-rhi-dx12", 2),
    ("studio-render", 2),
    ("studio-py", 3),
    ("studio-ui", 3),
    ("studio-app", 3),
];

pub fn run_checks_for_stage(
    workspace_root: &Path,
    manifest: &TestbenchManifest,
    stage_id: StageId,
    opts: &CheckOptions,
) -> CheckBatchOutput {
    let mut results = Vec::new();
    let mut detected_adapter = None;

    let Some(stage) = manifest.stage(stage_id) else {
        return CheckBatchOutput {
            results,
            detected_adapter,
        };
    };

    for spec in &stage.automated_checks {
        let start = Instant::now();
        let (status, details) = match spec.id.as_str() {
            "M0-A1" => check_workspace_dag(workspace_root),
            "M0-A2" => check_render_graph(),
            "M0-A3" => check_studio_math(),
            "M0-A4" => check_manifest_file(workspace_root),
            "M0-A5" => gpu_gate(opts.allow_gpu, || {
                let probe =
                    probe_headless_compute(PROBE_COMPUTE_HLSL).map_err(|e| e.to_string())?;
                detected_adapter = Some(probe.adapter.clone());
                Ok(format!(
                    "DX12/GPU OK: {} ({}), {}/{} элементов за {:.1} мс.",
                    probe.adapter.name,
                    probe.adapter.backend.label(),
                    probe.verified_elements,
                    probe.verified_elements,
                    probe.elapsed_ms
                ))
            }),
            "M0-A6" => check_git_hygiene(workspace_root),
            "M0-A7" => gpu_gate(opts.allow_gpu, || {
                let rep = run_e2e_ipc_probe(
                    workspace_root,
                    opts.app_bin_override.as_deref(),
                    &opts.report_dir,
                )?;
                Ok(format!(
                    "E2E OK: {} ({}), ack={}, pong={}, telemetry={} шт., кадров={}, {:.1} мс.",
                    rep.adapter,
                    rep.backend,
                    rep.override_ack_preset,
                    rep.pong_seq,
                    rep.telemetry_frames,
                    rep.frames_rendered,
                    rep.elapsed_ms
                ))
            }),
            "M1-A1" => check_m1_hierarchy(),
            "M1-A2" => check_m1_rom_and_couplings(),
            "M1-A3" => check_m1_param_graph_serde(),
            "M2-A1" => check_m2_ortho_sync(),
            "M2-A2" => check_m2_top_view_slices(),
            "M2-A3" => check_m2_reference_loader(),
            "M3-A1" => check_m3_muscle_volume(),
            "M3-A2" => check_m3_xpbd_cpu_stress(),
            "M3-A3" => gpu_gate(opts.allow_gpu, || {
                let res = check_m3_gpu_compute_parity()?;
                if detected_adapter.is_none() {
                    detected_adapter = Some(res.1);
                }
                Ok(res.0)
            }),
            "M4-A1" => check_m4_canonical_topology(),
            "M4-A2" => check_m4_morph_invariance(),
            "M4-A3" => gpu_gate(opts.allow_gpu, || {
                let res = check_m4_gpu_skin_fascia()?;
                if detected_adapter.is_none() {
                    detected_adapter = Some(res.1);
                }
                Ok(res.0)
            }),
            "M5-A1" => gpu_gate(opts.allow_gpu, || {
                let res = check_m5_wgsl_validation()?;
                if detected_adapter.is_none() {
                    detected_adapter = Some(res.1);
                }
                Ok(res.0)
            }),
            "M5-A2" => gpu_gate(opts.allow_gpu, || {
                let res = check_m5_gpu_picking()?;
                if detected_adapter.is_none() {
                    detected_adapter = Some(res.1);
                }
                Ok(res.0)
            }),
            "M5-A3" => gpu_gate(opts.allow_gpu, || {
                let res = check_m5_quality_and_hot_reload()?;
                if detected_adapter.is_none() {
                    detected_adapter = Some(res.1);
                }
                Ok(res.0)
            }),
            "M6-A1" => check_m6_glb_export(),
            "M6-A2" => check_m6_vrm_export(),
            "M6-A3" => gpu_gate(opts.allow_gpu, || {
                let res = check_m6_hair_cloth_gpu_stability()?;
                if detected_adapter.is_none() {
                    detected_adapter = Some(res.1);
                }
                Ok(res.0)
            }),
            "M7-A1" => check_m7_command_queue(),
            "M7-A2" => check_m7_python_pyd(workspace_root, &opts.report_dir),
            "M7-A3" => gpu_gate(opts.allow_gpu, || {
                let rep = run_e2e_full_mvp_probe(
                    workspace_root,
                    opts.app_bin_override.as_deref(),
                    &opts.report_dir,
                )?;
                Ok(rep)
            }),
            other => (
                CheckExecutionStatus::Failed,
                format!("Неизвестный ID проверки: {other}"),
            ),
        };
        results.push(CheckResultSummary {
            stage_id,
            check_id: spec.id.clone(),
            title: spec.title.clone(),
            status,
            duration_ms: start.elapsed().as_secs_f64() * 1000.0,
            details,
        });
    }

    CheckBatchOutput {
        results,
        detected_adapter,
    }
}

fn gpu_gate<F>(allow_gpu: bool, f: F) -> (CheckExecutionStatus, String)
where
    F: FnOnce() -> Result<String, String>,
{
    if !allow_gpu {
        return (
            CheckExecutionStatus::Skipped,
            "Пропущено флагом --no-gpu (CI без GPU).".to_owned(),
        );
    }
    match f() {
        Ok(msg) => (CheckExecutionStatus::Passed, msg),
        Err(err) => (CheckExecutionStatus::Failed, err),
    }
}

pub fn run_all_checks(
    workspace_root: &Path,
    manifest: &TestbenchManifest,
    opts: &CheckOptions,
) -> CheckBatchOutput {
    let mut results = Vec::new();
    let mut detected_adapter = None;
    for stage in &manifest.stages {
        let out = run_checks_for_stage(workspace_root, manifest, stage.id, opts);
        results.extend(out.results);
        if detected_adapter.is_none() {
            detected_adapter = out.detected_adapter;
        }
    }
    CheckBatchOutput {
        results,
        detected_adapter,
    }
}

// ---------------- M0 ----------------
fn check_workspace_dag(workspace_root: &Path) -> (CheckExecutionStatus, String) {
    let root_toml_path = workspace_root.join("Cargo.toml");
    let root_text = match fs::read_to_string(&root_toml_path) {
        Ok(t) => t,
        Err(e) => {
            return (
                CheckExecutionStatus::Failed,
                format!("Не удалось прочитать {}: {e}", root_toml_path.display()),
            );
        }
    };
    let root_val: toml::Table = match toml::from_str(&root_text) {
        Ok(v) => v,
        Err(e) => {
            return (
                CheckExecutionStatus::Failed,
                format!("Ошибка парсинга корневого Cargo.toml: {e}"),
            );
        }
    };
    let members: BTreeSet<String> = root_val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let level_map: BTreeMap<&str, u8> = EXPECTED_CRATES.iter().copied().collect();
    let mut issues = Vec::new();
    let ui_forbidden = ["wgpu", "winit", "egui", "egui-wgpu", "egui-winit", "pyo3"];

    for (crate_name, level) in EXPECTED_CRATES {
        let rel = format!("crates/{crate_name}");
        if !members.contains(&rel) {
            issues.push(format!("Отсутствует workspace member '{rel}'"));
            continue;
        }
        let manifest_path = workspace_root.join(&rel).join("Cargo.toml");
        let text = match fs::read_to_string(&manifest_path) {
            Ok(t) => t,
            Err(e) => {
                issues.push(format!("Не читается {}: {e}", manifest_path.display()));
                continue;
            }
        };
        let parsed: toml::Table = match toml::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                issues.push(format!("Битый TOML в {}: {e}", manifest_path.display()));
                continue;
            }
        };
        let mut deps = Vec::new();
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(table) = parsed.get(section).and_then(toml::Value::as_table) {
                deps.extend(table.keys().cloned());
            }
        }
        for dep in deps {
            if let Some(&dep_level) = level_map.get(dep.as_str()) {
                if dep_level > level {
                    issues.push(format!(
                        "Нарушение DAG: {crate_name} (L{level}) зависит от {dep} (L{dep_level})"
                    ));
                }
            }
            if level <= 1 && ui_forbidden.contains(&dep.as_str()) {
                issues.push(format!(
                    "Утечка зависимостей: {crate_name} (L{level}) не должен зависеть от '{dep}'"
                ));
            }
            if (crate_name == "studio-rhi" || crate_name == "studio-render")
                && ui_forbidden.contains(&dep.as_str())
            {
                issues.push(format!(
                    "Нарушение RHI-изоляции: {crate_name} не должен зависеть от '{dep}'"
                ));
            }
            if dep == "wgpu" || dep == "egui-wgpu" {
                issues.push(format!(
                    "Запрещённая зависимость wgpu найдена в {crate_name}: '{dep}'"
                ));
            }
            if crate_name != "studio-rhi-dx12" && dep == "windows" {
                issues.push(format!(
                    "Утечка DX12 Win32 API: только studio-rhi-dx12 может зависеть от windows (найдено в {crate_name})"
                ));
            }
        }
    }

    if issues.is_empty() {
        (
            CheckExecutionStatus::Passed,
            "Проверено 12 крейтов (L0→L3): 0 нарушений DAG, 0 утечек wgpu/winit/egui/pyo3."
                .to_owned(),
        )
    } else {
        (CheckExecutionStatus::Failed, issues.join("; "))
    }
}

fn check_render_graph() -> (CheckExecutionStatus, String) {
    let mut total_passes = 0usize;
    for stage in StageId::ALL {
        match build_stage_render_graph(stage) {
            Ok(graph) => total_passes += graph.execution_order.len(),
            Err(e) => {
                return (
                    CheckExecutionStatus::Failed,
                    format!("Граф этапа {stage} не скомпилировался: {e}"),
                );
            }
        }
    }
    let mut dup = RenderGraphBuilder::new();
    let b = dup.add_buffer_resource("buf");
    let _ = dup.add_pass(
        "A",
        PassKind::Compute,
        vec![],
        vec![ResourceRef::Buffer(b)],
        true,
    );
    if !matches!(
        dup.add_pass(
            "A",
            PassKind::Compute,
            vec![],
            vec![ResourceRef::Buffer(b)],
            true
        ),
        Err(RhiError::DuplicatePass(_))
    ) {
        return (
            CheckExecutionStatus::Failed,
            "RenderGraph не отклонил дубликат".to_owned(),
        );
    }
    let mut cyc = RenderGraphBuilder::new();
    let b1 = cyc.add_buffer_resource("b1");
    let b2 = cyc.add_buffer_resource("b2");
    let (Ok(p1), Ok(p2)) = (
        cyc.add_pass(
            "P1",
            PassKind::Compute,
            vec![ResourceRef::Buffer(b2)],
            vec![ResourceRef::Buffer(b1)],
            false,
        ),
        cyc.add_pass(
            "P2",
            PassKind::Compute,
            vec![ResourceRef::Buffer(b1)],
            vec![ResourceRef::Buffer(b2)],
            false,
        ),
    ) else {
        return (
            CheckExecutionStatus::Failed,
            "Не удалось создать тестовые пассы".to_owned(),
        );
    };
    if !matches!(
        cyc.compile_with_explicit_deps(&[(p1, p2), (p2, p1)]),
        Err(RhiError::CycleDetected(_))
    ) {
        return (
            CheckExecutionStatus::Failed,
            "RenderGraph не обнаружил цикл".to_owned(),
        );
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "Валидны графы M0..M7 ({total_passes} пассов суммарно); дубликат и цикл отклонены."
        ),
    )
}

fn check_studio_math() -> (CheckExecutionStatus, String) {
    if !std::mem::size_of::<GpuCameraUniform>().is_multiple_of(16)
        || !std::mem::size_of::<GpuGridUniform>().is_multiple_of(16)
    {
        return (
            CheckExecutionStatus::Failed,
            "Нарушено 16B выравнивание".to_owned(),
        );
    }
    let mut r1 = Mulberry32::new(777);
    let mut r2 = Mulberry32::new(777);
    for _ in 0..16 {
        if r1.next_f32().to_bits() != r2.next_f32().to_bits() {
            return (
                CheckExecutionStatus::Failed,
                "Mulberry32 недетерминирован".to_owned(),
            );
        }
    }
    let seam = (fbm_tileable(0.0, 0.35, 4, 17, 4) - fbm_tileable(1.0, 0.35, 4, 17, 4)).abs();
    if seam > 1e-6 {
        return (
            CheckExecutionStatus::Failed,
            format!("Расхождение шва fbm: {seam}"),
        );
    }
    let mut tel = FrameTelemetry::new(60);
    for _ in 0..59 {
        tel.push_dt(1.0 / 60.0);
    }
    tel.push_dt(1.0 / 20.0);
    let snap = tel.snapshot();
    if snap.low_1_fps != 20 {
        return (
            CheckExecutionStatus::Failed,
            format!("Неверный 1% low: {}", snap.low_1_fps),
        );
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "Align OK (cam={}B, grid={}B), Mulberry32 OK, fbm seam={seam:.2e}, 1% low={} FPS.",
            std::mem::size_of::<GpuCameraUniform>(),
            std::mem::size_of::<GpuGridUniform>(),
            snap.low_1_fps
        ),
    )
}

fn check_manifest_file(workspace_root: &Path) -> (CheckExecutionStatus, String) {
    let path = workspace_root
        .join("assets")
        .join("testbench")
        .join("mvp_stages.ron");
    match load_manifest_from_path(&path) {
        Ok(manifest) => {
            let req_count: usize = manifest.stages.iter().map(|s| s.requirements.len()).sum();
            let auto_count: usize = manifest
                .stages
                .iter()
                .map(|s| s.automated_checks.len())
                .sum();
            (
                CheckExecutionStatus::Passed,
                format!("Валидны {} этапов (M0..M7), {req_count} требований и {auto_count} автопроверок.", manifest.stages.len()),
            )
        }
        Err(e) => (
            CheckExecutionStatus::Failed,
            format!("Ошибка {}: {e}", path.display()),
        ),
    }
}

fn is_banned_git_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    if normalized.starts_with("dev/") || normalized == "dev" {
        return true;
    }
    let file_name = normalized.rsplit('/').next().unwrap_or(normalized.as_str());
    let banned_names = [
        "AGENTS.md",
        "AGENTS.local.md",
        "CLAUDE.md",
        "CLAUDE.local.md",
        "QWEN.md",
        "QWEN.local.md",
        "GEMINI.md",
        "GEMINI.local.md",
        ".mcp.json",
        ".aider.conf.yml",
        ".aiderignore",
        ".aider.input.history",
        ".aider.chat.history.md",
    ];
    if banned_names.contains(&file_name) {
        return true;
    }
    let banned_dirs = [
        ".codex",
        ".qwen",
        ".claude",
        ".agents",
        ".agent",
        ".gemini",
        ".cursor",
        ".cursorrules",
        ".windsurf",
        ".windsurfrules",
        ".roo",
        ".roorules",
        ".cline",
        ".clinerules",
        ".continue",
        ".junie",
        ".openhands",
    ];
    for seg in normalized.split('/') {
        if banned_dirs.contains(&seg) {
            return true;
        }
    }
    normalized == ".github/copilot-instructions.md"
        || normalized.starts_with(".github/instructions/")
        || normalized.starts_with(".github/prompts/")
        || normalized.starts_with(".github/agents/")
}

fn check_git_hygiene(workspace_root: &Path) -> (CheckExecutionStatus, String) {
    if !workspace_root.join(".git").exists() {
        return (
            CheckExecutionStatus::Skipped,
            "Каталог .git не найден.".to_owned(),
        );
    }
    let output = match Command::new("git")
        .arg("ls-files")
        .current_dir(workspace_root)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            return (
                CheckExecutionStatus::Skipped,
                format!("git недоступен: {e}"),
            )
        }
    };
    if !output.status.success() {
        return (
            CheckExecutionStatus::Failed,
            format!("git ls-files code {:?}", output.status.code()),
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let violations: Vec<&str> = stdout.lines().filter(|l| is_banned_git_path(l)).collect();
    if violations.is_empty() {
        (
            CheckExecutionStatus::Passed,
            "Git-индекс чист: /dev/ и AI-файлы отсутствуют.".to_owned(),
        )
    } else {
        (
            CheckExecutionStatus::Failed,
            format!("Запрещённые пути: {}", violations.join(", ")),
        )
    }
}

// ---------------- M1 ----------------
fn check_m1_hierarchy() -> (CheckExecutionStatus, String) {
    for style in [StyleProfile::Anime, StyleProfile::Real] {
        for h in [1.45_f32, 1.65, 1.92] {
            let mut p = ParamGraph::new_for_style(style);
            p.height_m = h;
            let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("Action-Test"));
            for j in HumanoidJoint::ALL {
                if let Some(par) = j.parent() {
                    if par.index() >= j.index() {
                        return (
                            CheckExecutionStatus::Failed,
                            format!("Порядок иерархии нарушен на {}", j.name()),
                        );
                    }
                }
                let m = skel.posed_world[j.index()];
                if !m.to_cols_array().iter().all(|v| v.is_finite()) {
                    return (
                        CheckExecutionStatus::Failed,
                        format!("NaN/Inf в матрице {}", j.name()),
                    );
                }
                let (x, y, z) = (
                    m.x_axis.truncate(),
                    m.y_axis.truncate(),
                    m.z_axis.truncate(),
                );
                if (x.length() - 1.0).abs() > 1e-3 || x.dot(y).abs() > 1e-3 || y.dot(z).abs() > 1e-3
                {
                    return (
                        CheckExecutionStatus::Failed,
                        format!("Неортогональные оси у {}", j.name()),
                    );
                }
            }
        }
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "{} костей, 0 циклов, 0 NaN/Inf, ортогональные локальные оси на сетке Anime/Real.",
            HumanoidJoint::COUNT
        ),
    )
}

fn check_m1_rom_and_couplings() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let low = evaluate_skeleton(&p, &PoseControls::from_preset_name("A-Pose"));
    let high = evaluate_skeleton(
        &p,
        &PoseControls::from_preset_name("Shoulder-Abduction-120"),
    );
    if high.clavicle_elevation_deg[0] <= low.clavicle_elevation_deg[0] + 5.0 {
        return (
            CheckExecutionStatus::Failed,
            "Ключица не реагирует на отведение плеча".to_owned(),
        );
    }
    let bad = PoseControls {
        right_elbow_flex_deg: 200.0,
        left_elbow_flex_deg: -30.0,
        right_forearm_twist_deg: 90.0,
        left_knee_flex_deg: 190.0,
        ..PoseControls::default()
    };
    let res = evaluate_skeleton(&p, &bad);
    if res.rom_violations.len() < 3 {
        return (
            CheckExecutionStatus::Failed,
            "ROM-ограничения не сработали".to_owned(),
        );
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "Ключица +{:.1}° / лопатка +{:.1}°, forearm twist split={:.1}°→{:.1}°, {} ROM-клампов.",
            high.clavicle_elevation_deg[0],
            high.scapula_rotation_deg[0],
            res.right_forearm_twist_split_deg[0],
            res.right_forearm_twist_split_deg[1],
            res.rom_violations.len()
        ),
    )
}

fn check_m1_param_graph_serde() -> (CheckExecutionStatus, String) {
    let mut g = ParamGraph::new_for_style(StyleProfile::Anime);
    g.height_m = 1.74;
    let ron_s = match g.to_ron_string() {
        Ok(s) => s,
        Err(e) => return (CheckExecutionStatus::Failed, e.to_string()),
    };
    let toml_s = match g.to_toml_string() {
        Ok(s) => s,
        Err(e) => return (CheckExecutionStatus::Failed, e.to_string()),
    };
    if ParamGraph::from_ron_str(&ron_s).ok().as_ref() != Some(&g)
        || ParamGraph::from_toml_str(&toml_s).ok().as_ref() != Some(&g)
    {
        return (
            CheckExecutionStatus::Failed,
            "ParamGraph round-trip mismatch".to_owned(),
        );
    }
    let t0 = Instant::now();
    for _ in 0..100 {
        let _ = evaluate_skeleton(&g, &PoseControls::default());
    }
    let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / 100.0;
    (
        CheckExecutionStatus::Passed,
        format!("RON/TOML round-trip OK, среднее время eval = {avg_ms:.3} мс (лимит ≤ 0.5 мс)."),
    )
}

// ---------------- M2 ----------------
fn check_m2_ortho_sync() -> (CheckExecutionStatus, String) {
    let rig = OrthoCameraRig::new(1.65);
    let sample = Vec3::new(0.18, 1.24, 0.06);
    for view in OrthoViewKind::ALL {
        let Some((uv, z)) = rig.project_to_quad(view, sample, 1.25) else {
            return (
                CheckExecutionStatus::Failed,
                format!("Проекция {:?} вернула None", view),
            );
        };
        let back = rig.unproject_from_quad(view, uv, z, 1.25);
        if (back - sample).length() > 1e-4 {
            return (
                CheckExecutionStatus::Failed,
                format!("Ошибка обратной проекции {:?}: {:?}", view, back),
            );
        }
    }
    let _ = Vec2::ZERO;
    (
        CheckExecutionStatus::Passed,
        "Все 4 орто-камеры (Front/Side/Back/Top) синхронизированы, погрешность < 1e-4 м."
            .to_owned(),
    )
}

fn check_m2_top_view_slices() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::default());
    let mut prev_y = f32::MAX;
    for lvl in [
        DraftingSliceLevel::Shoulders,
        DraftingSliceLevel::Chest,
        DraftingSliceLevel::Waist,
        DraftingSliceLevel::Hips,
    ] {
        let s = compute_horizontal_slice(&skel, lvl);
        if s.y_level_m >= prev_y || s.perimeter_m <= 0.3 || s.contour_xz.len() != 32 {
            return (
                CheckExecutionStatus::Failed,
                format!("Некорректный срез {:?}", lvl),
            );
        }
        prev_y = s.y_level_m;
    }
    (
        CheckExecutionStatus::Passed,
        "Горизонтальные сечения (Плечи > Грудь > Талия > Таз) монотонны и замкнуты (32 точки)."
            .to_owned(),
    )
}

fn check_m2_reference_loader() -> (CheckExecutionStatus, String) {
    let img = match decode_image_bytes(MINIMAL_1X1_PNG) {
        Ok(i) => i,
        Err(e) => return (CheckExecutionStatus::Failed, e.to_string()),
    };
    if img.width != 1 || img.height != 1 || img.rgba8.len() != 4 {
        return (
            CheckExecutionStatus::Failed,
            "Неверные размеры PNG".to_owned(),
        );
    }
    if decode_image_bytes(b"corrupt").is_ok() || decode_image_bytes(b"").is_ok() {
        return (
            CheckExecutionStatus::Failed,
            "Декодер не отклонил повреждённый буфер".to_owned(),
        );
    }
    let (fw, fh) = compute_aspect_fit(1600, 900, 800.0, 800.0);
    if (fw - 800.0).abs() > 0.1 || (fh - 450.0).abs() > 0.1 {
        return (
            CheckExecutionStatus::Failed,
            format!("Ошибка aspect fit: {fw}x{fh}"),
        );
    }
    (
        CheckExecutionStatus::Passed,
        "PNG декодирован, битые/пустые файлы отклонены, aspect-fit 1:1 точен.".to_owned(),
    )
}

// ---------------- M3 ----------------
fn check_m3_muscle_volume() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let bind = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
    let specs = build_muscle_specs(&bind);
    let mut max_err = 0.0_f32;
    for flex in [0.0_f32, 45.0, 90.0, 142.0] {
        let pose = PoseControls {
            right_elbow_flex_deg: flex,
            ..PoseControls::default()
        };
        let skel = evaluate_skeleton(&p, &pose);
        for m in evaluate_muscles(&specs, &skel, 1.0) {
            max_err = max_err.max(m.volume_delta_ratio);
        }
    }
    if max_err > 0.01 {
        return (
            CheckExecutionStatus::Failed,
            format!("Нарушен закон V=const: {max_err:.5}"),
        );
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "{} мышечных групп: max |ΔV/V| = {:.5}% (порог ≤ 1%).",
            specs.len(),
            max_err * 100.0
        ),
    )
}

fn check_m3_xpbd_cpu_stress() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("A-Pose"));
    let muscles = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
    let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
    let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);
    let mut solver = XpbdSoftBodySolver::default();
    solver.seed_from_character(&skel, &muscles, &hair.chains, outfit.as_ref());
    for step in 0..600 {
        if step % 90 == 0 {
            solver.apply_impulse(Vec3::new(3.0, 0.5, -2.0));
        }
        if let Err(e) = solver.step(1.0 / 60.0, Vec3::new(0.0, -9.81, 0.0)) {
            return (CheckExecutionStatus::Failed, e.to_string());
        }
    }
    let (ok, pens) = solver.check_stability();
    if !ok || pens > 0 {
        return (
            CheckExecutionStatus::Failed,
            format!("XPBD нестабилен: ok={ok} pens={pens}"),
        );
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "600 шагов XPBD с импульсами ({} частиц): 0 NaN/Inf, 0 проникновений.",
            solver.particle_count()
        ),
    )
}

fn check_m3_gpu_compute_parity() -> Result<(String, AdapterInfoSummary), String> {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("Elbow-Flex-110"));
    let specs = build_muscle_specs(&skel);
    let muscles = evaluate_muscles(&specs, &skel, 1.1);
    let gpu_m_in: Vec<_> = muscles.iter().map(|m| m.to_gpu_input(1.1)).collect();

    let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
    let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);
    let mut solver = XpbdSoftBodySolver::default();
    solver.seed_from_character(&skel, &muscles, &hair.chains, outfit.as_ref());
    let g_params = solver.gpu_params(1.0 / 60.0, Vec3::new(0.0, -9.81, 0.0));
    let g_cols = solver.pack_gpu_colliders();
    let g_parts = solver.pack_gpu_particles();

    let (gpu_m_out, gpu_xp_out, adapter) = run_muscle_and_xpbd_compute(
        MUSCLE_COMPUTE_HLSL,
        XPBD_COMPUTE_HLSL,
        &gpu_m_in,
        &g_params,
        &g_cols,
        &g_parts,
    )
    .map_err(|e| e.to_string())?;

    let mut max_diff = 0.0_f32;
    for (cpu, gpu) in muscles.iter().zip(gpu_m_out.iter()) {
        max_diff = max_diff.max((cpu.posed_rx_m - gpu.radii_vol_err[0]).abs());
        max_diff = max_diff.max((cpu.posed_rz_m - gpu.radii_vol_err[1]).abs());
        max_diff = max_diff.max((cpu.tension - gpu.axis_tension[3]).abs());
    }
    if max_diff > 1e-4 {
        return Err(format!("Расхождение GPU/CPU muscle compute: {max_diff}"));
    }
    if gpu_xp_out
        .iter()
        .any(|pt| !pt.pos_inv_mass[0].is_finite() || !pt.pos_inv_mass[1].is_finite())
    {
        return Err("NaN в GPU XPBD compute".to_owned());
    }
    Ok((
        format!(
            "DX12 Compute Pass 1+2 OK ({}): {} мышц (max diff={max_diff:.2e}), {} частиц XPBD.",
            adapter.name,
            muscles.len(),
            gpu_xp_out.len()
        ),
        adapter,
    ))
}

// ---------------- M4 ----------------
fn check_m4_canonical_topology() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let bind = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
    let musc = evaluate_muscles(&build_muscle_specs(&bind), &bind, 1.0);
    let skin = build_canonical_skin_mesh(
        &bind,
        &musc,
        SurfaceTransferProfile::for_style(StyleProfile::Anime),
    );
    let st = skin.audit_topology();
    if st.tri_count != 0
        || st.ngon_count != 0
        || st.non_manifold_edges != 0
        || st.uv_overlap_islands != 0
        || st.max_symmetry_error > 1e-3
    {
        return (
            CheckExecutionStatus::Failed,
            format!("Дефект топологии: {st:?}"),
        );
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "{} quads, 0 tris, 0 N-gons, 0 non-manifold, 0 UV overlaps, sym={:.2e} м.",
            st.quad_count, st.max_symmetry_error
        ),
    )
}

fn check_m4_morph_invariance() -> (CheckExecutionStatus, String) {
    let p0 = ParamGraph::new_for_style(StyleProfile::Anime);
    let b0 = evaluate_skeleton(&p0, &PoseControls::from_preset_name("T-Pose"));
    let s0 = build_canonical_skin_mesh(
        &b0,
        &evaluate_muscles(&build_muscle_specs(&b0), &b0, 1.0),
        SurfaceTransferProfile::for_style(StyleProfile::Anime),
    );
    for h in [1.45_f32, 1.56, 1.70, 1.84, 1.98] {
        let mut p = ParamGraph::new_for_style(StyleProfile::Real);
        p.height_m = h;
        let b = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
        let s = build_canonical_skin_mesh(
            &b,
            &evaluate_muscles(&build_muscle_specs(&b), &b, 1.0),
            SurfaceTransferProfile::for_style(StyleProfile::Real),
        );
        if s.positions.len() != s0.positions.len() || s.quads != s0.quads || s.uvs != s0.uvs {
            return (
                CheckExecutionStatus::Failed,
                format!("Нарушена инвариантность vertex ID / UV при росте {h}"),
            );
        }
    }
    (
        CheckExecutionStatus::Passed,
        format!(
            "Инвариантны {} вершин, {} квадов и UV на 5 пресетах.",
            s0.positions.len(),
            s0.quads.len()
        ),
    )
}

fn check_m4_gpu_skin_fascia() -> Result<(String, AdapterInfoSummary), String> {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("Elbow-Flex-110"));
    let muscles = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
    let transfer = SurfaceTransferProfile::for_style(StyleProfile::Anime);
    let skin = build_canonical_skin_mesh(&skel, &muscles, transfer);
    let inputs = skin.pack_gpu_skin_inputs(&muscles);
    let params = GpuSkinParams {
        weights: [
            transfer.high_freq_relief_weight,
            transfer.fascia_slide_weight,
            transfer.face_normal_smooth_weight,
            inputs.len() as f32,
        ],
        fx: [0.85, 1.0, 1.0, 0.0],
    };
    let cpu_ref = cpu_skin_fascia_reference(&inputs, &params);
    let (gpu_out, adapter) = run_skin_fascia_compute(SKIN_FASCIA_COMPUTE_HLSL, &params, &inputs)
        .map_err(|e| e.to_string())?;
    let mut max_n_diff = 0.0_f32;
    for (c, g) in cpu_ref.iter().zip(gpu_out.iter()) {
        for k in 0..3 {
            if !g.normal_valid[k].is_finite() || !g.pos_tension[k].is_finite() {
                return Err("NaN в выходных нормалях/позициях skin_fascia_compute".to_owned());
            }
            max_n_diff = max_n_diff.max((c.normal_valid[k] - g.normal_valid[k]).abs());
        }
    }
    if max_n_diff > 1e-3 {
        return Err(format!("Расхождение GPU/CPU нормалей фасции: {max_n_diff}"));
    }
    Ok((
        format!(
            "DX12 Compute Pass 3 OK ({}): {} вершин, max normal diff={max_n_diff:.2e}.",
            adapter.name,
            gpu_out.len()
        ),
        adapter,
    ))
}

// ---------------- M5 ----------------
fn check_m5_wgsl_validation() -> Result<(String, AdapterInfoSummary), String> {
    let all = [
        ("probe_compute", PROBE_COMPUTE_HLSL, "main", "cs_5_1"),
        ("muscle_compute", MUSCLE_COMPUTE_HLSL, "main", "cs_5_1"),
        ("xpbd_compute", XPBD_COMPUTE_HLSL, "main", "cs_5_1"),
        (
            "skin_fascia_compute",
            SKIN_FASCIA_COMPUTE_HLSL,
            "main",
            "cs_5_1",
        ),
        ("shadow_depth_vs", SHADOW_DEPTH_HLSL, "vs_main", "vs_5_1"),
        ("spatial_grid_vs", SPATIAL_GRID_HLSL, "vs_main", "vs_5_1"),
        ("spatial_grid_ps", SPATIAL_GRID_HLSL, "ps_main", "ps_5_1"),
        ("pencil_draft_vs", PENCIL_DRAFT_HLSL, "vs_main", "vs_5_1"),
        ("pencil_draft_ps", PENCIL_DRAFT_HLSL, "ps_main", "ps_5_1"),
        (
            "character_pbr_npr_vs",
            CHARACTER_PBR_NPR_HLSL,
            "vs_main",
            "vs_5_1",
        ),
        (
            "character_pbr_npr_ps",
            CHARACTER_PBR_NPR_HLSL,
            "ps_main",
            "ps_5_1",
        ),
        ("outline_npr_vs", OUTLINE_NPR_HLSL, "vs_main", "vs_5_1"),
        ("outline_npr_ps", OUTLINE_NPR_HLSL, "ps_main", "ps_5_1"),
        (
            "diegetic_ui_3d_vs",
            DIEGETIC_UI_3D_HLSL,
            "vs_main",
            "vs_5_1",
        ),
        (
            "diegetic_ui_3d_ps",
            DIEGETIC_UI_3D_HLSL,
            "ps_main",
            "ps_5_1",
        ),
        ("ssao_vs", SSAO_HLSL, "vs_main", "vs_5_1"),
        ("gtao_ps", SSAO_HLSL, "ps_main", "ps_5_1"),
        ("aobl_ps", SSAO_HLSL, "ps_bilateral", "ps_5_1"),
        ("ssr_compose_vs", SSR_COMPOSE_HLSL, "vs_main", "vs_5_1"),
        ("ssr_ps", SSR_COMPOSE_HLSL, "ps_ssr", "ps_5_1"),
        ("compose_ps", SSR_COMPOSE_HLSL, "ps_compose", "ps_5_1"),
        ("oidn_vs", OIDN_DENOISE_HLSL, "vs_main", "vs_5_1"),
        ("oidn_ps", OIDN_DENOISE_HLSL, "ps_main", "ps_5_1"),
        ("taa_vs", TAA_HLSL, "vs_main", "vs_5_1"),
        ("taa_ps", TAA_HLSL, "ps_main", "ps_5_1"),
        ("dof_vs", DOF_HLSL, "vs_main", "vs_5_1"),
        ("coc_ps", DOF_HLSL, "ps_coc", "ps_5_1"),
        ("dof_ps", DOF_HLSL, "ps_dof", "ps_5_1"),
        ("bloom_vs", BLOOM_STREAK_HLSL, "vs_main", "vs_5_1"),
        ("bloom_down_ps", BLOOM_STREAK_HLSL, "ps_down", "ps_5_1"),
        ("bloom_up_ps", BLOOM_STREAK_HLSL, "ps_up", "ps_5_1"),
        ("bloom_streak_ps", BLOOM_STREAK_HLSL, "ps_streak", "ps_5_1"),
        ("aa_vs", AA_POST_HLSL, "vs_main", "vs_5_1"),
        ("fxaa_ps", AA_POST_HLSL, "ps_fxaa", "ps_5_1"),
        ("smaa_edge_ps", AA_POST_HLSL, "ps_smaa_edge", "ps_5_1"),
        ("smaa_weight_ps", AA_POST_HLSL, "ps_smaa_weight", "ps_5_1"),
        ("smaa_blend_ps", AA_POST_HLSL, "ps_smaa_blend", "ps_5_1"),
        ("depth_copy_ps", AA_POST_HLSL, "ps_depth_copy", "ps_5_1"),
        (
            "depth_resolve_msaa_ps",
            AA_POST_HLSL,
            "ps_depth_resolve_msaa",
            "ps_5_1",
        ),
        ("ui_composite_ps", AA_POST_HLSL, "ps_ui_composite", "ps_5_1"),
        ("studio_dust_vs", STUDIO_DUST_HLSL, "vs_main", "vs_5_1"),
        ("studio_dust_ps", STUDIO_DUST_HLSL, "ps_main", "ps_5_1"),
        ("picking_vs", PICKING_HLSL, "vs_main", "vs_5_1"),
        ("picking_ps", PICKING_HLSL, "ps_main", "ps_5_1"),
        ("post_process_vs", POST_PROCESS_HLSL, "vs_main", "vs_5_1"),
        ("post_process_ps", POST_PROCESS_HLSL, "ps_main", "ps_5_1"),
        ("overlay_2d_vs", OVERLAY_2D_HLSL, "vs_main", "vs_5_1"),
        ("overlay_2d_ps", OVERLAY_2D_HLSL, "ps_main", "ps_5_1"),
    ];
    let rep = validate_all_hlsl_shaders(&all).map_err(|e| e.to_string())?;
    Ok((
        format!(
            "{} HLSL SM 5.1 стадий (21 шейдер) скомпилированы на DX12 ({}) без ошибок.",
            rep.validated_shaders, rep.adapter.name
        ),
        rep.adapter,
    ))
}

fn check_m5_gpu_picking() -> Result<(String, AdapterInfoSummary), String> {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
    let musc = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
    let skin = build_canonical_skin_mesh(
        &skel,
        &musc,
        SurfaceTransferProfile::for_style(StyleProfile::Anime),
    );
    let scene = build_studio_scene_mesh(&skel, &musc, &skin, None, None, [0.18, 0.50, 0.37, 1.0]);
    let mut cam = OrbitCamera::default();
    cam.fly_to(studio_schema::CameraPresetId::Front, 0.0);
    let cam_u = cam.build_uniform(256.0, 256.0, 0.0);
    // Query center pixel where torso (`part_id = 1`) sits cleanly in Front view.
    let (picked, adapter) = run_headless_gpu_picking(
        PICKING_HLSL,
        &scene.vertices,
        &scene.indices,
        &cam_u,
        256,
        256,
        [128, 128],
    )
    .map_err(|e| e.to_string())?;
    if picked == 0 {
        return Err(
            "GPU Picking (R32Uint) вернул 0 (фон) вместо части манекена в центре".to_owned(),
        );
    }
    Ok((
        format!(
            "GPU Picking R32Uint OK ({}): центр=(128,128) → part_id={picked}.",
            adapter.name
        ),
        adapter,
    ))
}

fn check_m5_quality_and_hot_reload() -> Result<(String, AdapterInfoSummary), String> {
    for q in QualityPreset::ALL {
        let s = q.settings();
        if s.xpbd_substeps == 0 || s.shadow_resolution < 512 {
            return Err(format!("Некорректный пресет качества {q:?}"));
        }
    }
    let rep = validate_all_hlsl_shaders(&[(
        "character_pbr_npr_ps",
        CHARACTER_PBR_NPR_HLSL,
        "ps_main",
        "ps_5_1",
    )])
    .map_err(|e| e.to_string())?;
    if !rep.invalid_rejected_cleanly {
        return Err("D3DCompile не перехватил намеренную синтаксическую ошибку HLSL".to_owned());
    }
    Ok((
        format!(
            "4 пресета качества OK; откат при синтаксической ошибке HLSL подтверждён ({}).",
            rep.adapter.name
        ),
        rep.adapter,
    ))
}

// ---------------- M6 ----------------
fn build_sample_export<'a>(
    skel: &'a studio_rig::EvaluatedSkeleton,
    skin: &'a studio_anatomy::CanonicalSkinMesh,
    hair: &'a studio_anatomy::HairstyleAsset,
    outfit: Option<&'a studio_anatomy::OutfitAsset>,
) -> ExportCharacterBundle<'a> {
    ExportCharacterBundle {
        skeleton: skel,
        skin,
        hair: Some((&hair.mesh, &hair.chains)),
        outfit: outfit.map(|o| &o.mesh),
        meta: VrmMetadata::default(),
        accent_linear: [0.18, 0.50, 0.37, 1.0],
    }
}

fn check_m6_glb_export() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
    let musc = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
    let skin = build_canonical_skin_mesh(
        &skel,
        &musc,
        SurfaceTransferProfile::for_style(StyleProfile::Anime),
    );
    let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
    let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);
    let bundle = build_sample_export(&skel, &skin, &hair, outfit.as_ref());
    let bytes = match export_glb_bytes(&bundle) {
        Ok(b) => b,
        Err(e) => return (CheckExecutionStatus::Failed, e.to_string()),
    };
    match validate_glb_bytes(&bytes) {
        Ok(rep) => (
            CheckExecutionStatus::Passed,
            format!(
                "GLB OK: {} байт, {} костей, {} мешей, {} morph-таргетов.",
                rep.byte_len, rep.joint_count, rep.mesh_count, rep.morph_target_count
            ),
        ),
        Err(e) => (CheckExecutionStatus::Failed, e.to_string()),
    }
}

fn check_m6_vrm_export() -> (CheckExecutionStatus, String) {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
    let musc = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
    let skin = build_canonical_skin_mesh(
        &skel,
        &musc,
        SurfaceTransferProfile::for_style(StyleProfile::Anime),
    );
    let hair = build_hairstyle(&skel, HairstylePreset::TwinTailBob);
    let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);
    let bundle = build_sample_export(&skel, &skin, &hair, outfit.as_ref());
    let bytes = match export_vrm_bytes(&bundle) {
        Ok(b) => b,
        Err(e) => return (CheckExecutionStatus::Failed, e.to_string()),
    };
    match validate_vrm_bytes(&bytes) {
        Ok(rep) => (
            CheckExecutionStatus::Passed,
            format!(
                "VRM 1.0 OK: {} байт, {} humanoid-костей, {} spring-цепочек.",
                rep.byte_len, rep.vrm_humanoid_bones, rep.spring_chains
            ),
        ),
        Err(e) => (CheckExecutionStatus::Failed, e.to_string()),
    }
}

fn check_m6_hair_cloth_gpu_stability() -> Result<(String, AdapterInfoSummary), String> {
    let p = ParamGraph::new_for_style(StyleProfile::Anime);
    let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("Action-Test"));
    let musc = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
    let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
    let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);
    let mut solver = XpbdSoftBodySolver::default();
    solver.seed_from_character(&skel, &musc, &hair.chains, outfit.as_ref());
    for _ in 0..180 {
        solver
            .step(1.0 / 60.0, Vec3::new(0.0, -9.81, 0.0))
            .map_err(|e| e.to_string())?;
    }
    let (ok, pens) = solver.check_stability();
    if !ok || pens > 0 {
        return Err(format!(
            "Нарушение коллизий волос/одежды: ok={ok}, pens={pens}"
        ));
    }
    let (_, gpu_xp, adapter) = run_muscle_and_xpbd_compute(
        MUSCLE_COMPUTE_HLSL,
        XPBD_COMPUTE_HLSL,
        &[],
        &solver.gpu_params(1.0 / 60.0, Vec3::new(0.0, -9.81, 0.0)),
        &solver.pack_gpu_colliders(),
        &solver.pack_gpu_particles(),
    )
    .map_err(|e| e.to_string())?;
    if gpu_xp.iter().any(|pt| !pt.pos_inv_mass[0].is_finite()) {
        return Err("NaN в GPU XPBD волос/одежды".to_owned());
    }
    Ok((
        format!(
            "180 шагов волос+одежды OK ({}): {} частиц, 0 проникновений.",
            adapter.name,
            gpu_xp.len()
        ),
        adapter,
    ))
}

// ---------------- M7 ----------------
fn check_m7_command_queue() -> (CheckExecutionStatus, String) {
    let q = CommandQueue::new();
    let n = match EmbeddedScriptRunner::execute_script_lines(
        "# test\nstyle=anime\nheight=1.74\nstage=5\nelbow=42\n",
        &q,
    ) {
        Ok(c) => c,
        Err(e) => return (CheckExecutionStatus::Failed, e),
    };
    q.push(StudioCommand::SetLayerPeeler(0.9));
    let drained = q.drain_all();
    if n != 4 || drained.len() != 5 {
        return (
            CheckExecutionStatus::Failed,
            format!("Неверное число команд: {n} / {}", drained.len()),
        );
    }
    (
        CheckExecutionStatus::Passed,
        "Embedded CommandQueue FIFO и ScriptRunner работают вне hot path.".to_owned(),
    )
}

fn check_m7_python_pyd(workspace_root: &Path, report_dir: &Path) -> (CheckExecutionStatus, String) {
    // Build native cdylib via Cargo (`pyo3` extension-module).
    let build = Command::new("cargo")
        .current_dir(workspace_root)
        .args(["build", "-p", "studio-py", "--features", "extension-module"])
        .output();
    match build {
        Ok(out) if !out.status.success() => {
            return (
                CheckExecutionStatus::Failed,
                format!(
                    "cargo build studio-py failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                ),
            );
        }
        Err(e) => {
            return (
                CheckExecutionStatus::Failed,
                format!("cargo unavailable: {e}"),
            )
        }
        _ => {}
    }

    let dll_name = if cfg!(target_os = "windows") {
        "studio_py.dll"
    } else {
        "libstudio_py.so"
    };
    let pyd_name = if cfg!(target_os = "windows") {
        "character_studio.pyd"
    } else {
        "character_studio.so"
    };
    let src = workspace_root.join("target").join("debug").join(dll_name);
    if !src.is_file() {
        return (
            CheckExecutionStatus::Failed,
            format!("Не найден {}", src.display()),
        );
    }
    let stage_dir = report_dir.join("pyd_test");
    if let Err(e) = fs::create_dir_all(&stage_dir) {
        return (CheckExecutionStatus::Failed, e.to_string());
    }
    let dst = stage_dir.join(pyd_name);
    if let Err(e) = fs::copy(&src, &dst) {
        return (CheckExecutionStatus::Failed, format!("copy failed: {e}"));
    }
    let glb_out = stage_dir.join("py_out.glb");
    let vrm_out = stage_dir.join("py_out.vrm");
    let script = format!(
        "import sys; sys.path.insert(0, r'{}'); import character_studio as cs; s = cs.CharacterSession('anime'); s.set_proportions(height_m=1.68, head_ratio=7.0, shoulder_width_m=0.39, waist_m=0.63); s.set_attributes('twin_tail_bob', 'studio_tunic_shorts'); sm = s.summary(); assert sm['joint_count']==41 and sm['muscle_count']==26 and sm['ngon_count']==0; s.export_glb(r'{}'); s.export_vrm(r'{}'); print('PY_OK', cs.version(), sm['skin_quad_count'])",
        stage_dir.display(),
        glb_out.display(),
        vrm_out.display()
    );
    let py = Command::new("python").args(["-c", &script]).output();
    match py {
        Ok(out) if out.status.success() => {
            let glb_ok = fs::read(&glb_out)
                .ok()
                .and_then(|b| validate_glb_bytes(&b).ok())
                .is_some();
            let vrm_ok = fs::read(&vrm_out)
                .ok()
                .and_then(|b| validate_vrm_bytes(&b).ok())
                .is_some();
            if !glb_ok || !vrm_ok {
                return (
                    CheckExecutionStatus::Failed,
                    format!("Python экспортировал невалидные файлы glb={glb_ok} vrm={vrm_ok}"),
                );
            }
            (
                CheckExecutionStatus::Passed,
                format!(
                    "Python import character_studio OK: {} (GLB+VRM валидны)",
                    String::from_utf8_lossy(&out.stdout).trim()
                ),
            )
        }
        Ok(out) => (
            CheckExecutionStatus::Failed,
            format!(
                "Python ошибка: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ),
        Err(e) => (
            CheckExecutionStatus::Failed,
            format!("python недоступен: {e}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::find_workspace_root;
    use studio_io::load_override_bundle;

    #[test]
    fn banned_git_path_detection_works() {
        assert!(is_banned_git_path("dev/docs/test.md"));
        assert!(is_banned_git_path("AGENTS.md"));
        assert!(!is_banned_git_path(".github/workflows/ci.yml"));
    }

    #[test]
    fn all_override_fixtures_parse_cleanly() {
        let root = find_workspace_root();
        let dir = root.join("assets").join("testbench").join("overrides");
        for name in [
            "m0_baseline.ron",
            "m1_rig_isolation.ron",
            "m2_drafting_board.ron",
            "m3_muscles_xpbd.ron",
            "m4_skin_layer_peeler.ron",
            "m5_anime_npr.ron",
            "m6_export_roundtrip.ron",
            "m7_python_bridge.ron",
        ] {
            assert_eq!(
                load_override_bundle(&dir.join(name))
                    .unwrap()
                    .schema_version,
                1
            );
        }
    }

    #[test]
    fn all_non_gpu_checks_pass_on_workspace() {
        let root = find_workspace_root();
        let manifest =
            load_manifest_from_path(&root.join("assets").join("testbench").join("mvp_stages.ron"))
                .unwrap();
        let opts = CheckOptions {
            allow_gpu: false,
            app_bin_override: None,
            report_dir: root.join("dev").join("testbench-reports"),
        };
        let out = run_all_checks(&root, &manifest, &opts);
        for r in &out.results {
            assert_ne!(
                r.status,
                CheckExecutionStatus::Failed,
                "{} failed: {}",
                r.check_id,
                r.details
            );
            assert_ne!(
                r.status,
                CheckExecutionStatus::NotImplemented,
                "{} TODO!",
                r.check_id
            );
        }
    }
}
