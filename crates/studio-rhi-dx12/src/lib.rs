// Native DirectX 12 (`ID3D12Device` / `DXGI` / HLSL SM 5.1) COM bindings require unsafe FFI.
// All unsafe is strictly encapsulated behind safe RAII wrappers inside this crate.
#![allow(unsafe_code)]

pub mod descriptor;
pub mod device;
pub mod probes;
pub mod renderer;
pub mod resources;
pub mod shader;

pub use probes::{
    probe_headless_compute, run_headless_gpu_picking, run_muscle_and_xpbd_compute,
    run_skin_fascia_compute, validate_all_hlsl_shaders, HeadlessComputeProbe,
    ShaderValidationSummary,
};
pub use renderer::{
    compile_studio_shaders, CompiledStudioShaders, Dx12SurfaceSession, ReloadableShader,
    StudioFrameParams, StudioInitProgress, StudioPipelineSources, StudioProceduralTextures,
    STUDIO_INIT_TOTAL_STEPS,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Dx12Error {
    #[error("DX12 Win32/COM error ({ctx}): {source}")]
    Com {
        ctx: &'static str,
        source: windows::core::Error,
    },
    #[error("no hardware DirectX 12 adapter found")]
    NoAdapter,
    #[error("window handle is not a valid Win32 HWND")]
    InvalidWindowHandle,
    #[error("HLSL compilation failed ({label}): {message}")]
    ShaderCompile { label: String, message: String },
    #[error("compute verification mismatch at index {index}: expected {expected}, got {actual}")]
    ComputeMismatch {
        index: usize,
        expected: u32,
        actual: u32,
    },
    #[error("DX12 operation failed: {0}")]
    Other(String),
}
