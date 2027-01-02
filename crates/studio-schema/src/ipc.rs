use serde::{Deserialize, Serialize};

use crate::overrides::{StageIsolationMode, StudioOverrideBundle};
use crate::studio::{CameraPresetId, StudioThemeMode, UxStage};

/// JSON-lines commands sent from `studio-testbench` to a running `studio-app` process via `stdin`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TestbenchToAppMessage {
    ApplyOverrides(Box<StudioOverrideBundle>),
    FlyCamera(CameraPresetId),
    SetTheme(StudioThemeMode),
    SelectUxStage(UxStage),
    ExportAsset { format: String, output_path: String },
    Ping { seq: u64 },
    Shutdown,
}

/// JSON-lines events reported back from `studio-app` to `studio-testbench` via `stdout`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AppToTestbenchMessage {
    Ready {
        pid: u32,
        adapter: String,
        backend: String,
        surface_size: [u32; 2],
        isolation: StageIsolationMode,
        preset_name: String,
    },
    Telemetry {
        fps: u32,
        frame_ms: f32,
        low_1_fps: u32,
        frame_index: u64,
        active_preset: CameraPresetId,
        active_theme: StudioThemeMode,
        isolation: StageIsolationMode,
        preset_name: String,
        render_graph_passes: Vec<String>,
    },
    OverrideAck {
        preset_name: String,
        isolation: StageIsolationMode,
    },
    ExportResult {
        ok: bool,
        path: String,
        details: String,
    },
    Pong {
        seq: u64,
    },
    Error {
        message: String,
    },
    ShuttingDown {
        frames_rendered: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testbench::StageId;

    #[test]
    fn ipc_messages_roundtrip_json_lines() {
        let outgoing = vec![
            TestbenchToAppMessage::ApplyOverrides(Box::new(StudioOverrideBundle::for_stage(
                StageId::M2,
            ))),
            TestbenchToAppMessage::FlyCamera(CameraPresetId::Face),
            TestbenchToAppMessage::SetTheme(StudioThemeMode::DarkHighContrast),
            TestbenchToAppMessage::SelectUxStage(UxStage::Skin4),
            TestbenchToAppMessage::ExportAsset {
                format: "glb".to_owned(),
                output_path: "out.glb".to_owned(),
            },
            TestbenchToAppMessage::Ping { seq: 42 },
            TestbenchToAppMessage::Shutdown,
        ];
        for msg in outgoing {
            let line = serde_json::to_string(&msg).unwrap();
            assert!(!line.contains('\n'));
            let decoded: TestbenchToAppMessage = serde_json::from_str(&line).unwrap();
            assert_eq!(decoded, msg);
        }

        let incoming = vec![
            AppToTestbenchMessage::Ready {
                pid: 1234,
                adapter: "RTX".to_owned(),
                backend: "wgpu / DX12".to_owned(),
                surface_size: [900, 860],
                isolation: StageIsolationMode::Stage(StageId::M0),
                preset_name: "m0_baseline".to_owned(),
            },
            AppToTestbenchMessage::Telemetry {
                fps: 60,
                frame_ms: 16.6,
                low_1_fps: 55,
                frame_index: 120,
                active_preset: CameraPresetId::ThreeQuarter,
                active_theme: StudioThemeMode::LightHighContrast,
                isolation: StageIsolationMode::FullStudio,
                preset_name: "m7_python_bridge".to_owned(),
                render_graph_passes: vec!["ViewportGridPass".to_owned()],
            },
            AppToTestbenchMessage::OverrideAck {
                preset_name: "m4_skin_layer_peeler".to_owned(),
                isolation: StageIsolationMode::Stage(StageId::M4),
            },
            AppToTestbenchMessage::ExportResult {
                ok: true,
                path: "out.glb".to_owned(),
                details: "ok".to_owned(),
            },
            AppToTestbenchMessage::Pong { seq: 7 },
            AppToTestbenchMessage::Error {
                message: "boom".to_owned(),
            },
            AppToTestbenchMessage::ShuttingDown { frames_rendered: 8 },
        ];
        for msg in incoming {
            let line = serde_json::to_string(&msg).unwrap();
            assert!(!line.contains('\n'));
            let decoded: AppToTestbenchMessage = serde_json::from_str(&line).unwrap();
            assert_eq!(decoded, msg);
        }
    }
}
