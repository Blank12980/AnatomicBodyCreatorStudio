mod app;
mod checks;
mod runner;
mod workspace;

use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use clap::Parser;
use studio_io::{load_manifest_from_path, load_signoff_report, render_markdown_report};
use studio_schema::{CheckExecutionStatus, StageId, TestbenchManifest};

use crate::app::TestbenchApp;
use crate::checks::{run_all_checks, run_checks_for_stage, CheckOptions};
use crate::runner::run_e2e_ipc_probe;
use crate::workspace::find_workspace_root;

#[derive(Parser, Debug)]
#[command(
    name = "studio-testbench",
    about = "External launcher, data-override controller, and QA runner for AnatomicBodyCreatorStudio"
)]
struct Cli {
    /// Print summary table of all MVP stages (M0..M7).
    #[arg(long)]
    list: bool,

    /// Print full requirements, steps, and Blender MCP guide for a stage (e.g. M0).
    #[arg(long)]
    show: Option<String>,

    /// Run automated checks for a stage (M0..M7) or 'all'.
    #[arg(long)]
    check: Option<String>,

    /// Skip GPU compute probes and live studio-app launch probes (for CI without GPU).
    #[arg(long)]
    no_gpu: bool,

    /// Treat NotImplemented checks as failures (strict release gate).
    #[arg(long)]
    strict: bool,

    /// Export full Markdown verification report to the given path.
    #[arg(long)]
    export_md: Option<PathBuf>,

    /// Open the lightweight Testbench UI window, render 5 frames, and exit cleanly.
    #[arg(long)]
    smoke_window: bool,

    /// Run the E2E launch probe: spawn studio-app, inject live overrides over IPC, verify acks.
    #[arg(long)]
    smoke_e2e: bool,

    /// Explicit path to `studio-app.exe` binary.
    #[arg(long)]
    app_bin: Option<PathBuf>,

    /// Directory where user signoff.json, active_override.json, and exported reports live.
    #[arg(long)]
    report_dir: Option<PathBuf>,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    let workspace_root = find_workspace_root();
    let manifest_path = workspace_root
        .join("assets")
        .join("testbench")
        .join("mvp_stages.ron");
    let manifest = match load_manifest_from_path(&manifest_path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ERROR: Failed to load {}: {e}", manifest_path.display());
            return ExitCode::FAILURE;
        }
    };
    let report_dir = cli
        .report_dir
        .unwrap_or_else(|| workspace_root.join("dev").join("testbench-reports"));

    if cli.list {
        print_stage_list(&manifest);
        return ExitCode::SUCCESS;
    }

    if let Some(stage_str) = cli.show {
        let stage_id = match StageId::from_str(&stage_str) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("ERROR: {e}");
                return ExitCode::FAILURE;
            }
        };
        print_stage_detail(&manifest, stage_id);
        return ExitCode::SUCCESS;
    }

    if cli.smoke_e2e {
        return match run_e2e_ipc_probe(&workspace_root, cli.app_bin.as_deref(), &report_dir) {
            Ok(rep) => {
                println!(
                    "E2E OK: {} ({}), ack={}, pong={}, telemetry={} шт., frames={}, {:.1} ms",
                    rep.adapter,
                    rep.backend,
                    rep.override_ack_preset,
                    rep.pong_seq,
                    rep.telemetry_frames,
                    rep.frames_rendered,
                    rep.elapsed_ms
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ERROR: E2E probe failed: {e}");
                ExitCode::FAILURE
            }
        };
    }

    if let Some(target) = cli.check {
        let opts = CheckOptions {
            allow_gpu: !cli.no_gpu,
            app_bin_override: cli.app_bin.clone(),
            report_dir: report_dir.clone(),
        };
        let output = if target.eq_ignore_ascii_case("all") {
            run_all_checks(&workspace_root, &manifest, &opts)
        } else {
            let stage_id = match StageId::from_str(&target) {
                Ok(id) => id,
                Err(e) => {
                    eprintln!("ERROR: {e}");
                    return ExitCode::FAILURE;
                }
            };
            run_checks_for_stage(&workspace_root, &manifest, stage_id, &opts)
        };

        let mut failed = false;
        let mut not_impl = false;
        for r in &output.results {
            println!(
                "[{}] {} {} ({:.1} ms) — {}",
                r.status.label_ru(),
                r.check_id,
                r.title,
                r.duration_ms,
                r.details
            );
            match r.status {
                CheckExecutionStatus::Failed => failed = true,
                CheckExecutionStatus::NotImplemented => not_impl = true,
                CheckExecutionStatus::Passed | CheckExecutionStatus::Skipped => {}
            }
        }
        if let Some(md_path) = cli.export_md {
            if let Err(e) = write_markdown(&report_dir, &md_path, &manifest, &output.results) {
                eprintln!("ERROR: {e}");
                return ExitCode::FAILURE;
            }
        }
        return if failed || (cli.strict && not_impl) {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }

    if let Some(md_path) = cli.export_md {
        let opts = CheckOptions {
            allow_gpu: !cli.no_gpu,
            app_bin_override: cli.app_bin.clone(),
            report_dir: report_dir.clone(),
        };
        let checks = run_all_checks(&workspace_root, &manifest, &opts).results;
        if let Err(e) = write_markdown(&report_dir, &md_path, &manifest, &checks) {
            eprintln!("ERROR: {e}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    let app = TestbenchApp::new(
        workspace_root,
        report_dir,
        cli.app_bin,
        manifest,
        cli.smoke_window,
    );
    match app.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ERROR: {e}");
            ExitCode::FAILURE
        }
    }
}

fn write_markdown(
    report_dir: &std::path::Path,
    md_path: &std::path::Path,
    manifest: &TestbenchManifest,
    checks: &[studio_schema::CheckResultSummary],
) -> Result<(), String> {
    let signoff = load_signoff_report(&report_dir.join("signoff.json"))
        .map_err(|e| format!("Failed to load signoff.json: {e}"))?;
    if let Some(parent) = md_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }
    let md = render_markdown_report(manifest, &signoff, checks);
    std::fs::write(md_path, md)
        .map_err(|e| format!("Failed to write {}: {e}", md_path.display()))?;
    println!("Exported Markdown report to {}", md_path.display());
    Ok(())
}

fn print_stage_list(manifest: &TestbenchManifest) {
    println!(
        "{:<5} | {:<18} | {:<10} | {:<18} | Название",
        "Этап", "Статус", "Треб./Авто", "Blender MCP"
    );
    println!("{}", "-".repeat(104));
    for stage in &manifest.stages {
        println!(
            "{:<5} | {:<18} | {:>4}/{:<5} | {:<18} | {}",
            stage.id,
            stage.impl_status.label_ru(),
            stage.requirements.len(),
            stage.automated_checks.len(),
            stage.blender_mcp.role.label_ru(),
            stage.title
        );
    }
}

fn print_stage_detail(manifest: &TestbenchManifest, stage_id: StageId) {
    let Some(stage) = manifest.stage(stage_id) else {
        return;
    };
    println!("=== {} — {} ===", stage.id, stage.title);
    println!("Цель: {}", stage.goal);
    println!("Статус: {}", stage.impl_status.label_ru());
    println!("UX: {}", stage.ux_stage_ref);
    println!("Крейты: {}", stage.crates.join(", "));
    println!("\nАвтопроверки:");
    for c in &stage.automated_checks {
        println!(
            "  - {} ({}): {}",
            c.id,
            if c.requires_gpu { "GPU" } else { "CPU" },
            c.title
        );
    }
    println!("\nТребования:");
    for r in &stage.requirements {
        println!(
            "  - {} [{} | {}] {} — метрика: {}",
            r.id,
            r.category.label_ru(),
            r.method.label_ru(),
            r.title,
            r.target_metric
        );
    }
    println!(
        "\nBlender MCP ({}): {}",
        stage.blender_mcp.role.label_ru(),
        stage.blender_mcp.rationale
    );
    for (i, step) in stage.blender_mcp.protocol_steps.iter().enumerate() {
        println!("  {}. {step}", i + 1);
    }
}
