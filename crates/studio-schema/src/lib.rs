pub mod ipc;
pub mod lore;
pub mod overrides;
pub mod studio;
pub mod testbench;

use thiserror::Error;

pub use ipc::{AppToTestbenchMessage, TestbenchToAppMessage};
pub use overrides::{
    AnatomyOverride, GridOverride, RenderOverride, RigOverride, StageIsolationMode,
    StudioOverrideBundle,
};
pub use studio::{
    contrast_ratio_hex, hex_to_linear_rgba, hex_to_srgb_rgb, pick_accent_ink_hex,
    relative_luminance_hex, AaMode, AccentConfig, AccentPreset, AppScreen, AspectMode,
    BackgroundSource, BustPreset, CameraPresetId, CharacterGender, DraftingSliceLevel,
    FaceAnatomyParams, FaceArchetypePreset, FaceDetailParams, FacialExpressionPreset,
    FrecklePattern, HairstylePreset, LimbState, MeshDetailLevel, MolePreset, OutfitPreset,
    PhysicsMotionMode, QualityPipelineProfile, QualityPreset, QualitySettings, SettingsTab,
    StudioThemeMode, StudioThemePalette, StyleProfile, UiLanguage, UxStage, ViewStageMode,
    ViewportBackgroundConfig, WorkspaceLayerTab,
};
pub use testbench::{
    AutomatedCheckSpec, BlenderMcpGuide, BlenderMcpRole, CheckExecutionStatus, CheckResultSummary,
    RequirementCategory, RequirementSignoff, RequirementSpec, StageGateSummary, StageId,
    StageImplStatus, StageSignoffReport, StageSpec, TestbenchManifest, UserVerdict,
    VerificationMethod,
};

#[derive(Debug, Error)]
pub enum SchemaError {
    #[error("invalid hex color '{0}': expected #RRGGBB")]
    InvalidHexColor(String),
    #[error("manifest must define all 8 stages M0..M7; missing: {0:?}")]
    MissingStages(Vec<String>),
    #[error("duplicate stage id '{0}'")]
    DuplicateStageId(String),
    #[error("duplicate requirement id '{0}'")]
    DuplicateRequirementId(String),
    #[error("duplicate automated check id '{0}'")]
    DuplicateCheckId(String),
    #[error("stage '{stage}' has empty required field '{field}'")]
    EmptyField { stage: String, field: String },
    #[error("stage '{stage}' depends on unknown stage '{dependency}'")]
    UnknownDependency { stage: String, dependency: String },
    #[error("stage dependency cycle detected involving '{0}'")]
    StageCycle(String),
    #[error("unknown stage id '{0}': expected one of M0..M7")]
    UnknownStageId(String),
}
