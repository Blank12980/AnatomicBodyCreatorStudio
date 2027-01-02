pub mod gltf_export;
pub mod image_loader;
pub mod model_config;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

pub use gltf_export::{
    export_glb_bytes, export_glb_to_path, export_vrm_bytes, export_vrm_to_path, validate_glb_bytes,
    validate_vrm_bytes, ExportCharacterBundle, ExportValidationReport, VrmMetadata,
};
pub use image_loader::{compute_aspect_fit, decode_image_bytes, load_image_rgba8, DecodedImage};
pub use model_config::{
    deserialize_model_config_json, load_model_config_from_path, save_model_config_to_path,
    serialize_model_config_json, HairStyleKind, OutfitStyleKind, ResolvedStudioModel,
    StudioModelConfig, MAX_MODEL_CONFIG_BYTES, MODEL_CONFIG_FORMAT, MODEL_CONFIG_SCHEMA_VERSION,
};
use studio_schema::{
    CheckResultSummary, SchemaError, StageGateSummary, StageSignoffReport, StudioOverrideBundle,
    TestbenchManifest, UserVerdict,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("I/O error at '{path}': {source}")]
    Fs {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse RON manifest: {0}")]
    RonParse(#[from] ron::error::SpannedError),
    #[error("failed to parse or serialize JSON at '{path}': {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("manifest validation failed: {0}")]
    Schema(#[from] SchemaError),
    #[error("image decode error: {0}")]
    ImageDecode(String),
    #[error("export validation error: {0}")]
    ExportValidation(String),
    #[error("invalid model configuration: {0}")]
    ModelConfig(String),
}

/// Parses and validates a declarative RON testbench manifest.
pub fn parse_manifest_ron(text: &str) -> Result<TestbenchManifest, IoError> {
    let manifest: TestbenchManifest = ron::from_str(text)?;
    manifest.validate()?;
    Ok(manifest)
}

/// Loads and validates a declarative RON testbench manifest from disk.
pub fn load_manifest_from_path(path: &Path) -> Result<TestbenchManifest, IoError> {
    let content = fs::read_to_string(path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })?;
    parse_manifest_ron(&content)
}

/// Loads a user sign-off JSON report. Returns an empty report if the file does not exist yet.
pub fn load_signoff_report(path: &Path) -> Result<StageSignoffReport, IoError> {
    if !path.exists() {
        return Ok(StageSignoffReport::default());
    }
    let content = fs::read_to_string(path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&content).map_err(|source| IoError::Json {
        path: path.to_path_buf(),
        source,
    })
}

/// Atomically writes a pretty JSON sign-off report, creating parent directories if needed.
pub fn save_signoff_report(path: &Path, report: &StageSignoffReport) -> Result<(), IoError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|source| IoError::Fs {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_string_pretty(report).map_err(|source| IoError::Json {
        path: path.to_path_buf(),
        source,
    })?;

    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|source| IoError::Fs {
        path: tmp_path.clone(),
        source,
    })?;
    fs::rename(&tmp_path, path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })
}

/// Loads a `StudioOverrideBundle` from either `.ron` or `.json` based on file extension.
pub fn load_override_bundle(path: &Path) -> Result<StudioOverrideBundle, IoError> {
    let content = fs::read_to_string(path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })?;
    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_json {
        serde_json::from_str(&content).map_err(|source| IoError::Json {
            path: path.to_path_buf(),
            source,
        })
    } else {
        Ok(ron::from_str(&content)?)
    }
}

/// Atomically writes a `StudioOverrideBundle` as pretty JSON.
pub fn save_override_bundle_json(
    path: &Path,
    bundle: &StudioOverrideBundle,
) -> Result<(), IoError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|source| IoError::Fs {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_string_pretty(bundle).map_err(|source| IoError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|source| IoError::Fs {
        path: tmp_path.clone(),
        source,
    })?;
    fs::rename(&tmp_path, path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })
}

/// Renders a human-readable Markdown acceptance report covering all stages, checks, and sign-offs.
#[must_use]
pub fn render_markdown_report(
    manifest: &TestbenchManifest,
    signoff: &StageSignoffReport,
    checks: &[CheckResultSummary],
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# {} — Отчёт приёмки MVP Testbench\n",
        manifest.project_name
    );
    let _ = writeln!(out, "- **Фокус MVP:** {}", manifest.mvp_focus);
    let _ = writeln!(
        out,
        "- **Версия схемы манифеста:** {}",
        manifest.schema_version
    );
    if !signoff.updated_at.is_empty() {
        let _ = writeln!(out, "- **Обновлено:** {}", signoff.updated_at);
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Сводка этапов\n");
    let _ = writeln!(
        out,
        "| Этап | Название | Статус | Требования (Pass/Total) | Автопроверки (Pass/Total) | Blender MCP |"
    );
    let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- |");
    for stage in &manifest.stages {
        let sum = StageGateSummary::compute(stage, signoff, checks);
        let _ = writeln!(
            out,
            "| **{}** | {} | {} | {}/{} | {}/{} | {} |",
            stage.id,
            stage.title,
            stage.impl_status.label_ru(),
            sum.passed_reqs,
            sum.total_reqs,
            sum.auto_passed,
            sum.auto_total,
            stage.blender_mcp.role.label_ru(),
        );
    }
    let _ = writeln!(out);

    for stage in &manifest.stages {
        let _ = writeln!(out, "## {} — {}\n", stage.id, stage.title);
        let _ = writeln!(out, "{}\n", stage.goal);
        let _ = writeln!(out, "- **UX-слой:** {}", stage.ux_stage_ref);
        let _ = writeln!(out, "- **Крейты:** {}", stage.crates.join(", "));
        let _ = writeln!(
            out,
            "- **Blender MCP:** {} — {}\n",
            stage.blender_mcp.role.label_ru(),
            stage.blender_mcp.rationale
        );

        let _ = writeln!(out, "### Автопроверки\n");
        let _ = writeln!(out, "| ID | Проверка | Статус | мс | Детали |");
        let _ = writeln!(out, "| --- | --- | --- | --- | --- |");
        for spec in &stage.automated_checks {
            if let Some(res) = checks.iter().find(|c| c.check_id == spec.id) {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | **{}** | {:.1} | {} |",
                    spec.id,
                    spec.title,
                    res.status.label_ru(),
                    res.duration_ms,
                    res.details.replace('|', "\\|")
                );
            } else {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | — | — | Не запускалась |",
                    spec.id, spec.title
                );
            }
        }
        let _ = writeln!(out);

        let _ = writeln!(out, "### Требования и ручная приёмка\n");
        let _ = writeln!(
            out,
            "| ID | Требование | Категория | Метрика | Вердикт | Заметки |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- |");
        for req in &stage.requirements {
            let entry = signoff.requirement_signoffs.get(&req.id);
            let verdict = entry.map_or(UserVerdict::Pending, |e| e.verdict);
            let notes = entry.map_or("", |e| e.notes.as_str()).replace('|', "\\|");
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} | {} |",
                req.id,
                req.title,
                req.category.label_ru(),
                req.target_metric,
                verdict.label_ru(),
                notes
            );
        }
        let _ = writeln!(out);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_schema::{
        AutomatedCheckSpec, BlenderMcpGuide, BlenderMcpRole, CheckExecutionStatus,
        RequirementCategory, RequirementSignoff, RequirementSpec, StageId, StageImplStatus,
        StageSpec, VerificationMethod,
    };

    fn minimal_manifest() -> TestbenchManifest {
        let stages = StageId::ALL
            .iter()
            .map(|id| StageSpec {
                id: *id,
                title: format!("Title {id}"),
                goal: "Goal".to_owned(),
                impl_status: StageImplStatus::Planned,
                crates: vec!["studio-math".to_owned()],
                ux_stage_ref: "UX".to_owned(),
                depends_on: vec![],
                entry_criteria: vec!["e".to_owned()],
                exit_criteria: vec!["x".to_owned()],
                automated_checks: vec![AutomatedCheckSpec {
                    id: format!("{id}-A1"),
                    title: "A1".to_owned(),
                    description: "d".to_owned(),
                    requires_gpu: false,
                }],
                requirements: vec![RequirementSpec {
                    id: format!("{id}-R1"),
                    title: "R1".to_owned(),
                    category: RequirementCategory::Functional,
                    mandatory: true,
                    method: VerificationMethod::InteractiveUser,
                    target_metric: "ok".to_owned(),
                    acceptance_criteria: "works".to_owned(),
                    user_steps: vec!["check".to_owned()],
                }],
                blender_mcp: BlenderMcpGuide {
                    role: BlenderMcpRole::Optional,
                    rationale: "compare".to_owned(),
                    protocol_steps: vec!["open blender".to_owned()],
                    suggested_prompt: "verify".to_owned(),
                },
            })
            .collect();
        TestbenchManifest {
            schema_version: 1,
            project_name: "Test".to_owned(),
            mvp_focus: "Anime".to_owned(),
            stages,
        }
    }

    #[test]
    fn signoff_save_load_roundtrip_and_malformed_error() {
        let dir = std::env::temp_dir().join(format!("studio-io-test-{}", std::process::id()));
        let path = dir.join("signoff.json");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(
            load_signoff_report(&path).unwrap(),
            StageSignoffReport::default()
        );

        let mut report = StageSignoffReport {
            schema_version: 1,
            updated_at: "2026-12-25T00:00:00Z".to_owned(),
            requirement_signoffs: Default::default(),
        };
        report.requirement_signoffs.insert(
            "M0-R1".to_owned(),
            RequirementSignoff {
                verdict: UserVerdict::Pass,
                notes: "Checked OK".to_owned(),
                updated_at: "2026-12-25T00:00:00Z".to_owned(),
            },
        );
        save_signoff_report(&path, &report).unwrap();
        assert_eq!(load_signoff_report(&path).unwrap(), report);

        fs::write(&path, "{broken json").unwrap();
        assert!(matches!(
            load_signoff_report(&path),
            Err(IoError::Json { .. })
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_manifest_rejects_broken_ron_and_renders_markdown() {
        assert!(parse_manifest_ron("not valid ron").is_err());
        let manifest = minimal_manifest();
        let ron_str = ron::to_string(&manifest).unwrap();
        let parsed = parse_manifest_ron(&ron_str).unwrap();
        let checks = vec![CheckResultSummary {
            stage_id: StageId::M0,
            check_id: "M0-A1".to_owned(),
            title: "A1".to_owned(),
            status: CheckExecutionStatus::Passed,
            duration_ms: 1.5,
            details: "all good".to_owned(),
        }];
        let md = render_markdown_report(&parsed, &StageSignoffReport::default(), &checks);
        assert!(md.contains("# Test — Отчёт приёмки MVP Testbench"));
        assert!(md.contains("| `M0-A1` | A1 | **PASS** | 1.5 | all good |"));
    }

    #[test]
    fn override_bundle_loads_ron_and_json_and_errors_on_corrupt() {
        let dir = std::env::temp_dir().join(format!("studio-io-ovr-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let bundle = StudioOverrideBundle::for_stage(StageId::M4);
        let json_path = dir.join("ovr.json");
        save_override_bundle_json(&json_path, &bundle).unwrap();
        assert_eq!(load_override_bundle(&json_path).unwrap(), bundle);

        let ron_path = dir.join("ovr.ron");
        fs::write(&ron_path, ron::to_string(&bundle).unwrap()).unwrap();
        assert_eq!(load_override_bundle(&ron_path).unwrap(), bundle);

        fs::write(&json_path, "{broken").unwrap();
        assert!(matches!(
            load_override_bundle(&json_path),
            Err(IoError::Json { .. })
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn glb_and_vrm_export_validate_strictly_and_image_loader_rejects_corrupt() {
        use studio_anatomy::{
            build_canonical_skin_mesh, build_hairstyle, build_muscle_specs, build_outfit,
            evaluate_muscles, SurfaceTransferProfile,
        };
        use studio_rig::{evaluate_skeleton, ParamGraph, PoseControls};
        use studio_schema::{HairstylePreset, OutfitPreset, StyleProfile};

        let params = ParamGraph::new_for_style(StyleProfile::Anime);
        let skel = evaluate_skeleton(&params, &PoseControls::from_preset_name("T-Pose"));
        let muscles = evaluate_muscles(&build_muscle_specs(&skel), &skel, 1.0);
        let skin = build_canonical_skin_mesh(
            &skel,
            &muscles,
            SurfaceTransferProfile::for_style(StyleProfile::Anime),
        );
        let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
        let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts);

        let bundle = ExportCharacterBundle {
            skeleton: &skel,
            skin: &skin,
            hair: Some((&hair.mesh, &hair.chains)),
            outfit: outfit.as_ref().map(|o| &o.mesh),
            meta: VrmMetadata::default(),
            accent_linear: [0.18, 0.50, 0.37, 1.0],
        };
        let glb = export_glb_bytes(&bundle).unwrap();
        let glb_rep = validate_glb_bytes(&glb).unwrap();
        assert_eq!(glb_rep.joint_count, 41);
        assert_eq!(glb_rep.mesh_count, 3);
        assert_eq!(glb_rep.morph_target_count, 7);

        let vrm = export_vrm_bytes(&bundle).unwrap();
        let vrm_rep = validate_vrm_bytes(&vrm).unwrap();
        assert!(vrm_rep.vrm_humanoid_bones >= 15);
        assert!(vrm_rep.spring_chains >= 5);

        assert!(decode_image_bytes(b"").is_err());
        assert!(decode_image_bytes(b"not a png").is_err());
        let (fw, fh) = compute_aspect_fit(1920, 1080, 500.0, 500.0);
        assert!((fw - 500.0).abs() < 1e-3 && (fh - 281.25).abs() < 0.1);
    }
}
