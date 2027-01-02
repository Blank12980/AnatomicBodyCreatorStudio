mod app;
mod boot;
mod ipc;
mod motion;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use studio_io::load_override_bundle;
use studio_render::build_stage_render_graph;
use studio_schema::{StageId, StageIsolationMode, StudioOverrideBundle};
use tracing::info;

use crate::app::{parse_view, StudioApp, Subject, WindowHint};

#[derive(Parser, Debug)]
#[command(
    name = "studio-app",
    about = "AnatomicBodyCreatorStudio — Native DirectX 12 3D Character Studio"
)]
struct Cli {
    /// Load an initial override data bundle (RON or JSON) injected by testbench or user presets.
    #[arg(long)]
    override_file: Option<PathBuf>,

    /// Enable JSON-lines IPC on stdin/stdout for live override injection from studio-testbench.
    #[arg(long)]
    testbench_ipc: bool,

    /// Render N frames and exit cleanly (used by smoke tests and E2E verification).
    #[arg(long)]
    smoke_frames: Option<u64>,

    /// Capture 78 native DX12 screenshots including movement, layers, portraits and hairstyles, then exit.
    #[arg(long)]
    capture_dir: Option<PathBuf>,

    /// Open the animation lab. With --capture-dir capture only its five motion views.
    #[arg(long, conflicts_with = "testbench_ipc")]
    developer: bool,

    /// Load a saved studio model configuration (.json) on startup.
    #[arg(
        long,
        conflicts_with_all = ["testbench_ipc", "capture_dir", "look_sheet", "developer"]
    )]
    model: Option<PathBuf>,

    /// Render the illustrated looks from every side into this folder with
    /// their models, then exit.
    #[arg(long, conflicts_with_all = ["testbench_ipc", "capture_dir", "developer"])]
    look_sheet: Option<PathBuf>,

    /// Limit --look-sheet to the given characters. Repeat for several.
    #[arg(long, requires = "look_sheet", value_parser = Subject::parse)]
    look: Vec<Subject>,

    /// Limit --look-sheet to the given views and editor pages.
    #[arg(long, requires = "look_sheet", value_parser = parse_view)]
    view: Vec<String>,

    /// Optional window X position (logical pixels).
    #[arg(long)]
    window_x: Option<i32>,

    /// Optional window Y position (logical pixels).
    #[arg(long)]
    window_y: Option<i32>,

    /// Window width (logical pixels).
    #[arg(long, default_value_t = 1440)]
    window_width: u32,

    /// Window height (logical pixels).
    #[arg(long, default_value_t = 900)]
    window_height: u32,

    /// Print diagnostic information and exit.
    #[arg(long)]
    info: bool,
}

fn main() -> ExitCode {
    // Always log to stderr so stdout stays strictly clean for JSON-lines IPC.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    if cli.info {
        let graph = build_stage_render_graph(StageId::M0);
        let pass_count = graph.map_or(0, |g| g.execution_order.len());
        info!(passes = pass_count, "studio-app DX12 info requested");
        println!("AnatomicBodyCreatorStudio (studio-app) — Native DirectX 12 3D Studio");
        println!("Backend: DX12 Native (`studio-rhi-dx12` / HLSL SM 5.1 / ABCS v1)");
        println!("Render Graph passes: {pass_count}");
        return ExitCode::SUCCESS;
    }

    let (overrides, has_override_overlay) = if let Some(path) = &cli.override_file {
        match load_override_bundle(path) {
            Ok(bundle) => (bundle, true),
            Err(err) => {
                eprintln!(
                    "ERROR: Failed to load override file '{}': {err}",
                    path.display()
                );
                return ExitCode::FAILURE;
            }
        }
    } else {
        let mut bundle = StudioOverrideBundle::for_stage(StageId::M0);
        bundle.isolation = StageIsolationMode::FullStudio;
        bundle.preset_name = "standalone".to_owned();
        (bundle, cli.testbench_ipc)
    };

    let hint = WindowHint {
        x: cli.window_x,
        y: cli.window_y,
        width: cli.window_width,
        height: cli.window_height,
    };

    let initial_model = if let Some(path) = cli.model {
        match studio_io::load_model_config_from_path(&path) {
            Ok(model) => Some((path, model)),
            Err(err) => {
                eprintln!(
                    "ERROR: Failed to load model configuration '{}': {err}",
                    path.display()
                );
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    if cli.capture_dir.is_none() && cli.look_sheet.is_none() && cli.smoke_frames.is_none() {
        return match boot::run_with_startup_loader(
            overrides,
            has_override_overlay,
            cli.testbench_ipc,
            cli.developer,
            initial_model,
            hint,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("ERROR: {err}");
                ExitCode::FAILURE
            }
        };
    }

    let mut app = StudioApp::new(
        overrides,
        has_override_overlay,
        cli.testbench_ipc,
        cli.smoke_frames,
        cli.capture_dir,
        hint,
    );
    if let Some((path, model)) = initial_model {
        app.apply_startup_model(path, model);
    }
    if cli.developer {
        app.start_developer();
    }
    if let Some(dir) = cli.look_sheet {
        let looks = if cli.look.is_empty() {
            Subject::looks().collect()
        } else {
            cli.look
        };
        app.start_look_sheet(dir, &looks, &cli.view);
    }
    match app.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ERROR: {err}");
            ExitCode::FAILURE
        }
    }
}
