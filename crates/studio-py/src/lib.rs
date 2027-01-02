#[cfg(feature = "extension-module")]
mod py_module;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use studio_schema::{
    CameraPresetId, HairstylePreset, OutfitPreset, StageId, StudioThemeMode, StyleProfile, UxStage,
};

/// Commands enqueued by embedded Python scripts outside the 60+ FPS hot path.
#[derive(Clone, Debug, PartialEq)]
pub enum StudioCommand {
    SetStyleProfile(StyleProfile),
    SetTheme(StudioThemeMode),
    SelectCameraPreset(CameraPresetId),
    SelectStage(StageId),
    SelectUxStage(UxStage),
    SetHeight(f32),
    SetHeadRatio(f32),
    SetShoulderWidth(f32),
    SetWaist(f32),
    SetPose(String),
    SetElbowFlex(f32),
    SetLayerPeeler(f32),
    SetHairstyle(HairstylePreset),
    SetOutfit(OutfitPreset),
    ExportGlb(PathBuf),
    ExportVrm(PathBuf),
    RunAutomatedChecks(Option<StageId>),
}

/// Thread-safe FIFO command queue drained at the start of each frame on the Rust side.
#[derive(Clone, Default)]
pub struct CommandQueue {
    inner: Arc<Mutex<VecDeque<StudioCommand>>>,
}

impl CommandQueue {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, cmd: StudioCommand) {
        if let Ok(mut queue) = self.inner.lock() {
            queue.push_back(cmd);
        }
    }

    #[must_use]
    pub fn drain_all(&self) -> Vec<StudioCommand> {
        match self.inner.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.lock().map_or(0, |q| q.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Lightweight deterministic script dispatcher for embedded automation commands.
/// Parses newline-delimited directives and enqueues them onto `CommandQueue` outside the render loop.
pub struct EmbeddedScriptRunner;

impl EmbeddedScriptRunner {
    pub fn execute_script_lines(script: &str, queue: &CommandQueue) -> Result<usize, String> {
        let mut count = 0usize;
        for (line_idx, raw) in script.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (cmd, arg) = line.split_once('=').ok_or_else(|| {
                format!("Line {}: expected 'key=value', got '{line}'", line_idx + 1)
            })?;
            let key = cmd.trim().to_ascii_lowercase();
            let val = arg.trim();
            let parsed = match key.as_str() {
                "style" => match val.to_ascii_lowercase().as_str() {
                    "anime" => StudioCommand::SetStyleProfile(StyleProfile::Anime),
                    "real" => StudioCommand::SetStyleProfile(StyleProfile::Real),
                    _ => return Err(format!("Line {}: invalid style '{val}'", line_idx + 1)),
                },
                "height" => {
                    let v: f32 = val
                        .parse()
                        .map_err(|_| format!("Line {}: invalid float '{val}'", line_idx + 1))?;
                    StudioCommand::SetHeight(v)
                }
                "heads" => {
                    let v: f32 = val
                        .parse()
                        .map_err(|_| format!("Line {}: invalid float '{val}'", line_idx + 1))?;
                    StudioCommand::SetHeadRatio(v)
                }
                "shoulders" => {
                    let v: f32 = val
                        .parse()
                        .map_err(|_| format!("Line {}: invalid float '{val}'", line_idx + 1))?;
                    StudioCommand::SetShoulderWidth(v)
                }
                "waist" => {
                    let v: f32 = val
                        .parse()
                        .map_err(|_| format!("Line {}: invalid float '{val}'", line_idx + 1))?;
                    StudioCommand::SetWaist(v)
                }
                "elbow" => {
                    let v: f32 = val
                        .parse()
                        .map_err(|_| format!("Line {}: invalid float '{val}'", line_idx + 1))?;
                    StudioCommand::SetElbowFlex(v)
                }
                "peeler" => {
                    let v: f32 = val
                        .parse()
                        .map_err(|_| format!("Line {}: invalid float '{val}'", line_idx + 1))?;
                    StudioCommand::SetLayerPeeler(v)
                }
                "pose" => StudioCommand::SetPose(val.to_owned()),
                "stage" => match val {
                    "1" => StudioCommand::SelectUxStage(UxStage::Drafting1),
                    "2" => StudioCommand::SelectUxStage(UxStage::Skeleton2),
                    "3" => StudioCommand::SelectUxStage(UxStage::Muscles3),
                    "4" => StudioCommand::SelectUxStage(UxStage::Skin4),
                    "5" => StudioCommand::SelectUxStage(UxStage::Look5),
                    _ => return Err(format!("Line {}: invalid stage '{val}'", line_idx + 1)),
                },
                "export_glb" => StudioCommand::ExportGlb(PathBuf::from(val)),
                "export_vrm" => StudioCommand::ExportVrm(PathBuf::from(val)),
                _ => {
                    return Err(format!("Line {}: unknown directive '{key}'", line_idx + 1));
                }
            };
            queue.push(parsed);
            count += 1;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn command_queue_preserves_fifo_and_supports_threads() {
        let q = CommandQueue::new();
        q.push(StudioCommand::SelectStage(StageId::M0));
        q.push(StudioCommand::SetTheme(StudioThemeMode::Light));
        q.push(StudioCommand::SelectCameraPreset(CameraPresetId::Face));
        let drained = q.drain_all();
        assert_eq!(
            drained,
            vec![
                StudioCommand::SelectStage(StageId::M0),
                StudioCommand::SetTheme(StudioThemeMode::Light),
                StudioCommand::SelectCameraPreset(CameraPresetId::Face),
            ]
        );
        assert!(q.is_empty());

        let handles: Vec<_> = (0..4)
            .map(|_| {
                let q_clone = q.clone();
                thread::spawn(move || {
                    for _ in 0..10 {
                        q_clone.push(StudioCommand::SetStyleProfile(StyleProfile::Anime));
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(q.drain_all().len(), 40);
    }

    #[test]
    fn embedded_script_runner_enqueues_valid_commands_and_rejects_bad() {
        let q = CommandQueue::new();
        let n = EmbeddedScriptRunner::execute_script_lines(
            "# comment\nstyle=anime\nheight=1.72\nstage=4\npeeler=0.78\n",
            &q,
        )
        .unwrap();
        assert_eq!(n, 4);
        assert_eq!(q.drain_all().len(), 4);
        assert!(EmbeddedScriptRunner::execute_script_lines("unknown=1", &q).is_err());
    }
}
