use std::collections::BTreeMap;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytemuck::{cast_slice, Pod, Zeroable};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use studio_math::{
    camera, GpuCameraUniform, GpuFaceDetailUniform, GpuGridUniform, GpuMaterialUniform,
    GpuPostUniform, GpuVertex, Mat4, Vec3, Vec4, MAT_FLAG_REDUCED_MOTION, MAT_FLAG_TRIAD_MODE,
};
use studio_rhi::{
    AdapterInfoSummary, DiegeticPanelQuad, IndexRange, OverlayDrawBatch, OverlayTextureUpdate,
    OverlayVertex, SceneLayerRanges,
};
use tracing::warn;
use windows::core::{Interface, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

use crate::descriptor::DescriptorHeap;
use crate::device::{com_err, record_barriers, transition_barrier, Dx12Device, FRAME_COUNT};
use crate::resources::{
    align_up_256, create_committed_buffer, create_texture_2d_msaa, query_msaa_sample_count,
    upload_cubemap_rgba16f_on_cmd, upload_painted_atlas_on_cmd, upload_rgba8_mipmapped_on_cmd,
    upload_rgba8_texture_on_cmd, upload_two_buffers_sync, upload_volume_r8_on_cmd, UploadArena,
};
use crate::shader::compile_hlsl;
use crate::Dx12Error;

const DEFAULT_SHADOW_RES: u32 = 2048;
const BLOOM_MAX_DOWNS: usize = 6;
const BLOOM_MAX_UPS: usize = 5;

const RTV_HEAP_CAPACITY: u32 = 64;
const DSV_HEAP_CAPACITY: u32 = 8;
const SRV_HEAP_CAPACITY: u32 = 1024;

// Fixed SRV descriptor slots (0..47); dynamic UI textures start at 48.
const SRV_WHITE: u32 = 0;
const SRV_BLACK: u32 = 1;
const SRV_BG: u32 = 2;
const SRV_SHADOW: u32 = 3;
const SRV_ENV_DARK: u32 = 4;
const SRV_ENV_LIGHT: u32 = 5;
const SRV_NORM_SKIN: u32 = 6;
const SRV_NORM_MUSCLE: u32 = 7;
const SRV_NORM_FABRIC: u32 = 8;
const SRV_NOISE_3D: u32 = 9;
const SRV_HDR: u32 = 10;
const SRV_DEPTH: u32 = 11;
const SRV_GBUF_NORMAL: u32 = 12;
const SRV_GBUF_ALBEDO: u32 = 13;
const SRV_GTAO_RAW: u32 = 14;
const SRV_GTAO_BLUR: u32 = 15;
const SRV_SSR: u32 = 16;
const SRV_COMPOSE: u32 = 17;
const SRV_OIDN_A: u32 = 18;
const SRV_OIDN_B: u32 = 19;
const SRV_TAA_HIST_0: u32 = 20;
const SRV_TAA_HIST_1: u32 = 21;
const SRV_TAA_DEPTH_0: u32 = 22;
const SRV_TAA_DEPTH_1: u32 = 23;
const SRV_COC: u32 = 24;
const SRV_DOF: u32 = 25;
const SRV_BLOOM_DOWN_0: u32 = 26; // 26..32
const SRV_BLOOM_UP_0: u32 = 32; // 32..37
const SRV_STREAK_TMP: u32 = 37;
const SRV_STREAK_OUT: u32 = 38;
const SRV_LDR_TMP: u32 = 39;
const SRV_SMAA_EDGE: u32 = 40;
const SRV_SMAA_WEIGHT: u32 = 41;
const SRV_DEPTH_MS: u32 = 42;
const SRV_UI_RESOLVED: u32 = 43;
/// Two slots, so a repaint never rewrites a descriptor used by a frame in flight.
const SRV_PAINT: [u32; FRAME_COUNT] = [44, 45];
const SRV_DYNAMIC_BASE: u32 = 48;

// Fixed RTV descriptor slots
const RTV_BACK_0: u32 = 0; // 0, 1
const RTV_HDR: u32 = 2;
const RTV_GBUF_NORMAL: u32 = 3;
const RTV_GBUF_ALBEDO: u32 = 4;
const RTV_GTAO_RAW: u32 = 5;
const RTV_GTAO_BLUR: u32 = 6;
const RTV_SSR: u32 = 7;
const RTV_COMPOSE: u32 = 8;
const RTV_OIDN_A: u32 = 9;
const RTV_OIDN_B: u32 = 10;
const RTV_TAA_HIST_0: u32 = 11;
const RTV_TAA_HIST_1: u32 = 12;
const RTV_TAA_DEPTH_0: u32 = 13;
const RTV_TAA_DEPTH_1: u32 = 14;
const RTV_COC: u32 = 15;
const RTV_DOF: u32 = 16;
const RTV_BLOOM_DOWN_0: u32 = 17; // 17..23
const RTV_BLOOM_UP_0: u32 = 23; // 23..28
const RTV_STREAK_TMP: u32 = 28;
const RTV_STREAK_OUT: u32 = 29;
const RTV_LDR_TMP: u32 = 30;
const RTV_SMAA_EDGE: u32 = 31;
const RTV_SMAA_WEIGHT: u32 = 32;
const RTV_PICK: u32 = 33;
const RTV_HDR_MS: u32 = 34;
const RTV_GBUF_NORMAL_MS: u32 = 35;
const RTV_GBUF_ALBEDO_MS: u32 = 36;
const RTV_UI_MS: u32 = 37;

// Fixed DSV descriptor slots
const DSV_SHADOW: u32 = 0;
const DSV_SCENE: u32 = 1;
const DSV_UI_DEPTH: u32 = 2;
const DSV_SCENE_MS: u32 = 3;
const DSV_UI_MS: u32 = 4;

const GBUF_RTV_FORMATS: [DXGI_FORMAT; 3] = [
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R8G8B8A8_UNORM,
];
const TAA_RTV_FORMATS: [DXGI_FORMAT; 2] =
    [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16_FLOAT];
const HDR_FMT: [DXGI_FORMAT; 1] = [DXGI_FORMAT_R16G16B16A16_FLOAT];
const UNORM_FMT: [DXGI_FORMAT; 1] = [DXGI_FORMAT_R8G8B8A8_UNORM];
const R8_FMT: [DXGI_FORMAT; 1] = [DXGI_FORMAT_R8_UNORM];
const RG8_FMT: [DXGI_FORMAT; 1] = [DXGI_FORMAT_R8G8_UNORM];
const R32U_FMT: [DXGI_FORMAT; 1] = [DXGI_FORMAT_R32_UINT];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadowCb {
    shadow_view_proj: [[f32; 4]; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewExtraCb {
    view_mat: [[f32; 4]; 4],
    detail_params: [f32; 4], // x=normal_maps_on, y=skin_smoothness, z=is_light_theme, w=unused
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PanelCb {
    model: [[f32; 4]; 4],
    tint: [f32; 4],
    ui_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GtaoCb {
    inv_proj: [[f32; 4]; 4],
    px_scale_radius_frame: [f32; 4],
    slices_steps_str_near: [f32; 4],
    far_strength_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SsrComposeCb {
    proj: [[f32; 4]; 4],
    inv_proj: [[f32; 4]; 4],
    light_dir_view_frame: [f32; 4],
    near_far_ao_contact: [f32; 4],
    steps_params: [f32; 4],
    strengths_params: [f32; 4],
    accent_color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OidnCb {
    px_step_str_near: [f32; 4],
    near_far_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TaaCb {
    inv_unjittered_vp: [[f32; 4]; 4],
    prev_vp: [[f32; 4]; 4],
    px_jitter: [f32; 4],
    reset_alpha_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DofCb {
    px_focus_aperture: [f32; 4],
    near_far_rad_frm: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BloomCb {
    px_param0: [f32; 4],
    param1: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct AaCb {
    px_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DustCb {
    shadow_view_proj: [[f32; 4]; 4],
    color_opacity: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FinalGradeCb {
    px_flags: [f32; 4],
    bloom_params: [f32; 4],
    grade_params: [f32; 4],
    tone_flags: [f32; 4],
    sat_con_pad: [f32; 4],
    lift: [f32; 4],
    gain: [f32; 4],
    sh_tint: [f32; 4],
    hi_tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OverlayCb {
    screen_size: [f32; 4],
}

/// CPU-synthesized procedural textures passed into `Dx12SurfaceSession::new_studio`.
pub struct StudioProceduralTextures<'a> {
    pub normal_size: u32,
    pub skin_normal_rgba8: &'a [u8],
    pub muscle_normal_rgba8: &'a [u8],
    pub fabric_normal_rgba8: &'a [u8],
    pub env_dark_mips: &'a [(u32, &'a [Vec<[f32; 4]>; 6])],
    pub env_light_mips: &'a [(u32, &'a [Vec<[f32; 4]>; 6])],
    pub noise_3d_size: u32,
    pub noise_3d_r8: &'a [u8],
}

/// Embedded HLSL SM 5.1 sources passed when initializing the full studio DX12 session.
#[derive(Clone, Copy, Debug)]
pub struct StudioPipelineSources<'a> {
    pub shadow_depth: &'a str,
    pub grid: &'a str,
    pub pencil: &'a str,
    pub character_pbr_npr: &'a str,
    pub outline_npr: &'a str,
    pub diegetic_ui_3d: &'a str,
    pub ssao: &'a str,
    pub ssr_compose: &'a str,
    pub oidn_denoise: &'a str,
    pub taa: &'a str,
    pub dof: &'a str,
    pub bloom_streak: &'a str,
    pub aa_post: &'a str,
    pub studio_dust: &'a str,
    pub picking: &'a str,
    pub post_process: &'a str,
    pub overlay_2d: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReloadableShader {
    Grid,
    Character,
    Outline,
    Diegetic,
    PostProcess,
}

pub struct StudioFrameParams<'a> {
    pub camera: &'a GpuCameraUniform,
    pub unjittered_camera: &'a GpuCameraUniform,
    pub view_matrix: [[f32; 4]; 4],
    pub proj_matrix: [[f32; 4]; 4],
    pub inv_proj_matrix: [[f32; 4]; 4],
    pub proj_scale: f32,
    pub near_z: f32,
    pub far_z: f32,
    pub focus_distance: f32,
    pub jitter_px: [f32; 2],
    pub reset_temporal: bool,
    pub grid: &'a GpuGridUniform,
    pub material: &'a GpuMaterialUniform,
    pub face_detail: &'a GpuFaceDetailUniform,
    pub post: &'a GpuPostUniform,
    pub ortho_views: Option<&'a [GpuCameraUniform; 4]>,
    pub shadow_enabled: bool,
    pub shadow_resolution: u32,
    pub render_scale: f32,
    pub gtao_scale: f32,
    pub gtao_slices: u32,
    pub gtao_steps: u32,
    pub ssao_strength: f32,
    pub contact_steps: u32,
    pub contact_strength: f32,
    pub ssr_steps: u32,
    pub ssr_binary_steps: u32,
    pub ssr_max_roughness: f32,
    pub ssr_strength: f32,
    pub bloom_levels: u32,
    pub bloom_strength: f32,
    pub bloom_warm_core: f32,
    pub streak_taps: u32,
    pub streak_strength: f32,
    pub oidn_passes: u32,
    pub oidn_strength: f32,
    pub dof_enabled: bool,
    pub dof_aperture: f32,
    pub dof_max_radius: f32,
    pub catmull_rom_final: bool,
    pub split_tone: bool,
    pub auto_exposure: bool,
    pub vignette: f32,
    pub ca_strength: f32,
    pub normal_maps_enabled: bool,
    pub skin_smoothness: f32,
    pub dust_count: u32,
    pub rim_haze_strength: f32,
    pub is_light_theme: bool,
    pub stage_half_extent_m: f32,
    pub pick_query_uv: Option<[f32; 2]>,
    pub diegetic_solid_vertices: &'a [GpuVertex],
    pub diegetic_solid_indices: &'a [u32],
    pub diegetic_panels: &'a [DiegeticPanelQuad],
    pub overlay: Option<&'a OverlayDrawBatch>,
}

struct GpuDynamicVb {
    res: ID3D12Resource,
    ptr: *mut u8,
    cap_bytes: usize,
}

impl Drop for GpuDynamicVb {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                self.res.Unmap(0, None);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

struct GpuMeshBuffers {
    vb: ID3D12Resource,
    ib: ID3D12Resource,
    vbv: D3D12_VERTEX_BUFFER_VIEW,
    ibv: D3D12_INDEX_BUFFER_VIEW,
    vertex_count: u32,
    index_count: u32,
    ranges: Option<SceneLayerRanges>,
    generation: u64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct ShadowCacheKey {
    mesh_gen: u64,
    light_dir_bits: [u32; 3],
    stage_half_bits: u32,
    shadow_res: u32,
    shadow_mask: u8,
    shadow_enabled: bool,
}

const LAYER_BIT_SKEL: u8 = 1 << 0;
const LAYER_BIT_MUSC: u8 = 1 << 1;
const LAYER_BIT_SKIN_OUT: u8 = 1 << 2;
const LAYER_BIT_SKIN_DET: u8 = 1 << 3;
const LAYER_BIT_HAIR_CLOTH: u8 = 1 << 4;

const INNER: u8 = LAYER_BIT_SKEL | LAYER_BIT_MUSC;
const LOOK: u8 = LAYER_BIT_SKIN_OUT | LAYER_BIT_SKIN_DET | LAYER_BIT_HAIR_CLOTH;

/// Same projection, geometry and pose on either side. A scissor per side keeps
/// early depth rejection and also clips the inverted hull and ID pass.
#[derive(Clone, Copy, Debug)]
struct LayerView {
    left: u8,
    right: u8,
    division: f32,
}

impl LayerView {
    fn new(peeler: f32, triad: bool, compare: bool, split: f32) -> Self {
        let (left, right) = if triad {
            (INNER | LOOK, 0)
        } else if peeler < 0.25 {
            (LAYER_BIT_SKEL, LOOK)
        } else if peeler < 0.65 {
            (LAYER_BIT_SKEL, INNER)
        } else {
            (INNER, LOOK)
        };
        if triad || compare {
            Self {
                left,
                right,
                division: split.clamp(0.0, 1.0),
            }
        } else {
            Self {
                left: if peeler < 0.25 { LAYER_BIT_SKEL } else { right },
                right: 0,
                division: 1.0,
            }
        }
    }

    fn slices(self, full: RECT) -> [(RECT, u8); 2] {
        let cut = full.left + ((full.right - full.left) as f32 * self.division).round() as i32;
        [
            (RECT { right: cut, ..full }, self.left),
            (RECT { left: cut, ..full }, self.right),
        ]
    }

    fn draw(self, cmd: &ID3D12GraphicsCommandList, mesh: &GpuMeshBuffers, full: RECT, mask: u8) {
        if self.right == 0 || mesh.ranges.is_none() {
            draw_scene_ranges(cmd, mesh, self.left & mask);
            return;
        }
        for (rect, layers) in self.slices(full) {
            if rect.left < rect.right && layers & mask != 0 {
                unsafe { cmd.RSSetScissorRects(&[rect]) };
                draw_scene_ranges(cmd, mesh, layers & mask);
            }
        }
        unsafe { cmd.RSSetScissorRects(&[full]) };
    }
}

fn draw_scene_ranges(cmd: &ID3D12GraphicsCommandList, mesh: &GpuMeshBuffers, mask: u8) {
    if mask == 0 {
        return;
    }
    let Some(r) = mesh.ranges else {
        unsafe { cmd.DrawIndexedInstanced(mesh.index_count, 1, 0, 0, 0) };
        return;
    };
    let buckets: [(u8, IndexRange); 5] = [
        (LAYER_BIT_SKEL, r.skeleton),
        (LAYER_BIT_MUSC, r.muscles),
        (LAYER_BIT_SKIN_OUT, r.skin_outlined),
        (LAYER_BIT_SKIN_DET, r.skin_detail),
        (LAYER_BIT_HAIR_CLOTH, r.hair_outfit),
    ];
    let mut cur_start: Option<u32> = None;
    let mut cur_count: u32 = 0;
    for (bit, rng) in buckets {
        if (mask & bit) == 0 || rng.count == 0 {
            continue;
        }
        match cur_start {
            Some(s) if s + cur_count == rng.start => {
                cur_count += rng.count;
            }
            Some(s) => {
                unsafe { cmd.DrawIndexedInstanced(cur_count, 1, s, 0, 0) };
                cur_start = Some(rng.start);
                cur_count = rng.count;
            }
            None => {
                cur_start = Some(rng.start);
                cur_count = rng.count;
            }
        }
    }
    if let (Some(s), true) = (cur_start, cur_count > 0) {
        unsafe { cmd.DrawIndexedInstanced(cur_count, 1, s, 0, 0) };
    }
}

struct SceneMsaaTargets {
    hdr: ID3D12Resource,
    gbuf_normal: ID3D12Resource,
    gbuf_albedo: ID3D12Resource,
    depth: ID3D12Resource,
}

struct UiMsaaTargets {
    color: ID3D12Resource,
    resolved: ID3D12Resource,
    _depth: ID3D12Resource,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct TargetKey {
    rw: u32,
    rh: u32,
    ao_w: u32,
    ao_h: u32,
    shadow_res: u32,
    msaa_samples: u32,
}

struct RenderTargets {
    key: TargetKey,
    shadow_tex: ID3D12Resource,
    hdr_tex: ID3D12Resource,
    gbuf_normal_tex: ID3D12Resource,
    gbuf_albedo_tex: ID3D12Resource,
    depth_tex: ID3D12Resource,
    msaa: Option<SceneMsaaTargets>,
    gtao_raw_tex: ID3D12Resource,
    gtao_blur_tex: ID3D12Resource,
    ssr_tex: ID3D12Resource,
    compose_tex: ID3D12Resource,
    oidn_a_tex: ID3D12Resource,
    oidn_b_tex: ID3D12Resource,
    taa_hist: [ID3D12Resource; 2],
    taa_depth: [ID3D12Resource; 2],
    coc_tex: ID3D12Resource,
    dof_tex: ID3D12Resource,
    bloom_down: Vec<(ID3D12Resource, u32, u32)>,
    bloom_up: Vec<(ID3D12Resource, u32, u32)>,
    streak_tmp: ID3D12Resource,
    streak_out: ID3D12Resource,
    streak_w: u32,
    streak_h: u32,
    pick_tex: ID3D12Resource,
}

struct OutputTargets {
    ldr_tmp: ID3D12Resource,
    smaa_edge: ID3D12Resource,
    smaa_weight: ID3D12Resource,
    ui_depth_tex: ID3D12Resource,
    ui_msaa: Option<UiMsaaTargets>,
}

struct StudioPipelines {
    msaa_samples: u32,
    shadow_rs: ID3D12RootSignature,
    shadow_pso: ID3D12PipelineState,
    grid_rs: ID3D12RootSignature,
    grid_pso: ID3D12PipelineState,
    grid_msaa_pso: Option<ID3D12PipelineState>,
    char_rs: ID3D12RootSignature,
    char_pso: ID3D12PipelineState,
    char_msaa_pso: Option<ID3D12PipelineState>,
    outline_rs: ID3D12RootSignature,
    outline_pso: ID3D12PipelineState,
    outline_msaa_pso: Option<ID3D12PipelineState>,
    diegetic_rs: ID3D12RootSignature,
    diegetic_solid_pso: ID3D12PipelineState,
    diegetic_screen_pso: ID3D12PipelineState,
    diegetic_solid_msaa_pso: Option<ID3D12PipelineState>,
    diegetic_screen_msaa_pso: Option<ID3D12PipelineState>,
    gtao_rs: ID3D12RootSignature,
    gtao_pso: ID3D12PipelineState,
    aobl_pso: ID3D12PipelineState,
    ssr_compose_rs: ID3D12RootSignature,
    ssr_pso: ID3D12PipelineState,
    compose_pso: ID3D12PipelineState,
    oidn_rs: ID3D12RootSignature,
    oidn_pso: ID3D12PipelineState,
    taa_rs: ID3D12RootSignature,
    taa_pso: ID3D12PipelineState,
    dof_rs: ID3D12RootSignature,
    coc_pso: ID3D12PipelineState,
    dof_pso: ID3D12PipelineState,
    bloom_rs: ID3D12RootSignature,
    bloom_down_pso: ID3D12PipelineState,
    bloom_up_pso: ID3D12PipelineState,
    bloom_streak_pso: ID3D12PipelineState,
    post_rs: ID3D12RootSignature,
    post_pso: ID3D12PipelineState,
    aa_rs: ID3D12RootSignature,
    fxaa_pso: ID3D12PipelineState,
    smaa_edge_pso: ID3D12PipelineState,
    smaa_weight_pso: ID3D12PipelineState,
    smaa_blend_pso: ID3D12PipelineState,
    ui_composite_pso: ID3D12PipelineState,
    depth_copy_rs: ID3D12RootSignature,
    depth_copy_pso: ID3D12PipelineState,
    depth_copy_msaa_pso: Option<ID3D12PipelineState>,
    depth_resolve_msaa_rs: ID3D12RootSignature,
    depth_resolve_msaa_pso: Option<ID3D12PipelineState>,
    dust_rs: ID3D12RootSignature,
    dust_pso: ID3D12PipelineState,
    pick_rs: ID3D12RootSignature,
    pick_pso: ID3D12PipelineState,
    pencil_rs: ID3D12RootSignature,
    pencil_pso: ID3D12PipelineState,
    _screen_quad_vb: ID3D12Resource,
    _screen_quad_ib: ID3D12Resource,
    screen_quad_vbv: D3D12_VERTEX_BUFFER_VIEW,
    screen_quad_ibv: D3D12_INDEX_BUFFER_VIEW,
    _env_dark: ID3D12Resource,
    _env_light: ID3D12Resource,
    _norm_skin: ID3D12Resource,
    _norm_muscle: ID3D12Resource,
    _norm_fabric: ID3D12Resource,
    _noise_3d: ID3D12Resource,
    targets: RenderTargets,
    out_targets: OutputTargets,
    pick_readback: ID3D12Resource,
    scene_mesh: Option<GpuMeshBuffers>,
    dynamic_vbs: [Option<GpuDynamicVb>; FRAME_COUNT],
    mesh_generation: u64,
    last_shadow_key: Option<ShadowCacheKey>,
    taa_parity: usize,
    taa_valid: bool,
    prev_vp: [[f32; 4]; 4],
    frame_counter: u32,
    sources: OwnedShaderSources,
    last_reload_error: Option<String>,
}

struct OwnedShaderSources {
    grid: String,
    character: String,
    outline: String,
    diegetic: String,
    post: String,
}

struct TexEntry {
    slot: u32,
    _resource: ID3D12Resource,
}

/// Number of incremental GPU initialization steps performed by [`Dx12SurfaceSession::step_studio_init`].
pub const STUDIO_INIT_TOTAL_STEPS: usize = 4;

/// Progress returned by [`Dx12SurfaceSession::step_studio_init`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StudioInitProgress {
    InProgress {
        completed_steps: usize,
        total_steps: usize,
    },
    Ready,
}

/// Pre-compiled HLSL SM 5.1 bytecodes produced on background threads by [`compile_studio_shaders`].
pub struct CompiledStudioShaders {
    bytecodes: BTreeMap<&'static str, Vec<u8>>,
    reloadable: OwnedShaderSources,
}

struct StudioInitBuilder {
    step: usize,
    compiled: CompiledStudioShaders,
    msaa_samples: u32,
    // Step 0 -> 1 (groups 1..=5)
    shadow_rs: Option<ID3D12RootSignature>,
    shadow_pso: Option<ID3D12PipelineState>,
    grid_rs: Option<ID3D12RootSignature>,
    grid_pso: Option<ID3D12PipelineState>,
    grid_msaa_pso: Option<ID3D12PipelineState>,
    char_rs: Option<ID3D12RootSignature>,
    char_pso: Option<ID3D12PipelineState>,
    char_msaa_pso: Option<ID3D12PipelineState>,
    outline_rs: Option<ID3D12RootSignature>,
    outline_pso: Option<ID3D12PipelineState>,
    outline_msaa_pso: Option<ID3D12PipelineState>,
    diegetic_rs: Option<ID3D12RootSignature>,
    diegetic_solid_pso: Option<ID3D12PipelineState>,
    diegetic_screen_pso: Option<ID3D12PipelineState>,
    diegetic_solid_msaa_pso: Option<ID3D12PipelineState>,
    diegetic_screen_msaa_pso: Option<ID3D12PipelineState>,
    // Step 1 -> 2 (groups 6..=11)
    gtao_rs: Option<ID3D12RootSignature>,
    gtao_pso: Option<ID3D12PipelineState>,
    aobl_pso: Option<ID3D12PipelineState>,
    ssr_compose_rs: Option<ID3D12RootSignature>,
    ssr_pso: Option<ID3D12PipelineState>,
    compose_pso: Option<ID3D12PipelineState>,
    oidn_rs: Option<ID3D12RootSignature>,
    oidn_pso: Option<ID3D12PipelineState>,
    taa_rs: Option<ID3D12RootSignature>,
    taa_pso: Option<ID3D12PipelineState>,
    dof_rs: Option<ID3D12RootSignature>,
    coc_pso: Option<ID3D12PipelineState>,
    dof_pso: Option<ID3D12PipelineState>,
    bloom_rs: Option<ID3D12RootSignature>,
    bloom_down_pso: Option<ID3D12PipelineState>,
    bloom_up_pso: Option<ID3D12PipelineState>,
    bloom_streak_pso: Option<ID3D12PipelineState>,
    // Step 2 -> 3 (groups 12..=16)
    post_rs: Option<ID3D12RootSignature>,
    post_pso: Option<ID3D12PipelineState>,
    aa_rs: Option<ID3D12RootSignature>,
    fxaa_pso: Option<ID3D12PipelineState>,
    smaa_edge_pso: Option<ID3D12PipelineState>,
    smaa_weight_pso: Option<ID3D12PipelineState>,
    smaa_blend_pso: Option<ID3D12PipelineState>,
    ui_composite_pso: Option<ID3D12PipelineState>,
    depth_copy_rs: Option<ID3D12RootSignature>,
    depth_copy_pso: Option<ID3D12PipelineState>,
    depth_copy_msaa_pso: Option<ID3D12PipelineState>,
    depth_resolve_msaa_rs: Option<ID3D12RootSignature>,
    depth_resolve_msaa_pso: Option<ID3D12PipelineState>,
    dust_rs: Option<ID3D12RootSignature>,
    dust_pso: Option<ID3D12PipelineState>,
    pick_rs: Option<ID3D12RootSignature>,
    pick_pso: Option<ID3D12PipelineState>,
    pencil_rs: Option<ID3D12RootSignature>,
    pencil_pso: Option<ID3D12PipelineState>,
}

impl StudioInitBuilder {
    fn new(compiled: CompiledStudioShaders) -> Self {
        Self {
            step: 0,
            compiled,
            msaa_samples: 1,
            shadow_rs: None,
            shadow_pso: None,
            grid_rs: None,
            grid_pso: None,
            grid_msaa_pso: None,
            char_rs: None,
            char_pso: None,
            char_msaa_pso: None,
            outline_rs: None,
            outline_pso: None,
            outline_msaa_pso: None,
            diegetic_rs: None,
            diegetic_solid_pso: None,
            diegetic_screen_pso: None,
            diegetic_solid_msaa_pso: None,
            diegetic_screen_msaa_pso: None,
            gtao_rs: None,
            gtao_pso: None,
            aobl_pso: None,
            ssr_compose_rs: None,
            ssr_pso: None,
            compose_pso: None,
            oidn_rs: None,
            oidn_pso: None,
            taa_rs: None,
            taa_pso: None,
            dof_rs: None,
            coc_pso: None,
            dof_pso: None,
            bloom_rs: None,
            bloom_down_pso: None,
            bloom_up_pso: None,
            bloom_streak_pso: None,
            post_rs: None,
            post_pso: None,
            aa_rs: None,
            fxaa_pso: None,
            smaa_edge_pso: None,
            smaa_weight_pso: None,
            smaa_blend_pso: None,
            ui_composite_pso: None,
            depth_copy_rs: None,
            depth_copy_pso: None,
            depth_copy_msaa_pso: None,
            depth_resolve_msaa_rs: None,
            depth_resolve_msaa_pso: None,
            dust_rs: None,
            dust_pso: None,
            pick_rs: None,
            pick_pso: None,
            pencil_rs: None,
            pencil_pso: None,
        }
    }

    fn bc(&self, key: &'static str) -> &[u8] {
        self.compiled
            .bytecodes
            .get(key)
            .map(Vec::as_slice)
            .expect("compiled shader present")
    }
}

/// Compiles all 42 runtime HLSL SM 5.1 stages in parallel, reporting progress after each stage.
pub fn compile_studio_shaders(
    sources: StudioPipelineSources<'_>,
    on_stage_compiled: impl Fn(usize, usize, &'static str) + Send + Sync,
) -> Result<CompiledStudioShaders, Dx12Error> {
    let all_specs: [(&'static str, &str, &str, &str); 42] = [
        ("shadow_vs", sources.shadow_depth, "vs_main", "vs_5_1"),
        ("grid_vs", sources.grid, "vs_main", "vs_5_1"),
        ("grid_ps", sources.grid, "ps_main", "ps_5_1"),
        ("char_vs", sources.character_pbr_npr, "vs_main", "vs_5_1"),
        ("char_ps", sources.character_pbr_npr, "ps_main", "ps_5_1"),
        ("outline_vs", sources.outline_npr, "vs_main", "vs_5_1"),
        ("outline_ps", sources.outline_npr, "ps_main", "ps_5_1"),
        ("diegetic_vs", sources.diegetic_ui_3d, "vs_main", "vs_5_1"),
        ("diegetic_ps", sources.diegetic_ui_3d, "ps_main", "ps_5_1"),
        ("gtao_vs", sources.ssao, "vs_main", "vs_5_1"),
        ("gtao_ps", sources.ssao, "ps_main", "ps_5_1"),
        ("aobl_ps", sources.ssao, "ps_bilateral", "ps_5_1"),
        ("ssr_vs", sources.ssr_compose, "vs_main", "vs_5_1"),
        ("ssr_ps", sources.ssr_compose, "ps_ssr", "ps_5_1"),
        ("compose_ps", sources.ssr_compose, "ps_compose", "ps_5_1"),
        ("oidn_vs", sources.oidn_denoise, "vs_main", "vs_5_1"),
        ("oidn_ps", sources.oidn_denoise, "ps_main", "ps_5_1"),
        ("taa_vs", sources.taa, "vs_main", "vs_5_1"),
        ("taa_ps", sources.taa, "ps_main", "ps_5_1"),
        ("dof_vs", sources.dof, "vs_main", "vs_5_1"),
        ("coc_ps", sources.dof, "ps_coc", "ps_5_1"),
        ("dof_ps", sources.dof, "ps_dof", "ps_5_1"),
        ("bloom_vs", sources.bloom_streak, "vs_main", "vs_5_1"),
        ("bloom_down_ps", sources.bloom_streak, "ps_down", "ps_5_1"),
        ("bloom_up_ps", sources.bloom_streak, "ps_up", "ps_5_1"),
        (
            "bloom_streak_ps",
            sources.bloom_streak,
            "ps_streak",
            "ps_5_1",
        ),
        ("post_vs", sources.post_process, "vs_main", "vs_5_1"),
        ("post_ps", sources.post_process, "ps_main", "ps_5_1"),
        ("aa_vs", sources.aa_post, "vs_main", "vs_5_1"),
        ("fxaa_ps", sources.aa_post, "ps_fxaa", "ps_5_1"),
        ("smaa_edge_ps", sources.aa_post, "ps_smaa_edge", "ps_5_1"),
        (
            "smaa_weight_ps",
            sources.aa_post,
            "ps_smaa_weight",
            "ps_5_1",
        ),
        ("smaa_blend_ps", sources.aa_post, "ps_smaa_blend", "ps_5_1"),
        ("depth_copy_ps", sources.aa_post, "ps_depth_copy", "ps_5_1"),
        (
            "depth_resolve_msaa_ps",
            sources.aa_post,
            "ps_depth_resolve_msaa",
            "ps_5_1",
        ),
        (
            "ui_composite_ps",
            sources.aa_post,
            "ps_ui_composite",
            "ps_5_1",
        ),
        ("dust_vs", sources.studio_dust, "vs_main", "vs_5_1"),
        ("dust_ps", sources.studio_dust, "ps_main", "ps_5_1"),
        ("pick_vs", sources.picking, "vs_main", "vs_5_1"),
        ("pick_ps", sources.picking, "ps_main", "ps_5_1"),
        ("pencil_vs", sources.pencil, "vs_main", "vs_5_1"),
        ("pencil_ps", sources.pencil, "ps_main", "ps_5_1"),
    ];
    let total = all_specs.len();
    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZeroUsize::get)
        .saturating_sub(2)
        .clamp(2, 6);
    let chunk_sz = total.div_ceil(workers);
    let done = AtomicUsize::new(0);
    let cb = &on_stage_compiled;
    let done_ref = &done;

    type CompiledChunk = Result<Vec<(&'static str, Vec<u8>)>, Dx12Error>;
    let compiled_chunks: Vec<CompiledChunk> = std::thread::scope(|scope| {
        let handles: Vec<_> = all_specs
            .chunks(chunk_sz)
            .map(|chunk| {
                scope.spawn(move || -> CompiledChunk {
                    let mut out = Vec::with_capacity(chunk.len());
                    for &(lbl, src, entry, target) in chunk {
                        let bc = compile_hlsl(src, entry, target, lbl)?;
                        let n = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        cb(n, total, lbl);
                        out.push((lbl, bc));
                    }
                    Ok(out)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(Dx12Error::Other("HLSL compile thread panicked".to_owned()))
                })
            })
            .collect()
    });
    let mut bytecodes: BTreeMap<&'static str, Vec<u8>> = BTreeMap::new();
    for res in compiled_chunks {
        for (k, v) in res? {
            bytecodes.insert(k, v);
        }
    }
    Ok(CompiledStudioShaders {
        bytecodes,
        reloadable: OwnedShaderSources {
            grid: sources.grid.to_owned(),
            character: sources.character_pbr_npr.to_owned(),
            outline: sources.outline_npr.to_owned(),
            diegetic: sources.diegetic_ui_3d.to_owned(),
            post: sources.post_process.to_owned(),
        },
    })
}

/// Complete native DirectX 12 (`ID3D12Device` / `DXGI` / HLSL SM 5.1) windowed renderer.
pub struct Dx12SurfaceSession {
    dev: Dx12Device,
    swapchain: IDXGISwapChain3,
    backbuffers: [ID3D12Resource; FRAME_COUNT],
    cmd_allocs: [ID3D12CommandAllocator; FRAME_COUNT],
    cmd_list: ID3D12GraphicsCommandList,
    frame_fences: [u64; FRAME_COUNT],
    upload_arenas: [UploadArena; FRAME_COUNT],
    deferred_releases: [Vec<ID3D12Resource>; FRAME_COUNT],
    rtv_heap: DescriptorHeap,
    dsv_heap: DescriptorHeap,
    srv_heap: DescriptorHeap,
    overlay_rs: ID3D12RootSignature,
    overlay_pso: ID3D12PipelineState,
    _white_tex: ID3D12Resource,
    _black_tex: ID3D12Resource,
    bg_tex: ID3D12Resource,
    pending_bg_upload: Option<(u32, u32, Vec<u8>)>,
    paint_tex: Option<ID3D12Resource>,
    paint_slot: u32,
    pending_paint: Option<(u32, std::sync::Arc<[u8]>)>,
    pending_tex_uploads: Vec<OverlayTextureUpdate>,
    pending_tex_frees: Vec<u64>,
    tex_map: BTreeMap<u64, TexEntry>,
    free_srv_slots: Vec<u32>,
    capture_readback: Option<(ID3D12Resource, usize, u32, u32)>,
    pending_studio_init: Option<Box<StudioInitBuilder>>,
    studio: Option<StudioPipelines>,
    pub width: u32,
    pub height: u32,
    pub adapter_info: AdapterInfoSummary,
}

fn extract_hwnd(wh: &impl HasWindowHandle) -> Result<HWND, Dx12Error> {
    let handle = wh
        .window_handle()
        .map_err(|_| Dx12Error::InvalidWindowHandle)?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Ok(HWND(h.hwnd.get() as *mut std::ffi::c_void)),
        _ => Err(Dx12Error::InvalidWindowHandle),
    }
}

fn root_cbv(reg: u32, vis: D3D12_SHADER_VISIBILITY) -> D3D12_ROOT_PARAMETER {
    D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR {
                ShaderRegister: reg,
                RegisterSpace: 0,
            },
        },
        ShaderVisibility: vis,
    }
}

fn root_srv_table(
    range: &D3D12_DESCRIPTOR_RANGE,
    vis: D3D12_SHADER_VISIBILITY,
) -> D3D12_ROOT_PARAMETER {
    D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                NumDescriptorRanges: 1,
                pDescriptorRanges: range,
            },
        },
        ShaderVisibility: vis,
    }
}

fn srv_range(base_reg: u32) -> D3D12_DESCRIPTOR_RANGE {
    D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: base_reg,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    }
}

fn static_sampler(
    reg: u32,
    filter: D3D12_FILTER,
    addr: D3D12_TEXTURE_ADDRESS_MODE,
    cmp: D3D12_COMPARISON_FUNC,
    border: D3D12_STATIC_BORDER_COLOR,
) -> D3D12_STATIC_SAMPLER_DESC {
    D3D12_STATIC_SAMPLER_DESC {
        Filter: filter,
        AddressU: addr,
        AddressV: addr,
        AddressW: addr,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: cmp,
        BorderColor: border,
        MinLOD: 0.0,
        MaxLOD: D3D12_FLOAT32_MAX,
        ShaderRegister: reg,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    }
}

fn static_linear_clamp_sampler(reg: u32) -> D3D12_STATIC_SAMPLER_DESC {
    static_sampler(
        reg,
        D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        D3D12_COMPARISON_FUNC_NEVER,
        D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
    )
}

fn static_linear_wrap_sampler(reg: u32) -> D3D12_STATIC_SAMPLER_DESC {
    static_sampler(
        reg,
        D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        D3D12_TEXTURE_ADDRESS_MODE_WRAP,
        D3D12_COMPARISON_FUNC_NEVER,
        D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
    )
}

fn static_point_clamp_sampler(reg: u32) -> D3D12_STATIC_SAMPLER_DESC {
    static_sampler(
        reg,
        D3D12_FILTER_MIN_MAG_MIP_POINT,
        D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        D3D12_COMPARISON_FUNC_NEVER,
        D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
    )
}

fn static_aniso_clamp_sampler(
    reg: u32,
    max_aniso: u32,
    mip_bias: f32,
) -> D3D12_STATIC_SAMPLER_DESC {
    D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_ANISOTROPIC,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MipLODBias: mip_bias,
        MaxAnisotropy: max_aniso.clamp(1, 16),
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        BorderColor: D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
        MinLOD: 0.0,
        MaxLOD: D3D12_FLOAT32_MAX,
        ShaderRegister: reg,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    }
}

fn static_shadow_cmp_sampler(reg: u32) -> D3D12_STATIC_SAMPLER_DESC {
    static_sampler(
        reg,
        D3D12_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT,
        D3D12_TEXTURE_ADDRESS_MODE_BORDER,
        D3D12_COMPARISON_FUNC_LESS_EQUAL,
        D3D12_STATIC_BORDER_COLOR_OPAQUE_WHITE,
    )
}

fn serialize_graphics_rs(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
) -> Result<ID3D12RootSignature, Dx12Error> {
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: if params.is_empty() {
            std::ptr::null()
        } else {
            params.as_ptr()
        },
        NumStaticSamplers: samplers.len() as u32,
        pStaticSamplers: if samplers.is_empty() {
            std::ptr::null()
        } else {
            samplers.as_ptr()
        },
        Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
    };
    let mut sig_blob = None;
    let mut err_blob = None;
    let hr = unsafe {
        D3D12SerializeRootSignature(
            &desc,
            D3D_ROOT_SIGNATURE_VERSION_1,
            &mut sig_blob,
            Some(&mut err_blob),
        )
    };
    if let Err(e) = hr {
        if let Some(blob) = err_blob {
            let slice = unsafe {
                std::slice::from_raw_parts(
                    blob.GetBufferPointer() as *const u8,
                    blob.GetBufferSize(),
                )
            };
            let msg = String::from_utf8_lossy(slice);
            return Err(Dx12Error::Other(format!("RootSig error: {msg} ({e})")));
        }
        return Err(com_err("D3D12SerializeRootSignature", e));
    }
    let blob = sig_blob.ok_or_else(|| Dx12Error::Other("null root sig blob".to_owned()))?;
    let slice = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
    };
    unsafe { device.CreateRootSignature(0, slice) }.map_err(|e| com_err("CreateRootSignature", e))
}

fn gpu_vertex_input_layout() -> [D3D12_INPUT_ELEMENT_DESC; 4] {
    [
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"POSITION".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"NORMAL".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 16,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"TEXCOORD".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 32,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"COLOR".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 48,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
    ]
}

fn overlay_input_layout() -> [D3D12_INPUT_ELEMENT_DESC; 3] {
    [
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"POSITION".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"TEXCOORD".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 8,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"COLOR".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            InputSlot: 0,
            AlignedByteOffset: 16,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
    ]
}

#[derive(Clone, Copy)]
enum BlendMode {
    Opaque,
    Alpha,
    PremultipliedAlpha,
    Additive,
}

#[derive(Clone, Copy)]
struct PsoOptions {
    rtv_formats: &'static [DXGI_FORMAT],
    dsv_format: DXGI_FORMAT,
    depth_enable: bool,
    depth_write: bool,
    depth_func: D3D12_COMPARISON_FUNC,
    cull_mode: D3D12_CULL_MODE,
    front_ccw: bool,
    blend: BlendMode,
    depth_bias: i32,
    slope_bias: f32,
    sample_count: u32,
}

impl PsoOptions {
    fn with_samples(mut self, sample_count: u32) -> Self {
        self.sample_count = sample_count.max(1);
        self
    }
}

fn build_graphics_pso(
    device: &ID3D12Device,
    root_sig: &ID3D12RootSignature,
    vs_bc: &[u8],
    ps_bc: Option<&[u8]>,
    input_elems: &[D3D12_INPUT_ELEMENT_DESC],
    opts: PsoOptions,
    label: &str,
) -> Result<ID3D12PipelineState, Dx12Error> {
    let mut blend = D3D12_BLEND_DESC::default();
    for i in 0..opts.rtv_formats.len() {
        blend.RenderTarget[i] = match opts.blend {
            BlendMode::Opaque => D3D12_RENDER_TARGET_BLEND_DESC {
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
                ..Default::default()
            },
            BlendMode::Alpha => D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                LogicOpEnable: false.into(),
                SrcBlend: D3D12_BLEND_SRC_ALPHA,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            },
            BlendMode::PremultipliedAlpha => D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                LogicOpEnable: false.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            },
            BlendMode::Additive => D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                LogicOpEnable: false.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_ONE,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_ONE,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            },
        };
    }

    let samples = opts.sample_count.max(1);
    let rast = D3D12_RASTERIZER_DESC {
        FillMode: D3D12_FILL_MODE_SOLID,
        CullMode: opts.cull_mode,
        FrontCounterClockwise: opts.front_ccw.into(),
        DepthBias: opts.depth_bias,
        DepthBiasClamp: 0.0,
        SlopeScaledDepthBias: opts.slope_bias,
        DepthClipEnable: true.into(),
        MultisampleEnable: (samples > 1).into(),
        AntialiasedLineEnable: false.into(),
        ForcedSampleCount: 0,
        ConservativeRaster: D3D12_CONSERVATIVE_RASTERIZATION_MODE_OFF,
    };
    let depth_st = D3D12_DEPTH_STENCIL_DESC {
        DepthEnable: opts.depth_enable.into(),
        DepthWriteMask: if opts.depth_write {
            D3D12_DEPTH_WRITE_MASK_ALL
        } else {
            D3D12_DEPTH_WRITE_MASK_ZERO
        },
        DepthFunc: opts.depth_func,
        ..Default::default()
    };

    let ps = ps_bc.map_or(D3D12_SHADER_BYTECODE::default(), |b| {
        D3D12_SHADER_BYTECODE {
            pShaderBytecode: b.as_ptr().cast(),
            BytecodeLength: b.len(),
        }
    });
    let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root_sig.clone())),
        VS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: vs_bc.as_ptr().cast(),
            BytecodeLength: vs_bc.len(),
        },
        PS: ps,
        BlendState: blend,
        SampleMask: u32::MAX,
        RasterizerState: rast,
        DepthStencilState: depth_st,
        InputLayout: D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: if input_elems.is_empty() {
                std::ptr::null()
            } else {
                input_elems.as_ptr()
            },
            NumElements: input_elems.len() as u32,
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: opts.rtv_formats.len() as u32,
        DSVFormat: opts.dsv_format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: samples,
            Quality: 0,
        },
        ..Default::default()
    };
    for (i, &fmt) in opts.rtv_formats.iter().enumerate() {
        desc.RTVFormats[i] = fmt;
    }
    let res = unsafe { device.CreateGraphicsPipelineState(&desc) }
        .map_err(|e| com_err("CreateGraphicsPipelineState", e));
    unsafe {
        let _ = ManuallyDrop::take(&mut desc.pRootSignature);
    }
    if res.is_err() {
        warn!(pipeline = label, "failed to create DX12 graphics PSO");
    }
    res
}

fn fullscreen_pso_opts(rtv_formats: &'static [DXGI_FORMAT]) -> PsoOptions {
    PsoOptions {
        rtv_formats,
        dsv_format: DXGI_FORMAT_UNKNOWN,
        depth_enable: false,
        depth_write: false,
        depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
        cull_mode: D3D12_CULL_MODE_NONE,
        front_ccw: true,
        blend: BlendMode::Opaque,
        depth_bias: 0,
        slope_bias: 0.0,
        sample_count: 1,
    }
}

fn create_depth_with_srv_msaa(
    device: &ID3D12Device,
    w: u32,
    h: u32,
    sample_count: u32,
    dsv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
    srv_cpu: Option<D3D12_CPU_DESCRIPTOR_HANDLE>,
    init_state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, Dx12Error> {
    let sc = sample_count.max(1);
    let cv = D3D12_CLEAR_VALUE {
        Format: DXGI_FORMAT_D32_FLOAT,
        Anonymous: D3D12_CLEAR_VALUE_0 {
            DepthStencil: D3D12_DEPTH_STENCIL_VALUE {
                Depth: 1.0,
                Stencil: 0,
            },
        },
    };
    let tex = create_texture_2d_msaa(
        device,
        w,
        h,
        DXGI_FORMAT_R32_TYPELESS,
        sc,
        D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
        init_state,
        Some(&cv),
    )?;
    let dsv_desc = if sc > 1 {
        D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D32_FLOAT,
            ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2DMS,
            Flags: D3D12_DSV_FLAG_NONE,
            Anonymous: D3D12_DEPTH_STENCIL_VIEW_DESC_0 {
                Texture2DMS: D3D12_TEX2DMS_DSV {
                    UnusedField_NothingToDefine: 0,
                },
            },
        }
    } else {
        D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D32_FLOAT,
            ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
            Flags: D3D12_DSV_FLAG_NONE,
            Anonymous: D3D12_DEPTH_STENCIL_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_DSV { MipSlice: 0 },
            },
        }
    };
    unsafe {
        device.CreateDepthStencilView(&tex, Some(&dsv_desc), dsv_cpu);
        if let Some(scpu) = srv_cpu {
            let srv_desc = if sc > 1 {
                D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_FLOAT,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DMS,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2DMS: D3D12_TEX2DMS_SRV {
                            UnusedField_NothingToDefine: 0,
                        },
                    },
                }
            } else {
                D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_FLOAT,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MostDetailedMip: 0,
                            MipLevels: 1,
                            PlaneSlice: 0,
                            ResourceMinLODClamp: 0.0,
                        },
                    },
                }
            };
            device.CreateShaderResourceView(&tex, Some(&srv_desc), scpu);
        }
    }
    Ok(tex)
}

fn create_depth_with_srv(
    device: &ID3D12Device,
    w: u32,
    h: u32,
    dsv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
    srv_cpu: Option<D3D12_CPU_DESCRIPTOR_HANDLE>,
    init_state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, Dx12Error> {
    create_depth_with_srv_msaa(device, w, h, 1, dsv_cpu, srv_cpu, init_state)
}

struct ColorRtSpec {
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    clear: [f32; 4],
    rtv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
    srv_cpu: Option<D3D12_CPU_DESCRIPTOR_HANDLE>,
    init_state: D3D12_RESOURCE_STATES,
    sample_count: u32,
}

fn create_color_rt_with_srv(
    device: &ID3D12Device,
    spec: ColorRtSpec,
) -> Result<ID3D12Resource, Dx12Error> {
    let ColorRtSpec {
        width: w,
        height: h,
        format: fmt,
        clear,
        rtv_cpu,
        srv_cpu,
        init_state,
        sample_count,
    } = spec;
    let sc = sample_count.max(1);
    let cv = D3D12_CLEAR_VALUE {
        Format: fmt,
        Anonymous: D3D12_CLEAR_VALUE_0 { Color: clear },
    };
    let tex = create_texture_2d_msaa(
        device,
        w,
        h,
        fmt,
        sc,
        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        init_state,
        Some(&cv),
    )?;
    unsafe {
        let rtv_desc = if sc > 1 {
            Some(D3D12_RENDER_TARGET_VIEW_DESC {
                Format: fmt,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2DMS,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2DMS: D3D12_TEX2DMS_RTV {
                        UnusedField_NothingToDefine: 0,
                    },
                },
            })
        } else {
            None
        };
        device.CreateRenderTargetView(&tex, rtv_desc.as_ref().map(|d| d as *const _), rtv_cpu);
        if let Some(scpu) = srv_cpu {
            let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: fmt,
                ViewDimension: if sc > 1 {
                    D3D12_SRV_DIMENSION_TEXTURE2DMS
                } else {
                    D3D12_SRV_DIMENSION_TEXTURE2D
                },
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: if sc > 1 {
                    D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2DMS: D3D12_TEX2DMS_SRV {
                            UnusedField_NothingToDefine: 0,
                        },
                    }
                } else {
                    D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MostDetailedMip: 0,
                            MipLevels: 1,
                            PlaneSlice: 0,
                            ResourceMinLODClamp: 0.0,
                        },
                    }
                },
            };
            device.CreateShaderResourceView(&tex, Some(&srv_desc), scpu);
        }
    }
    Ok(tex)
}

fn create_scaled_targets(
    device: &ID3D12Device,
    rtv_heap: &DescriptorHeap,
    dsv_heap: &DescriptorHeap,
    srv_heap: &DescriptorHeap,
    key: TargetKey,
) -> Result<RenderTargets, Dx12Error> {
    let rw = key.rw.max(1);
    let rh = key.rh.max(1);
    let half_w = (rw / 2).max(1);
    let half_h = (rh / 2).max(1);
    let streak_w = (rw / 4).max(1);
    let streak_h = (rh / 4).max(1);

    let rt = |w, h, fmt, clear, rtv_slot, srv_slot| {
        create_color_rt_with_srv(
            device,
            ColorRtSpec {
                width: w,
                height: h,
                format: fmt,
                clear,
                rtv_cpu: rtv_heap.cpu_handle(rtv_slot),
                srv_cpu: Some(srv_heap.cpu_handle(srv_slot)),
                init_state: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                sample_count: 1,
            },
        )
    };

    let shadow_tex = create_depth_with_srv(
        device,
        key.shadow_res.max(256),
        key.shadow_res.max(256),
        dsv_heap.cpu_handle(DSV_SHADOW),
        Some(srv_heap.cpu_handle(SRV_SHADOW)),
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
    )?;
    let depth_tex = create_depth_with_srv(
        device,
        rw,
        rh,
        dsv_heap.cpu_handle(DSV_SCENE),
        Some(srv_heap.cpu_handle(SRV_DEPTH)),
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
    )?;

    let hdr_tex = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_HDR,
        SRV_HDR,
    )?;
    let gbuf_normal_tex = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.5, 0.5, 1.0, 1.0],
        RTV_GBUF_NORMAL,
        SRV_GBUF_NORMAL,
    )?;
    let gbuf_albedo_tex = rt(
        rw,
        rh,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        [0.0, 0.0, 0.0, 1.0],
        RTV_GBUF_ALBEDO,
        SRV_GBUF_ALBEDO,
    )?;
    let gtao_raw_tex = rt(
        key.ao_w,
        key.ao_h,
        DXGI_FORMAT_R8_UNORM,
        [1.0, 1.0, 1.0, 1.0],
        RTV_GTAO_RAW,
        SRV_GTAO_RAW,
    )?;
    let gtao_blur_tex = rt(
        key.ao_w,
        key.ao_h,
        DXGI_FORMAT_R8_UNORM,
        [1.0, 1.0, 1.0, 1.0],
        RTV_GTAO_BLUR,
        SRV_GTAO_BLUR,
    )?;
    let ssr_tex = rt(
        half_w,
        half_h,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 0.0],
        RTV_SSR,
        SRV_SSR,
    )?;
    let compose_tex = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_COMPOSE,
        SRV_COMPOSE,
    )?;
    let oidn_a_tex = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_OIDN_A,
        SRV_OIDN_A,
    )?;
    let oidn_b_tex = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_OIDN_B,
        SRV_OIDN_B,
    )?;
    let taa_h0 = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_TAA_HIST_0,
        SRV_TAA_HIST_0,
    )?;
    let taa_h1 = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_TAA_HIST_1,
        SRV_TAA_HIST_1,
    )?;
    let taa_d0 = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16_FLOAT,
        [0.0, 0.0, 0.0, 0.0],
        RTV_TAA_DEPTH_0,
        SRV_TAA_DEPTH_0,
    )?;
    let taa_d1 = rt(
        rw,
        rh,
        DXGI_FORMAT_R16G16_FLOAT,
        [0.0, 0.0, 0.0, 0.0],
        RTV_TAA_DEPTH_1,
        SRV_TAA_DEPTH_1,
    )?;
    let coc_tex = rt(
        half_w,
        half_h,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 0.0],
        RTV_COC,
        SRV_COC,
    )?;
    let dof_tex = rt(
        half_w,
        half_h,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 0.0],
        RTV_DOF,
        SRV_DOF,
    )?;

    let mut bloom_down = Vec::with_capacity(BLOOM_MAX_DOWNS);
    for i in 0..BLOOM_MAX_DOWNS {
        let mw = (rw >> (i + 1)).max(1);
        let mh = (rh >> (i + 1)).max(1);
        let tex = rt(
            mw,
            mh,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            [0.0, 0.0, 0.0, 1.0],
            RTV_BLOOM_DOWN_0 + i as u32,
            SRV_BLOOM_DOWN_0 + i as u32,
        )?;
        bloom_down.push((tex, mw, mh));
    }
    let mut bloom_up = Vec::with_capacity(BLOOM_MAX_UPS);
    for i in 0..BLOOM_MAX_UPS {
        let mw = (rw >> (i + 1)).max(1);
        let mh = (rh >> (i + 1)).max(1);
        let tex = rt(
            mw,
            mh,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            [0.0, 0.0, 0.0, 1.0],
            RTV_BLOOM_UP_0 + i as u32,
            SRV_BLOOM_UP_0 + i as u32,
        )?;
        bloom_up.push((tex, mw, mh));
    }

    let streak_tmp = rt(
        streak_w,
        streak_h,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_STREAK_TMP,
        SRV_STREAK_TMP,
    )?;
    let streak_out = rt(
        streak_w,
        streak_h,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        [0.0, 0.0, 0.0, 1.0],
        RTV_STREAK_OUT,
        SRV_STREAK_OUT,
    )?;
    let pick_tex = create_color_rt_with_srv(
        device,
        ColorRtSpec {
            width: rw,
            height: rh,
            format: DXGI_FORMAT_R32_UINT,
            clear: [0.0; 4],
            rtv_cpu: rtv_heap.cpu_handle(RTV_PICK),
            srv_cpu: None,
            init_state: D3D12_RESOURCE_STATE_RENDER_TARGET,
            sample_count: 1,
        },
    )?;

    let msaa = if key.msaa_samples > 1 {
        let sc = key.msaa_samples;
        let hdr = create_color_rt_with_srv(
            device,
            ColorRtSpec {
                width: rw,
                height: rh,
                format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                clear: [0.0, 0.0, 0.0, 1.0],
                rtv_cpu: rtv_heap.cpu_handle(RTV_HDR_MS),
                srv_cpu: None,
                init_state: D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                sample_count: sc,
            },
        )?;
        let gbuf_normal = create_color_rt_with_srv(
            device,
            ColorRtSpec {
                width: rw,
                height: rh,
                format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                clear: [0.5, 0.5, 1.0, 1.0],
                rtv_cpu: rtv_heap.cpu_handle(RTV_GBUF_NORMAL_MS),
                srv_cpu: None,
                init_state: D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                sample_count: sc,
            },
        )?;
        let gbuf_albedo = create_color_rt_with_srv(
            device,
            ColorRtSpec {
                width: rw,
                height: rh,
                format: DXGI_FORMAT_R8G8B8A8_UNORM,
                clear: [0.0, 0.0, 0.0, 1.0],
                rtv_cpu: rtv_heap.cpu_handle(RTV_GBUF_ALBEDO_MS),
                srv_cpu: None,
                init_state: D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                sample_count: sc,
            },
        )?;
        let depth = create_depth_with_srv_msaa(
            device,
            rw,
            rh,
            sc,
            dsv_heap.cpu_handle(DSV_SCENE_MS),
            Some(srv_heap.cpu_handle(SRV_DEPTH_MS)),
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )?;
        Some(SceneMsaaTargets {
            hdr,
            gbuf_normal,
            gbuf_albedo,
            depth,
        })
    } else {
        None
    };

    Ok(RenderTargets {
        key,
        shadow_tex,
        hdr_tex,
        gbuf_normal_tex,
        gbuf_albedo_tex,
        depth_tex,
        msaa,
        gtao_raw_tex,
        gtao_blur_tex,
        ssr_tex,
        compose_tex,
        oidn_a_tex,
        oidn_b_tex,
        taa_hist: [taa_h0, taa_h1],
        taa_depth: [taa_d0, taa_d1],
        coc_tex,
        dof_tex,
        bloom_down,
        bloom_up,
        streak_tmp,
        streak_out,
        streak_w,
        streak_h,
        pick_tex,
    })
}

fn create_output_targets(
    device: &ID3D12Device,
    rtv_heap: &DescriptorHeap,
    dsv_heap: &DescriptorHeap,
    srv_heap: &DescriptorHeap,
    w: u32,
    h: u32,
    msaa_samples: u32,
) -> Result<OutputTargets, Dx12Error> {
    let ldr_tmp = create_color_rt_with_srv(
        device,
        ColorRtSpec {
            width: w,
            height: h,
            format: DXGI_FORMAT_R8G8B8A8_UNORM,
            clear: [0.0, 0.0, 0.0, 1.0],
            rtv_cpu: rtv_heap.cpu_handle(RTV_LDR_TMP),
            srv_cpu: Some(srv_heap.cpu_handle(SRV_LDR_TMP)),
            init_state: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            sample_count: 1,
        },
    )?;
    let smaa_edge = create_color_rt_with_srv(
        device,
        ColorRtSpec {
            width: w,
            height: h,
            format: DXGI_FORMAT_R8G8_UNORM,
            clear: [0.0, 0.0, 0.0, 1.0],
            rtv_cpu: rtv_heap.cpu_handle(RTV_SMAA_EDGE),
            srv_cpu: Some(srv_heap.cpu_handle(SRV_SMAA_EDGE)),
            init_state: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            sample_count: 1,
        },
    )?;
    let smaa_weight = create_color_rt_with_srv(
        device,
        ColorRtSpec {
            width: w,
            height: h,
            format: DXGI_FORMAT_R8G8B8A8_UNORM,
            clear: [0.0, 0.0, 0.0, 1.0],
            rtv_cpu: rtv_heap.cpu_handle(RTV_SMAA_WEIGHT),
            srv_cpu: Some(srv_heap.cpu_handle(SRV_SMAA_WEIGHT)),
            init_state: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            sample_count: 1,
        },
    )?;
    let ui_depth_tex = create_depth_with_srv(
        device,
        w,
        h,
        dsv_heap.cpu_handle(DSV_UI_DEPTH),
        None,
        D3D12_RESOURCE_STATE_DEPTH_WRITE,
    )?;
    let ui_msaa = if msaa_samples > 1 {
        let color = create_color_rt_with_srv(
            device,
            ColorRtSpec {
                width: w,
                height: h,
                format: DXGI_FORMAT_R8G8B8A8_UNORM,
                clear: [0.0, 0.0, 0.0, 0.0],
                rtv_cpu: rtv_heap.cpu_handle(RTV_UI_MS),
                srv_cpu: None,
                init_state: D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                sample_count: msaa_samples,
            },
        )?;
        let resolved = create_color_rt_with_srv(
            device,
            ColorRtSpec {
                width: w,
                height: h,
                format: DXGI_FORMAT_R8G8B8A8_UNORM,
                clear: [0.0, 0.0, 0.0, 0.0],
                rtv_cpu: rtv_heap.cpu_handle(RTV_UI_MS + 1),
                srv_cpu: Some(srv_heap.cpu_handle(SRV_UI_RESOLVED)),
                init_state: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                sample_count: 1,
            },
        )?;
        let depth = create_depth_with_srv_msaa(
            device,
            w,
            h,
            msaa_samples,
            dsv_heap.cpu_handle(DSV_UI_MS),
            None,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        )?;
        Some(UiMsaaTargets {
            color,
            resolved,
            _depth: depth,
        })
    } else {
        None
    };
    Ok(OutputTargets {
        ldr_tmp,
        smaa_edge,
        smaa_weight,
        ui_depth_tex,
        ui_msaa,
    })
}

fn create_backbuffer_rtvs(
    device: &ID3D12Device,
    swapchain: &IDXGISwapChain3,
    rtv_heap: &DescriptorHeap,
) -> Result<[ID3D12Resource; FRAME_COUNT], Dx12Error> {
    let b0: ID3D12Resource =
        unsafe { swapchain.GetBuffer(0) }.map_err(|e| com_err("GetBuffer(0)", e))?;
    let b1: ID3D12Resource =
        unsafe { swapchain.GetBuffer(1) }.map_err(|e| com_err("GetBuffer(1)", e))?;
    unsafe {
        device.CreateRenderTargetView(&b0, None, rtv_heap.cpu_handle(RTV_BACK_0));
        device.CreateRenderTargetView(&b1, None, rtv_heap.cpu_handle(RTV_BACK_0 + 1));
    }
    Ok([b0, b1])
}

fn build_shadow_matrix(light_dir: [f32; 3], half_ext: f32) -> [[f32; 4]; 4] {
    let l = Vec3::new(light_dir[0], light_dir[1], light_dir[2]).normalize_or_zero();
    let dir = if l.length_squared() < 1e-4 {
        Vec3::new(0.48, 0.65, 0.58).normalize()
    } else {
        l
    };
    let center = Vec3::new(0.0, 0.88, 0.0);
    let eye = center + dir * 6.0;
    let view = camera::rh::view::look_at_mat4(eye, center, Vec3::Y);
    let proj = camera::rh::proj::directx::orthographic(
        -half_ext,
        half_ext,
        -half_ext * 1.10,
        half_ext * 1.10,
        0.5,
        14.0,
    );
    (proj * view).to_cols_array_2d()
}

fn viewport_rect(w: u32, h: u32) -> (D3D12_VIEWPORT, RECT) {
    (
        D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: w.max(1) as f32,
            Height: h.max(1) as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        },
        RECT {
            left: 0,
            top: 0,
            right: w.max(1) as i32,
            bottom: h.max(1) as i32,
        },
    )
}

fn create_overlay_pipeline(
    device: &ID3D12Device,
    hlsl: &str,
) -> Result<(ID3D12RootSignature, ID3D12PipelineState), Dx12Error> {
    let r0 = srv_range(0);
    let rs = serialize_graphics_rs(
        device,
        &[
            root_cbv(0, D3D12_SHADER_VISIBILITY_VERTEX),
            root_srv_table(&r0, D3D12_SHADER_VISIBILITY_PIXEL),
        ],
        &[static_linear_clamp_sampler(0)],
    )?;
    let vs = compile_hlsl(hlsl, "vs_main", "vs_5_1", "overlay_2d_vs")?;
    let ps = compile_hlsl(hlsl, "ps_main", "ps_5_1", "overlay_2d_ps")?;
    let elems = overlay_input_layout();
    let pso = build_graphics_pso(
        device,
        &rs,
        &vs,
        Some(&ps),
        &elems,
        PsoOptions {
            rtv_formats: &UNORM_FMT,
            dsv_format: DXGI_FORMAT_UNKNOWN,
            depth_enable: false,
            depth_write: false,
            depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
            cull_mode: D3D12_CULL_MODE_NONE,
            front_ccw: true,
            blend: BlendMode::Alpha,
            depth_bias: 0,
            slope_bias: 0.0,
            sample_count: 1,
        },
        "overlay_2d",
    )?;
    Ok((rs, pso))
}

fn create_core_session(
    wh: &impl HasWindowHandle,
    width: u32,
    height: u32,
    overlay_hlsl: &str,
) -> Result<Dx12SurfaceSession, Dx12Error> {
    let hwnd = extract_hwnd(wh)?;
    let mut dev = Dx12Device::new()?;
    let w = width.max(1);
    let h = height.max(1);

    let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: w,
        Height: h,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: FRAME_COUNT as u32,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
        Flags: 0,
    };
    let sc1: IDXGISwapChain1 = unsafe {
        dev.factory
            .CreateSwapChainForHwnd(&dev.queue, hwnd, &sc_desc, None, None)
    }
    .map_err(|e| com_err("CreateSwapChainForHwnd", e))?;
    unsafe {
        let _ = dev
            .factory
            .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
    }
    let swapchain: IDXGISwapChain3 = sc1.cast().map_err(|e| com_err("cast IDXGISwapChain3", e))?;

    let rtv_heap = DescriptorHeap::new(
        &dev.device,
        D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
        RTV_HEAP_CAPACITY,
        false,
    )?;
    let dsv_heap = DescriptorHeap::new(
        &dev.device,
        D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
        DSV_HEAP_CAPACITY,
        false,
    )?;
    let srv_heap = DescriptorHeap::new(
        &dev.device,
        D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
        SRV_HEAP_CAPACITY,
        true,
    )?;

    let backbuffers = create_backbuffer_rtvs(&dev.device, &swapchain, &rtv_heap)?;
    let a0 = unsafe {
        dev.device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
    }
    .map_err(|e| com_err("CreateCommandAllocator(0)", e))?;
    let a1 = unsafe {
        dev.device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
    }
    .map_err(|e| com_err("CreateCommandAllocator(1)", e))?;
    let cmd_list: ID3D12GraphicsCommandList = unsafe {
        dev.device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a0, None)
    }
    .map_err(|e| com_err("CreateCommandList", e))?;
    unsafe { cmd_list.Close() }.map_err(|e| com_err("CommandList::Close init", e))?;

    let u0 = UploadArena::new(&dev.device, 8 * 1024 * 1024)?;
    let u1 = UploadArena::new(&dev.device, 8 * 1024 * 1024)?;
    let (overlay_rs, overlay_pso) = create_overlay_pipeline(&dev.device, overlay_hlsl)?;

    let mut white_tex = None;
    let mut black_tex = None;
    let mut bg_tex = None;
    let mut _keep_stages = Vec::new();
    let white_cpu = srv_heap.cpu_handle(SRV_WHITE);
    let black_cpu = srv_heap.cpu_handle(SRV_BLACK);
    let bg_cpu = srv_heap.cpu_handle(SRV_BG);
    let dev_c = dev.device.clone();
    dev.execute_one_shot(|cmd| {
        let (wt, ws) = upload_rgba8_texture_on_cmd(
            &dev_c,
            cmd,
            1,
            1,
            &[255, 255, 255, 255],
            DXGI_FORMAT_R8G8B8A8_UNORM,
            white_cpu,
        )?;
        let (kt, ks) = upload_rgba8_texture_on_cmd(
            &dev_c,
            cmd,
            1,
            1,
            &[0, 0, 0, 255],
            DXGI_FORMAT_R8G8B8A8_UNORM,
            black_cpu,
        )?;
        let (bt, bs) = upload_rgba8_texture_on_cmd(
            &dev_c,
            cmd,
            1,
            1,
            &[255, 255, 255, 255],
            DXGI_FORMAT_R8G8B8A8_UNORM,
            bg_cpu,
        )?;
        white_tex = Some(wt);
        black_tex = Some(kt);
        bg_tex = Some(bt);
        _keep_stages.push(ws);
        _keep_stages.push(ks);
        _keep_stages.push(bs);
        Ok(())
    })?;
    drop(_keep_stages);

    let adapter_info = dev.adapter_info.clone();
    let free_srv_slots: Vec<u32> = (SRV_DYNAMIC_BASE..SRV_HEAP_CAPACITY).rev().collect();

    Ok(Dx12SurfaceSession {
        dev,
        swapchain,
        backbuffers,
        cmd_allocs: [a0, a1],
        cmd_list,
        frame_fences: [0, 0],
        upload_arenas: [u0, u1],
        deferred_releases: [Vec::new(), Vec::new()],
        rtv_heap,
        dsv_heap,
        srv_heap,
        overlay_rs,
        overlay_pso,
        _white_tex: white_tex
            .ok_or_else(|| Dx12Error::Other("white tex init failed".to_owned()))?,
        _black_tex: black_tex
            .ok_or_else(|| Dx12Error::Other("black tex init failed".to_owned()))?,
        bg_tex: bg_tex.ok_or_else(|| Dx12Error::Other("bg tex init failed".to_owned()))?,
        pending_bg_upload: None,
        paint_tex: None,
        paint_slot: SRV_WHITE,
        pending_paint: None,
        pending_tex_uploads: Vec::new(),
        pending_tex_frees: Vec::new(),
        tex_map: BTreeMap::new(),
        free_srv_slots,
        capture_readback: None,
        pending_studio_init: None,
        studio: None,
        width: w,
        height: h,
        adapter_info,
    })
}

impl Dx12SurfaceSession {
    /// Creates a UI-only native DX12 session (used by `studio-testbench` controller window).
    pub fn new_ui_only(
        wh: &impl HasWindowHandle,
        width: u32,
        height: u32,
        overlay_hlsl: &str,
    ) -> Result<Self, Dx12Error> {
        create_core_session(wh, width, height, overlay_hlsl)
    }

    /// Returns `true` once all full studio DX12 pipelines and targets are initialized.
    #[must_use]
    pub fn is_studio_ready(&self) -> bool {
        self.studio.is_some()
    }

    /// Starts incremental 4-step studio pipeline initialization from pre-compiled HLSL bytecodes.
    pub fn begin_studio_init(&mut self, compiled: CompiledStudioShaders) {
        self.pending_studio_init = Some(Box::new(StudioInitBuilder::new(compiled)));
    }

    /// Advances incremental studio initialization by one step so UI loader frames keep rendering.
    pub fn step_studio_init(
        &mut self,
        proc_tex: &StudioProceduralTextures<'_>,
    ) -> Result<StudioInitProgress, Dx12Error> {
        if self.studio.is_some() {
            return Ok(StudioInitProgress::Ready);
        }
        let Some(builder) = self.pending_studio_init.as_mut() else {
            return Err(Dx12Error::Other(
                "step_studio_init called before begin_studio_init".to_owned(),
            ));
        };
        let device = self.dev.device.clone();
        let elems = gpu_vertex_input_layout();

        match builder.step {
            0 => {
                let msaa_samples = query_msaa_sample_count(&device);
                builder.msaa_samples = msaa_samples;

                // 1. Shadow depth
                let shadow_rs = serialize_graphics_rs(
                    &device,
                    &[root_cbv(0, D3D12_SHADER_VISIBILITY_VERTEX)],
                    &[],
                )?;
                let shadow_pso = build_graphics_pso(
                    &device,
                    &shadow_rs,
                    builder.bc("shadow_vs"),
                    None,
                    &elems,
                    PsoOptions {
                        rtv_formats: &[],
                        dsv_format: DXGI_FORMAT_D32_FLOAT,
                        depth_enable: true,
                        depth_write: true,
                        depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                        cull_mode: D3D12_CULL_MODE_NONE,
                        front_ccw: true,
                        blend: BlendMode::Opaque,
                        depth_bias: 900,
                        slope_bias: 1.6,
                        sample_count: 1,
                    },
                    "shadow_depth",
                )?;

                // 2. Spatial grid (3 MRTs + SV_Depth, 1× and optional 4× MSAA)
                let gr_r0 = srv_range(0);
                let gr_r1 = srv_range(1);
                let grid_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_ALL),
                        root_cbv(1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_cbv(2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_cbv(3, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_cbv(4, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&gr_r0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&gr_r1, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[static_linear_clamp_sampler(0), static_shadow_cmp_sampler(1)],
                )?;
                let grid_opts = PsoOptions {
                    rtv_formats: &GBUF_RTV_FORMATS,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_ALWAYS,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let grid_pso = build_graphics_pso(
                    &device,
                    &grid_rs,
                    builder.bc("grid_vs"),
                    Some(builder.bc("grid_ps")),
                    &[],
                    grid_opts,
                    "spatial_grid",
                )?;
                let grid_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &grid_rs,
                        builder.bc("grid_vs"),
                        Some(builder.bc("grid_ps")),
                        &[],
                        grid_opts.with_samples(msaa_samples),
                        "spatial_grid_msaa",
                    )?)
                } else {
                    None
                };

                // 3. Character PBR/NPR (3 MRTs + PMREM Cube + Sobel micro-normals + painted atlas, 1× and 4× MSAA)
                let (cr0, cr1, cr2, cr3, cr4, cr5) = (
                    srv_range(0),
                    srv_range(1),
                    srv_range(2),
                    srv_range(3),
                    srv_range(4),
                    srv_range(5),
                );
                let char_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_ALL),
                        root_cbv(1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_cbv(2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_cbv(3, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_cbv(4, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&cr0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&cr1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&cr2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&cr3, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&cr4, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&cr5, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_shadow_cmp_sampler(0),
                        static_linear_wrap_sampler(1),
                        static_aniso_clamp_sampler(2, 16, -0.25),
                    ],
                )?;
                let char_opts = PsoOptions {
                    rtv_formats: &GBUF_RTV_FORMATS,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let char_pso = build_graphics_pso(
                    &device,
                    &char_rs,
                    builder.bc("char_vs"),
                    Some(builder.bc("char_ps")),
                    &elems,
                    char_opts,
                    "character_pbr_npr",
                )?;
                let char_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &char_rs,
                        builder.bc("char_vs"),
                        Some(builder.bc("char_ps")),
                        &elems,
                        char_opts.with_samples(msaa_samples),
                        "character_pbr_npr_msaa",
                    )?)
                } else {
                    None
                };

                // 4. Inverted-hull Anime outline (3 MRTs, 1× and 4× MSAA)
                let outline_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_VERTEX),
                        root_cbv(1, D3D12_SHADER_VISIBILITY_ALL),
                    ],
                    &[],
                )?;
                let outline_opts = PsoOptions {
                    rtv_formats: &GBUF_RTV_FORMATS,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_FRONT,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let outline_pso = build_graphics_pso(
                    &device,
                    &outline_rs,
                    builder.bc("outline_vs"),
                    Some(builder.bc("outline_ps")),
                    &elems,
                    outline_opts,
                    "outline_npr",
                )?;
                let outline_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &outline_rs,
                        builder.bc("outline_vs"),
                        Some(builder.bc("outline_ps")),
                        &elems,
                        outline_opts.with_samples(msaa_samples),
                        "outline_npr_msaa",
                    )?)
                } else {
                    None
                };

                // 5. Diegetic 3D UI housings/knobs/cubes + screen quads (16× anisotropic mipmapped)
                let ui_r0 = srv_range(0);
                let diegetic_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_ALL),
                        root_cbv(1, D3D12_SHADER_VISIBILITY_ALL),
                        root_srv_table(&ui_r0, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[static_aniso_clamp_sampler(0, 16, -0.35)],
                )?;
                let ui_solid_opts = PsoOptions {
                    rtv_formats: &UNORM_FMT,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_BACK,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let ui_screen_opts = PsoOptions {
                    rtv_formats: &UNORM_FMT,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: false,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Alpha,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let ui_screen_msaa_opts = PsoOptions {
                    blend: BlendMode::PremultipliedAlpha,
                    sample_count: msaa_samples,
                    ..ui_screen_opts
                };
                let diegetic_solid_pso = build_graphics_pso(
                    &device,
                    &diegetic_rs,
                    builder.bc("diegetic_vs"),
                    Some(builder.bc("diegetic_ps")),
                    &elems,
                    ui_solid_opts,
                    "diegetic_solid",
                )?;
                let diegetic_screen_pso = build_graphics_pso(
                    &device,
                    &diegetic_rs,
                    builder.bc("diegetic_vs"),
                    Some(builder.bc("diegetic_ps")),
                    &elems,
                    ui_screen_opts,
                    "diegetic_screen",
                )?;
                let diegetic_solid_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &diegetic_rs,
                        builder.bc("diegetic_vs"),
                        Some(builder.bc("diegetic_ps")),
                        &elems,
                        ui_solid_opts.with_samples(msaa_samples),
                        "diegetic_solid_msaa",
                    )?)
                } else {
                    None
                };
                let diegetic_screen_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &diegetic_rs,
                        builder.bc("diegetic_vs"),
                        Some(builder.bc("diegetic_ps")),
                        &elems,
                        ui_screen_msaa_opts,
                        "diegetic_screen_msaa",
                    )?)
                } else {
                    None
                };

                builder.shadow_rs = Some(shadow_rs);
                builder.shadow_pso = Some(shadow_pso);
                builder.grid_rs = Some(grid_rs);
                builder.grid_pso = Some(grid_pso);
                builder.grid_msaa_pso = grid_msaa_pso;
                builder.char_rs = Some(char_rs);
                builder.char_pso = Some(char_pso);
                builder.char_msaa_pso = char_msaa_pso;
                builder.outline_rs = Some(outline_rs);
                builder.outline_pso = Some(outline_pso);
                builder.outline_msaa_pso = outline_msaa_pso;
                builder.diegetic_rs = Some(diegetic_rs);
                builder.diegetic_solid_pso = Some(diegetic_solid_pso);
                builder.diegetic_screen_pso = Some(diegetic_screen_pso);
                builder.diegetic_solid_msaa_pso = diegetic_solid_msaa_pso;
                builder.diegetic_screen_msaa_pso = diegetic_screen_msaa_pso;
                builder.step = 1;
                Ok(StudioInitProgress::InProgress {
                    completed_steps: 1,
                    total_steps: STUDIO_INIT_TOTAL_STEPS,
                })
            }
            1 => {
                // 6. Multi-slice GTAO + Bilateral Blur
                let (ao_r0, ao_r1) = (srv_range(0), srv_range(1));
                let gtao_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&ao_r0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&ao_r1, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[static_point_clamp_sampler(0)],
                )?;
                let gtao_pso = build_graphics_pso(
                    &device,
                    &gtao_rs,
                    builder.bc("gtao_vs"),
                    Some(builder.bc("gtao_ps")),
                    &[],
                    fullscreen_pso_opts(&R8_FMT),
                    "gtao",
                )?;
                let aobl_pso = build_graphics_pso(
                    &device,
                    &gtao_rs,
                    builder.bc("gtao_vs"),
                    Some(builder.bc("aobl_ps")),
                    &[],
                    fullscreen_pso_opts(&R8_FMT),
                    "aobl",
                )?;

                // 7. SSR + HDR Compose
                let (sc0, sc1, sc2, sc3, sc4, sc5, sc6) = (
                    srv_range(0),
                    srv_range(1),
                    srv_range(2),
                    srv_range(3),
                    srv_range(4),
                    srv_range(5),
                    srv_range(6),
                );
                let ssr_compose_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc3, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc4, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc5, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&sc6, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_linear_clamp_sampler(0),
                        static_point_clamp_sampler(1),
                        static_linear_wrap_sampler(2),
                    ],
                )?;
                let ssr_pso = build_graphics_pso(
                    &device,
                    &ssr_compose_rs,
                    builder.bc("ssr_vs"),
                    Some(builder.bc("ssr_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "ssr",
                )?;
                let compose_pso = build_graphics_pso(
                    &device,
                    &ssr_compose_rs,
                    builder.bc("ssr_vs"),
                    Some(builder.bc("compose_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "compose",
                )?;

                // 8. OIDN A-Trous Denoiser
                let (oi0, oi1, oi2, oi3) = (srv_range(0), srv_range(1), srv_range(2), srv_range(3));
                let oidn_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&oi0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&oi1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&oi2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&oi3, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_linear_clamp_sampler(0),
                        static_point_clamp_sampler(1),
                    ],
                )?;
                let oidn_pso = build_graphics_pso(
                    &device,
                    &oidn_rs,
                    builder.bc("oidn_vs"),
                    Some(builder.bc("oidn_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "oidn_denoise",
                )?;

                // 9. MRT TAA
                let (ta0, ta1, ta2, ta3) = (srv_range(0), srv_range(1), srv_range(2), srv_range(3));
                let taa_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&ta0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&ta1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&ta2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&ta3, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[static_linear_clamp_sampler(0)],
                )?;
                let taa_pso = build_graphics_pso(
                    &device,
                    &taa_rs,
                    builder.bc("taa_vs"),
                    Some(builder.bc("taa_ps")),
                    &[],
                    fullscreen_pso_opts(&TAA_RTV_FORMATS),
                    "taa",
                )?;

                // 10. Portrait CoC + 44-tap Golden-Angle DOF
                let (df0, df1) = (srv_range(0), srv_range(1));
                let dof_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&df0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&df1, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_linear_clamp_sampler(0),
                        static_point_clamp_sampler(1),
                    ],
                )?;
                let coc_pso = build_graphics_pso(
                    &device,
                    &dof_rs,
                    builder.bc("dof_vs"),
                    Some(builder.bc("coc_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "coc",
                )?;
                let dof_pso = build_graphics_pso(
                    &device,
                    &dof_rs,
                    builder.bc("dof_vs"),
                    Some(builder.bc("dof_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "dof",
                )?;

                // 11. Karis Bloom Pyramid + Horizontal Anamorphic Streak
                let (bl0, bl1) = (srv_range(0), srv_range(1));
                let bloom_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&bl0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&bl1, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[static_linear_clamp_sampler(0)],
                )?;
                let bloom_down_pso = build_graphics_pso(
                    &device,
                    &bloom_rs,
                    builder.bc("bloom_vs"),
                    Some(builder.bc("bloom_down_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "bloom_down",
                )?;
                let bloom_up_pso = build_graphics_pso(
                    &device,
                    &bloom_rs,
                    builder.bc("bloom_vs"),
                    Some(builder.bc("bloom_up_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "bloom_up",
                )?;
                let bloom_streak_pso = build_graphics_pso(
                    &device,
                    &bloom_rs,
                    builder.bc("bloom_vs"),
                    Some(builder.bc("bloom_streak_ps")),
                    &[],
                    fullscreen_pso_opts(&HDR_FMT),
                    "bloom_streak",
                )?;

                builder.gtao_rs = Some(gtao_rs);
                builder.gtao_pso = Some(gtao_pso);
                builder.aobl_pso = Some(aobl_pso);
                builder.ssr_compose_rs = Some(ssr_compose_rs);
                builder.ssr_pso = Some(ssr_pso);
                builder.compose_pso = Some(compose_pso);
                builder.oidn_rs = Some(oidn_rs);
                builder.oidn_pso = Some(oidn_pso);
                builder.taa_rs = Some(taa_rs);
                builder.taa_pso = Some(taa_pso);
                builder.dof_rs = Some(dof_rs);
                builder.coc_pso = Some(coc_pso);
                builder.dof_pso = Some(dof_pso);
                builder.bloom_rs = Some(bloom_rs);
                builder.bloom_down_pso = Some(bloom_down_pso);
                builder.bloom_up_pso = Some(bloom_up_pso);
                builder.bloom_streak_pso = Some(bloom_streak_pso);
                builder.step = 2;
                Ok(StudioInitProgress::InProgress {
                    completed_steps: 2,
                    total_steps: STUDIO_INIT_TOTAL_STEPS,
                })
            }
            2 => {
                let msaa_samples = builder.msaa_samples;

                // 12. Final Cinema Grade (AgX + RCAS + Bloom + Streak + Auto-Exposure + Split-Toning)
                let (pp0, pp1, pp2, pp3, pp4) = (
                    srv_range(0),
                    srv_range(1),
                    srv_range(2),
                    srv_range(3),
                    srv_range(4),
                );
                let post_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&pp0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&pp1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&pp2, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&pp3, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&pp4, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[static_linear_clamp_sampler(0)],
                )?;
                let post_pso = build_graphics_pso(
                    &device,
                    &post_rs,
                    builder.bc("post_vs"),
                    Some(builder.bc("post_ps")),
                    &[],
                    fullscreen_pso_opts(&UNORM_FMT),
                    "post_process",
                )?;

                // 13. Post-tonemap AA (FXAA 3.11, 3-pass Color SMAA 1x, UI composite) + Depth Copy/Resolve
                let (aa0, aa1) = (srv_range(0), srv_range(1));
                let aa_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&aa0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&aa1, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_linear_clamp_sampler(0),
                        static_point_clamp_sampler(1),
                    ],
                )?;
                let fxaa_pso = build_graphics_pso(
                    &device,
                    &aa_rs,
                    builder.bc("aa_vs"),
                    Some(builder.bc("fxaa_ps")),
                    &[],
                    fullscreen_pso_opts(&UNORM_FMT),
                    "fxaa",
                )?;
                let smaa_edge_pso = build_graphics_pso(
                    &device,
                    &aa_rs,
                    builder.bc("aa_vs"),
                    Some(builder.bc("smaa_edge_ps")),
                    &[],
                    fullscreen_pso_opts(&RG8_FMT),
                    "smaa_edge",
                )?;
                let smaa_weight_pso = build_graphics_pso(
                    &device,
                    &aa_rs,
                    builder.bc("aa_vs"),
                    Some(builder.bc("smaa_weight_ps")),
                    &[],
                    fullscreen_pso_opts(&UNORM_FMT),
                    "smaa_weight",
                )?;
                let smaa_blend_pso = build_graphics_pso(
                    &device,
                    &aa_rs,
                    builder.bc("aa_vs"),
                    Some(builder.bc("smaa_blend_ps")),
                    &[],
                    fullscreen_pso_opts(&UNORM_FMT),
                    "smaa_blend",
                )?;
                let ui_composite_pso = build_graphics_pso(
                    &device,
                    &aa_rs,
                    builder.bc("aa_vs"),
                    Some(builder.bc("ui_composite_ps")),
                    &[],
                    PsoOptions {
                        blend: BlendMode::PremultipliedAlpha,
                        ..fullscreen_pso_opts(&UNORM_FMT)
                    },
                    "ui_composite",
                )?;

                let dc_r2 = srv_range(2);
                let depth_copy_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&dc_r2, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_linear_clamp_sampler(0),
                        static_point_clamp_sampler(1),
                    ],
                )?;
                let dc_opts = PsoOptions {
                    rtv_formats: &[],
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_ALWAYS,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let depth_copy_pso = build_graphics_pso(
                    &device,
                    &depth_copy_rs,
                    builder.bc("aa_vs"),
                    Some(builder.bc("depth_copy_ps")),
                    &[],
                    dc_opts,
                    "depth_copy",
                )?;
                let depth_copy_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &depth_copy_rs,
                        builder.bc("aa_vs"),
                        Some(builder.bc("depth_copy_ps")),
                        &[],
                        dc_opts.with_samples(msaa_samples),
                        "depth_copy_msaa",
                    )?)
                } else {
                    None
                };

                let dr_r3 = srv_range(3);
                let depth_resolve_msaa_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&dr_r3, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[],
                )?;
                let depth_resolve_msaa_pso = if msaa_samples > 1 {
                    Some(build_graphics_pso(
                        &device,
                        &depth_resolve_msaa_rs,
                        builder.bc("aa_vs"),
                        Some(builder.bc("depth_resolve_msaa_ps")),
                        &[],
                        dc_opts,
                        "depth_resolve_msaa",
                    )?)
                } else {
                    None
                };

                // 14. Post-TAA Studio Dust Motes
                let (du0, du1, du2) = (srv_range(0), srv_range(1), srv_range(2));
                let dust_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_ALL),
                        root_cbv(1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&du0, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&du1, D3D12_SHADER_VISIBILITY_PIXEL),
                        root_srv_table(&du2, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[
                        static_shadow_cmp_sampler(0),
                        static_point_clamp_sampler(1),
                        static_linear_wrap_sampler(2),
                    ],
                )?;
                let dust_pso = build_graphics_pso(
                    &device,
                    &dust_rs,
                    builder.bc("dust_vs"),
                    Some(builder.bc("dust_ps")),
                    &[],
                    PsoOptions {
                        rtv_formats: &UNORM_FMT,
                        dsv_format: DXGI_FORMAT_UNKNOWN,
                        depth_enable: false,
                        depth_write: false,
                        depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                        cull_mode: D3D12_CULL_MODE_NONE,
                        front_ccw: true,
                        blend: BlendMode::Additive,
                        depth_bias: 0,
                        slope_bias: 0.0,
                        sample_count: 1,
                    },
                    "studio_dust",
                )?;

                // 15. GPU Picking (R32_UINT)
                let pick_rs = serialize_graphics_rs(
                    &device,
                    &[root_cbv(0, D3D12_SHADER_VISIBILITY_VERTEX)],
                    &[],
                )?;
                let pick_pso = build_graphics_pso(
                    &device,
                    &pick_rs,
                    builder.bc("pick_vs"),
                    Some(builder.bc("pick_ps")),
                    &elems,
                    PsoOptions {
                        rtv_formats: &R32U_FMT,
                        dsv_format: DXGI_FORMAT_D32_FLOAT,
                        depth_enable: true,
                        depth_write: true,
                        depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                        cull_mode: D3D12_CULL_MODE_NONE,
                        front_ccw: true,
                        blend: BlendMode::Opaque,
                        depth_bias: 0,
                        slope_bias: 0.0,
                        sample_count: 1,
                    },
                    "picking",
                )?;

                // 16. Stage 1 Pencil drafting
                let pencil_rs = serialize_graphics_rs(
                    &device,
                    &[
                        root_cbv(0, D3D12_SHADER_VISIBILITY_VERTEX),
                        root_cbv(1, D3D12_SHADER_VISIBILITY_PIXEL),
                    ],
                    &[],
                )?;
                let pencil_pso = build_graphics_pso(
                    &device,
                    &pencil_rs,
                    builder.bc("pencil_vs"),
                    Some(builder.bc("pencil_ps")),
                    &elems,
                    PsoOptions {
                        rtv_formats: &UNORM_FMT,
                        dsv_format: DXGI_FORMAT_D32_FLOAT,
                        depth_enable: true,
                        depth_write: true,
                        depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                        cull_mode: D3D12_CULL_MODE_NONE,
                        front_ccw: true,
                        blend: BlendMode::Opaque,
                        depth_bias: 0,
                        slope_bias: 0.0,
                        sample_count: 1,
                    },
                    "pencil_draft",
                )?;

                builder.post_rs = Some(post_rs);
                builder.post_pso = Some(post_pso);
                builder.aa_rs = Some(aa_rs);
                builder.fxaa_pso = Some(fxaa_pso);
                builder.smaa_edge_pso = Some(smaa_edge_pso);
                builder.smaa_weight_pso = Some(smaa_weight_pso);
                builder.smaa_blend_pso = Some(smaa_blend_pso);
                builder.ui_composite_pso = Some(ui_composite_pso);
                builder.depth_copy_rs = Some(depth_copy_rs);
                builder.depth_copy_pso = Some(depth_copy_pso);
                builder.depth_copy_msaa_pso = depth_copy_msaa_pso;
                builder.depth_resolve_msaa_rs = Some(depth_resolve_msaa_rs);
                builder.depth_resolve_msaa_pso = depth_resolve_msaa_pso;
                builder.dust_rs = Some(dust_rs);
                builder.dust_pso = Some(dust_pso);
                builder.pick_rs = Some(pick_rs);
                builder.pick_pso = Some(pick_pso);
                builder.pencil_rs = Some(pencil_rs);
                builder.pencil_pso = Some(pencil_pso);
                builder.step = 3;
                Ok(StudioInitProgress::InProgress {
                    completed_steps: 3,
                    total_steps: STUDIO_INIT_TOTAL_STEPS,
                })
            }
            _ => {
                // Step 3 -> Ready: upload screen quad + procedural textures + create scaled/output targets.
                let b = self
                    .pending_studio_init
                    .take()
                    .expect("pending_studio_init checked above");
                let msaa_samples = b.msaa_samples;

                let quad_verts = [
                    GpuVertex {
                        position: [-0.5, -0.5, 0.0, 0.0],
                        normal: [0.0, 0.0, 1.0, 0.0],
                        uv_layer: [0.0, 1.0, 0.0, 0.0],
                        color: [1.0, 1.0, 1.0, 1.0],
                    },
                    GpuVertex {
                        position: [0.5, -0.5, 0.0, 0.0],
                        normal: [0.0, 0.0, 1.0, 0.0],
                        uv_layer: [1.0, 1.0, 0.0, 0.0],
                        color: [1.0, 1.0, 1.0, 1.0],
                    },
                    GpuVertex {
                        position: [0.5, 0.5, 0.0, 0.0],
                        normal: [0.0, 0.0, 1.0, 0.0],
                        uv_layer: [1.0, 0.0, 0.0, 0.0],
                        color: [1.0, 1.0, 1.0, 1.0],
                    },
                    GpuVertex {
                        position: [-0.5, 0.5, 0.0, 0.0],
                        normal: [0.0, 0.0, 1.0, 0.0],
                        uv_layer: [0.0, 0.0, 0.0, 0.0],
                        color: [1.0, 1.0, 1.0, 1.0],
                    },
                ];
                let quad_idx: [u32; 6] = [0, 1, 2, 0, 2, 3];
                let (screen_quad_vb, screen_quad_ib) = upload_two_buffers_sync(
                    &mut self.dev,
                    &quad_verts,
                    D3D12_RESOURCE_FLAG_NONE,
                    D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER,
                    &quad_idx,
                    D3D12_RESOURCE_FLAG_NONE,
                    D3D12_RESOURCE_STATE_INDEX_BUFFER,
                )?;
                let screen_quad_vbv = D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: unsafe { screen_quad_vb.GetGPUVirtualAddress() },
                    SizeInBytes: std::mem::size_of_val(&quad_verts) as u32,
                    StrideInBytes: std::mem::size_of::<GpuVertex>() as u32,
                };
                let screen_quad_ibv = D3D12_INDEX_BUFFER_VIEW {
                    BufferLocation: unsafe { screen_quad_ib.GetGPUVirtualAddress() },
                    SizeInBytes: std::mem::size_of_val(&quad_idx) as u32,
                    Format: DXGI_FORMAT_R32_UINT,
                };

                let mut env_dark = None;
                let mut env_light = None;
                let mut norm_skin = None;
                let mut norm_muscle = None;
                let mut norm_fabric = None;
                let mut noise_3d = None;
                let mut stages = Vec::new();
                let cpu_ed = self.srv_heap.cpu_handle(SRV_ENV_DARK);
                let cpu_el = self.srv_heap.cpu_handle(SRV_ENV_LIGHT);
                let cpu_ns = self.srv_heap.cpu_handle(SRV_NORM_SKIN);
                let cpu_nm = self.srv_heap.cpu_handle(SRV_NORM_MUSCLE);
                let cpu_nf = self.srv_heap.cpu_handle(SRV_NORM_FABRIC);
                let cpu_n3 = self.srv_heap.cpu_handle(SRV_NOISE_3D);
                let dev_c = self.dev.device.clone();
                self.dev.execute_one_shot(|cmd| {
                    let (ed, st) =
                        upload_cubemap_rgba16f_on_cmd(&dev_c, cmd, proc_tex.env_dark_mips, cpu_ed)?;
                    stages.push(st);
                    let (el, st) = upload_cubemap_rgba16f_on_cmd(
                        &dev_c,
                        cmd,
                        proc_tex.env_light_mips,
                        cpu_el,
                    )?;
                    stages.push(st);
                    let (ns, st) = upload_rgba8_texture_on_cmd(
                        &dev_c,
                        cmd,
                        proc_tex.normal_size,
                        proc_tex.normal_size,
                        proc_tex.skin_normal_rgba8,
                        DXGI_FORMAT_R8G8B8A8_UNORM,
                        cpu_ns,
                    )?;
                    stages.push(st);
                    let (nm, st) = upload_rgba8_texture_on_cmd(
                        &dev_c,
                        cmd,
                        proc_tex.normal_size,
                        proc_tex.normal_size,
                        proc_tex.muscle_normal_rgba8,
                        DXGI_FORMAT_R8G8B8A8_UNORM,
                        cpu_nm,
                    )?;
                    stages.push(st);
                    let (nf, st) = upload_rgba8_texture_on_cmd(
                        &dev_c,
                        cmd,
                        proc_tex.normal_size,
                        proc_tex.normal_size,
                        proc_tex.fabric_normal_rgba8,
                        DXGI_FORMAT_R8G8B8A8_UNORM,
                        cpu_nf,
                    )?;
                    stages.push(st);
                    let (n3, st) = upload_volume_r8_on_cmd(
                        &dev_c,
                        cmd,
                        proc_tex.noise_3d_size,
                        proc_tex.noise_3d_r8,
                        cpu_n3,
                    )?;
                    stages.push(st);
                    env_dark = Some(ed);
                    env_light = Some(el);
                    norm_skin = Some(ns);
                    norm_muscle = Some(nm);
                    norm_fabric = Some(nf);
                    noise_3d = Some(n3);
                    Ok(())
                })?;
                drop(stages);

                let key = TargetKey {
                    rw: self.width,
                    rh: self.height,
                    ao_w: (self.width / 2).max(1),
                    ao_h: (self.height / 2).max(1),
                    shadow_res: DEFAULT_SHADOW_RES,
                    msaa_samples,
                };
                let targets = create_scaled_targets(
                    &device,
                    &self.rtv_heap,
                    &self.dsv_heap,
                    &self.srv_heap,
                    key,
                )?;
                let out_targets = create_output_targets(
                    &device,
                    &self.rtv_heap,
                    &self.dsv_heap,
                    &self.srv_heap,
                    self.width,
                    self.height,
                    msaa_samples,
                )?;
                let pick_readback = create_committed_buffer(
                    &device,
                    D3D12_HEAP_TYPE_READBACK,
                    256,
                    D3D12_RESOURCE_FLAG_NONE,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                )?;

                self.studio = Some(StudioPipelines {
                    msaa_samples,
                    shadow_rs: b.shadow_rs.expect("step 0"),
                    shadow_pso: b.shadow_pso.expect("step 0"),
                    grid_rs: b.grid_rs.expect("step 0"),
                    grid_pso: b.grid_pso.expect("step 0"),
                    grid_msaa_pso: b.grid_msaa_pso,
                    char_rs: b.char_rs.expect("step 0"),
                    char_pso: b.char_pso.expect("step 0"),
                    char_msaa_pso: b.char_msaa_pso,
                    outline_rs: b.outline_rs.expect("step 0"),
                    outline_pso: b.outline_pso.expect("step 0"),
                    outline_msaa_pso: b.outline_msaa_pso,
                    diegetic_rs: b.diegetic_rs.expect("step 0"),
                    diegetic_solid_pso: b.diegetic_solid_pso.expect("step 0"),
                    diegetic_screen_pso: b.diegetic_screen_pso.expect("step 0"),
                    diegetic_solid_msaa_pso: b.diegetic_solid_msaa_pso,
                    diegetic_screen_msaa_pso: b.diegetic_screen_msaa_pso,
                    gtao_rs: b.gtao_rs.expect("step 1"),
                    gtao_pso: b.gtao_pso.expect("step 1"),
                    aobl_pso: b.aobl_pso.expect("step 1"),
                    ssr_compose_rs: b.ssr_compose_rs.expect("step 1"),
                    ssr_pso: b.ssr_pso.expect("step 1"),
                    compose_pso: b.compose_pso.expect("step 1"),
                    oidn_rs: b.oidn_rs.expect("step 1"),
                    oidn_pso: b.oidn_pso.expect("step 1"),
                    taa_rs: b.taa_rs.expect("step 1"),
                    taa_pso: b.taa_pso.expect("step 1"),
                    dof_rs: b.dof_rs.expect("step 1"),
                    coc_pso: b.coc_pso.expect("step 1"),
                    dof_pso: b.dof_pso.expect("step 1"),
                    bloom_rs: b.bloom_rs.expect("step 1"),
                    bloom_down_pso: b.bloom_down_pso.expect("step 1"),
                    bloom_up_pso: b.bloom_up_pso.expect("step 1"),
                    bloom_streak_pso: b.bloom_streak_pso.expect("step 1"),
                    post_rs: b.post_rs.expect("step 2"),
                    post_pso: b.post_pso.expect("step 2"),
                    aa_rs: b.aa_rs.expect("step 2"),
                    fxaa_pso: b.fxaa_pso.expect("step 2"),
                    smaa_edge_pso: b.smaa_edge_pso.expect("step 2"),
                    smaa_weight_pso: b.smaa_weight_pso.expect("step 2"),
                    smaa_blend_pso: b.smaa_blend_pso.expect("step 2"),
                    ui_composite_pso: b.ui_composite_pso.expect("step 2"),
                    depth_copy_rs: b.depth_copy_rs.expect("step 2"),
                    depth_copy_pso: b.depth_copy_pso.expect("step 2"),
                    depth_copy_msaa_pso: b.depth_copy_msaa_pso,
                    depth_resolve_msaa_rs: b.depth_resolve_msaa_rs.expect("step 2"),
                    depth_resolve_msaa_pso: b.depth_resolve_msaa_pso,
                    dust_rs: b.dust_rs.expect("step 2"),
                    dust_pso: b.dust_pso.expect("step 2"),
                    pick_rs: b.pick_rs.expect("step 2"),
                    pick_pso: b.pick_pso.expect("step 2"),
                    pencil_rs: b.pencil_rs.expect("step 2"),
                    pencil_pso: b.pencil_pso.expect("step 2"),
                    _screen_quad_vb: screen_quad_vb,
                    _screen_quad_ib: screen_quad_ib,
                    screen_quad_vbv,
                    screen_quad_ibv,
                    _env_dark: env_dark
                        .ok_or_else(|| Dx12Error::Other("env_dark missing".to_owned()))?,
                    _env_light: env_light
                        .ok_or_else(|| Dx12Error::Other("env_light missing".to_owned()))?,
                    _norm_skin: norm_skin
                        .ok_or_else(|| Dx12Error::Other("norm_skin missing".to_owned()))?,
                    _norm_muscle: norm_muscle
                        .ok_or_else(|| Dx12Error::Other("norm_muscle missing".to_owned()))?,
                    _norm_fabric: norm_fabric
                        .ok_or_else(|| Dx12Error::Other("norm_fabric missing".to_owned()))?,
                    _noise_3d: noise_3d
                        .ok_or_else(|| Dx12Error::Other("noise_3d missing".to_owned()))?,
                    targets,
                    out_targets,
                    pick_readback,
                    scene_mesh: None,
                    dynamic_vbs: [None, None],
                    mesh_generation: 0,
                    last_shadow_key: None,
                    taa_parity: 0,
                    taa_valid: false,
                    prev_vp: Mat4::IDENTITY.to_cols_array_2d(),
                    frame_counter: 0,
                    sources: b.compiled.reloadable,
                    last_reload_error: None,
                });
                Ok(StudioInitProgress::Ready)
            }
        }
    }

    /// Creates a full studio native DX12 session with all 21 HLSL SM 5.1 pipelines:
    /// Shadow Map, G-buffer MRT (Grid + Character + Outline), GTAO + Bilateral Blur, SSR,
    /// HDR Compose (Multi-Bounce AO + Contact Shadows + Specular Occlusion + 3D Haze),
    /// OIDN A-Trous Denoiser, MRT TAA, 44-tap Golden-Angle DOF, Karis Bloom + Streak,
    /// Final Cinema Grade (True AgX + RCAS + Split-Toning + Auto-Exposure),
    /// 3-pass LUT-free SMAA 1x / FXAA 3.11, Studio Dust Motes, Diegetic 3D UI, Picking, Overlay.
    pub fn new_studio(
        wh: &impl HasWindowHandle,
        width: u32,
        height: u32,
        sources: StudioPipelineSources<'_>,
        proc_tex: &StudioProceduralTextures<'_>,
    ) -> Result<Self, Dx12Error> {
        let mut s = create_core_session(wh, width, height, sources.overlay_2d)?;
        let compiled = compile_studio_shaders(sources, |_, _, _| {})?;
        s.begin_studio_init(compiled);
        while s.step_studio_init(proc_tex)? != StudioInitProgress::Ready {}
        Ok(s)
    }

    #[must_use]
    pub fn render_resolution(&self) -> [u32; 2] {
        self.studio
            .as_ref()
            .map_or([self.width, self.height], |st| {
                [st.targets.key.rw, st.targets.key.rh]
            })
    }

    #[must_use]
    pub fn last_reload_error(&self) -> Option<&str> {
        self.studio
            .as_ref()
            .and_then(|st| st.last_reload_error.as_deref())
    }

    fn ensure_studio_targets(&mut self, desired: TargetKey) -> Result<(), Dx12Error> {
        let needs_recreate = self
            .studio
            .as_ref()
            .is_some_and(|st| st.targets.key != desired);
        if !needs_recreate {
            return Ok(());
        }
        self.dev.flush_gpu()?;
        let new_targets = create_scaled_targets(
            &self.dev.device,
            &self.rtv_heap,
            &self.dsv_heap,
            &self.srv_heap,
            desired,
        )?;
        if let Some(st) = &mut self.studio {
            st.targets = new_targets;
            st.taa_valid = false;
            st.last_shadow_key = None;
        }
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), Dx12Error> {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return Ok(());
        }
        self.dev.flush_gpu()?;
        for d in &mut self.deferred_releases {
            d.clear();
        }
        let dummy = create_committed_buffer(
            &self.dev.device,
            D3D12_HEAP_TYPE_DEFAULT,
            256,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_COMMON,
        )?;
        self.backbuffers = [dummy.clone(), dummy];
        unsafe {
            self.swapchain.ResizeBuffers(
                FRAME_COUNT as u32,
                w,
                h,
                DXGI_FORMAT_R8G8B8A8_UNORM,
                DXGI_SWAP_CHAIN_FLAG(0),
            )
        }
        .map_err(|e| com_err("ResizeBuffers", e))?;
        self.backbuffers =
            create_backbuffer_rtvs(&self.dev.device, &self.swapchain, &self.rtv_heap)?;
        self.width = w;
        self.height = h;
        self.capture_readback = None;
        self.frame_fences = [0, 0];

        if let Some(st) = &mut self.studio {
            st.out_targets = create_output_targets(
                &self.dev.device,
                &self.rtv_heap,
                &self.dsv_heap,
                &self.srv_heap,
                w,
                h,
                st.msaa_samples,
            )?;
            let key = TargetKey {
                rw: w,
                rh: h,
                ao_w: (w / 2).max(1),
                ao_h: (h / 2).max(1),
                shadow_res: st.targets.key.shadow_res,
                msaa_samples: st.msaa_samples,
            };
            st.targets = create_scaled_targets(
                &self.dev.device,
                &self.rtv_heap,
                &self.dsv_heap,
                &self.srv_heap,
                key,
            )?;
            st.taa_valid = false;
            st.last_shadow_key = None;
        }
        Ok(())
    }

    pub fn upload_scene_mesh(
        &mut self,
        vertices: &[GpuVertex],
        indices: &[u32],
        ranges: Option<SceneLayerRanges>,
    ) -> Result<(), Dx12Error> {
        if self.studio.is_none() {
            return Ok(());
        }
        let frame_idx = unsafe { self.swapchain.GetCurrentBackBufferIndex() } as usize;
        if vertices.is_empty() || indices.is_empty() {
            if let Some(st) = &mut self.studio {
                if let Some(old) = st.scene_mesh.take() {
                    self.deferred_releases[frame_idx].push(old.vb);
                    self.deferred_releases[frame_idx].push(old.ib);
                }
                st.last_shadow_key = None;
            }
            return Ok(());
        }
        let (vb, ib) = upload_two_buffers_sync(
            &mut self.dev,
            vertices,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER,
            indices,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_INDEX_BUFFER,
        )?;
        let vbv = D3D12_VERTEX_BUFFER_VIEW {
            BufferLocation: unsafe { vb.GetGPUVirtualAddress() },
            SizeInBytes: std::mem::size_of_val(vertices) as u32,
            StrideInBytes: std::mem::size_of::<GpuVertex>() as u32,
        };
        let ibv = D3D12_INDEX_BUFFER_VIEW {
            BufferLocation: unsafe { ib.GetGPUVirtualAddress() },
            SizeInBytes: std::mem::size_of_val(indices) as u32,
            Format: DXGI_FORMAT_R32_UINT,
        };
        if let Some(st) = &mut self.studio {
            st.mesh_generation = st.mesh_generation.wrapping_add(1);
            let generation = st.mesh_generation;
            if let Some(old) = st.scene_mesh.replace(GpuMeshBuffers {
                vb,
                ib,
                vbv,
                ibv,
                vertex_count: vertices.len() as u32,
                index_count: indices.len() as u32,
                ranges,
                generation,
            }) {
                self.deferred_releases[frame_idx].push(old.vb);
                self.deferred_releases[frame_idx].push(old.ib);
            }
            st.last_shadow_key = None;
        }
        Ok(())
    }

    /// Per-frame vertex update through one upload buffer per back buffer. Waits
    /// only if the GPU still reads the buffer that comes next.
    /// Topology (index buffer and `vertex_count`) must match the last `upload_scene_mesh`.
    pub fn update_scene_vertices_live(
        &mut self,
        vertices: &[GpuVertex],
    ) -> Result<bool, Dx12Error> {
        let Some(st) = &mut self.studio else {
            return Ok(false);
        };
        let Some(mesh) = &mut st.scene_mesh else {
            return Ok(false);
        };
        if vertices.is_empty() || vertices.len() as u32 != mesh.vertex_count {
            return Ok(false);
        }
        let frame_idx = unsafe { self.swapchain.GetCurrentBackBufferIndex() } as usize;
        self.dev.wait_for(self.frame_fences[frame_idx])?;
        let bytes = bytemuck::cast_slice::<GpuVertex, u8>(vertices);
        let needed = bytes.len();

        let needs_alloc = st.dynamic_vbs[frame_idx]
            .as_ref()
            .is_none_or(|d| d.cap_bytes < needed);
        if needs_alloc {
            let cap = needed.max(4096).next_power_of_two();
            let res = crate::resources::create_committed_buffer(
                &self.dev.device,
                D3D12_HEAP_TYPE_UPLOAD,
                cap as u64,
                D3D12_RESOURCE_FLAG_NONE,
                D3D12_RESOURCE_STATE_GENERIC_READ,
            )?;
            let mut mapped: *mut std::ffi::c_void = std::ptr::null_mut();
            let range = D3D12_RANGE { Begin: 0, End: 0 };
            unsafe { res.Map(0, Some(&range), Some(&mut mapped)) }
                .map_err(|e| crate::device::com_err("Map(dynamic_vb)", e))?;
            if let Some(old) = st.dynamic_vbs[frame_idx].replace(GpuDynamicVb {
                res,
                ptr: mapped.cast::<u8>(),
                cap_bytes: cap,
            }) {
                let res_old = old.res.clone();
                drop(old);
                self.deferred_releases[frame_idx].push(res_old);
            }
        }

        let dyn_vb = st.dynamic_vbs[frame_idx].as_ref().expect("allocated");
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dyn_vb.ptr, needed);
        }
        mesh.vbv = D3D12_VERTEX_BUFFER_VIEW {
            BufferLocation: unsafe { dyn_vb.res.GetGPUVirtualAddress() },
            SizeInBytes: needed as u32,
            StrideInBytes: std::mem::size_of::<GpuVertex>() as u32,
        };
        st.mesh_generation = st.mesh_generation.wrapping_add(1);
        mesh.generation = st.mesh_generation;
        st.last_shadow_key = None;
        Ok(true)
    }

    pub fn update_background_texture(&mut self, width: u32, height: u32, rgba8: &[u8]) {
        self.pending_bg_upload = Some((width.max(1), height.max(1), rgba8.to_vec()));
    }

    /// Replaces the painted character atlas: square, sRGB, finish in alpha.
    pub fn update_painted_atlas(&mut self, size: u32, rgba8: std::sync::Arc<[u8]>) {
        self.pending_paint = Some((size.max(1), rgba8));
    }

    pub fn upload_texture(&mut self, update: OverlayTextureUpdate) {
        if update.texture_id != 0 {
            self.pending_tex_uploads.push(update);
        }
    }

    pub fn free_texture(&mut self, texture_id: u64) {
        if texture_id != 0 {
            self.pending_tex_frees.push(texture_id);
        }
    }

    /// Hot-reloads an HLSL SM 5.1 shader cleanly; preserves the previous PSO on compile error.
    pub fn try_reload_shader(
        &mut self,
        target: ReloadableShader,
        hlsl: &str,
    ) -> Result<(), String> {
        let Some(st) = &mut self.studio else {
            return Err("studio pipelines not initialized".to_owned());
        };
        let device = &self.dev.device;
        let elems = gpu_vertex_input_layout();
        let res = match target {
            ReloadableShader::Grid => (|| {
                let vs = compile_hlsl(hlsl, "vs_main", "vs_5_1", "grid_vs")?;
                let ps = compile_hlsl(hlsl, "ps_main", "ps_5_1", "grid_ps")?;
                let opts = PsoOptions {
                    rtv_formats: &GBUF_RTV_FORMATS,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_ALWAYS,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                st.grid_pso = build_graphics_pso(
                    device,
                    &st.grid_rs,
                    &vs,
                    Some(&ps),
                    &[],
                    opts,
                    "grid_reload",
                )?;
                if st.msaa_samples > 1 {
                    st.grid_msaa_pso = Some(build_graphics_pso(
                        device,
                        &st.grid_rs,
                        &vs,
                        Some(&ps),
                        &[],
                        opts.with_samples(st.msaa_samples),
                        "grid_msaa_reload",
                    )?);
                }
                st.sources.grid = hlsl.to_owned();
                Ok::<(), Dx12Error>(())
            })(),
            ReloadableShader::Character => (|| {
                let vs = compile_hlsl(hlsl, "vs_main", "vs_5_1", "char_vs")?;
                let ps = compile_hlsl(hlsl, "ps_main", "ps_5_1", "char_ps")?;
                let opts = PsoOptions {
                    rtv_formats: &GBUF_RTV_FORMATS,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                st.char_pso = build_graphics_pso(
                    device,
                    &st.char_rs,
                    &vs,
                    Some(&ps),
                    &elems,
                    opts,
                    "char_reload",
                )?;
                if st.msaa_samples > 1 {
                    st.char_msaa_pso = Some(build_graphics_pso(
                        device,
                        &st.char_rs,
                        &vs,
                        Some(&ps),
                        &elems,
                        opts.with_samples(st.msaa_samples),
                        "char_msaa_reload",
                    )?);
                }
                st.sources.character = hlsl.to_owned();
                Ok::<(), Dx12Error>(())
            })(),
            ReloadableShader::Outline => (|| {
                let vs = compile_hlsl(hlsl, "vs_main", "vs_5_1", "outline_vs")?;
                let ps = compile_hlsl(hlsl, "ps_main", "ps_5_1", "outline_ps")?;
                let opts = PsoOptions {
                    rtv_formats: &GBUF_RTV_FORMATS,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_FRONT,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                st.outline_pso = build_graphics_pso(
                    device,
                    &st.outline_rs,
                    &vs,
                    Some(&ps),
                    &elems,
                    opts,
                    "outline_reload",
                )?;
                if st.msaa_samples > 1 {
                    st.outline_msaa_pso = Some(build_graphics_pso(
                        device,
                        &st.outline_rs,
                        &vs,
                        Some(&ps),
                        &elems,
                        opts.with_samples(st.msaa_samples),
                        "outline_msaa_reload",
                    )?);
                }
                st.sources.outline = hlsl.to_owned();
                Ok::<(), Dx12Error>(())
            })(),
            ReloadableShader::Diegetic => (|| {
                let vs = compile_hlsl(hlsl, "vs_main", "vs_5_1", "diegetic_vs")?;
                let ps = compile_hlsl(hlsl, "ps_main", "ps_5_1", "diegetic_ps")?;
                let solid_opts = PsoOptions {
                    rtv_formats: &UNORM_FMT,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: true,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_BACK,
                    front_ccw: true,
                    blend: BlendMode::Opaque,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let screen_opts = PsoOptions {
                    rtv_formats: &UNORM_FMT,
                    dsv_format: DXGI_FORMAT_D32_FLOAT,
                    depth_enable: true,
                    depth_write: false,
                    depth_func: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                    cull_mode: D3D12_CULL_MODE_NONE,
                    front_ccw: true,
                    blend: BlendMode::Alpha,
                    depth_bias: 0,
                    slope_bias: 0.0,
                    sample_count: 1,
                };
                let solid = build_graphics_pso(
                    device,
                    &st.diegetic_rs,
                    &vs,
                    Some(&ps),
                    &elems,
                    solid_opts,
                    "diegetic_solid_reload",
                )?;
                let screen = build_graphics_pso(
                    device,
                    &st.diegetic_rs,
                    &vs,
                    Some(&ps),
                    &elems,
                    screen_opts,
                    "diegetic_screen_reload",
                )?;
                if st.msaa_samples > 1 {
                    st.diegetic_solid_msaa_pso = Some(build_graphics_pso(
                        device,
                        &st.diegetic_rs,
                        &vs,
                        Some(&ps),
                        &elems,
                        solid_opts.with_samples(st.msaa_samples),
                        "diegetic_solid_msaa_reload",
                    )?);
                    st.diegetic_screen_msaa_pso = Some(build_graphics_pso(
                        device,
                        &st.diegetic_rs,
                        &vs,
                        Some(&ps),
                        &elems,
                        PsoOptions {
                            blend: BlendMode::PremultipliedAlpha,
                            sample_count: st.msaa_samples,
                            ..screen_opts
                        },
                        "diegetic_screen_msaa_reload",
                    )?);
                }
                st.diegetic_solid_pso = solid;
                st.diegetic_screen_pso = screen;
                st.sources.diegetic = hlsl.to_owned();
                Ok::<(), Dx12Error>(())
            })(),
            ReloadableShader::PostProcess => (|| {
                let vs = compile_hlsl(hlsl, "vs_main", "vs_5_1", "post_vs")?;
                let ps = compile_hlsl(hlsl, "ps_main", "ps_5_1", "post_ps")?;
                st.post_pso = build_graphics_pso(
                    device,
                    &st.post_rs,
                    &vs,
                    Some(&ps),
                    &[],
                    fullscreen_pso_opts(&UNORM_FMT),
                    "post_reload",
                )?;
                st.sources.post = hlsl.to_owned();
                Ok::<(), Dx12Error>(())
            })(),
        };
        match res {
            Ok(()) => {
                st.last_reload_error = None;
                Ok(())
            }
            Err(e) => {
                let msg = e.to_string();
                st.last_reload_error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    fn flush_pending_textures(&mut self, frame_idx: usize) -> Result<(), Dx12Error> {
        let frees = std::mem::take(&mut self.pending_tex_frees);
        for id in frees {
            if let Some(entry) = self.tex_map.remove(&id) {
                self.free_srv_slots.push(entry.slot);
                self.deferred_releases[frame_idx].push(entry._resource);
            }
        }
        if let Some((bw, bh, rgba)) = self.pending_bg_upload.take() {
            let (tex, stage) = upload_rgba8_texture_on_cmd(
                &self.dev.device,
                &self.cmd_list,
                bw,
                bh,
                &rgba,
                DXGI_FORMAT_R8G8B8A8_UNORM,
                self.srv_heap.cpu_handle(SRV_BG),
            )?;
            let old = std::mem::replace(&mut self.bg_tex, tex);
            self.deferred_releases[frame_idx].push(old);
            self.deferred_releases[frame_idx].push(stage);
        }
        if let Some((size, rgba)) = self.pending_paint.take() {
            let slot = SRV_PAINT[usize::from(self.paint_slot == SRV_PAINT[0])];
            let (tex, stage) = upload_painted_atlas_on_cmd(
                &self.dev.device,
                &self.cmd_list,
                size,
                &rgba,
                self.srv_heap.cpu_handle(slot),
            )?;
            self.paint_slot = slot;
            self.deferred_releases[frame_idx].extend(self.paint_tex.replace(tex));
            self.deferred_releases[frame_idx].push(stage);
        }
        let uploads = std::mem::take(&mut self.pending_tex_uploads);
        for up in uploads {
            if up.texture_id == 0 {
                continue;
            }
            let slot = if let Some(existing) = self.tex_map.get(&up.texture_id) {
                existing.slot
            } else if let Some(free) = self.free_srv_slots.pop() {
                free
            } else {
                warn!(
                    tex_id = up.texture_id,
                    "SRV heap exhausted, skipping texture"
                );
                continue;
            };
            let (tex, stage) = if up.width >= 64 && up.height >= 64 {
                upload_rgba8_mipmapped_on_cmd(
                    &self.dev.device,
                    &self.cmd_list,
                    up.width,
                    up.height,
                    &up.rgba8,
                    self.srv_heap.cpu_handle(slot),
                    4,
                )?
            } else {
                upload_rgba8_texture_on_cmd(
                    &self.dev.device,
                    &self.cmd_list,
                    up.width,
                    up.height,
                    &up.rgba8,
                    DXGI_FORMAT_R8G8B8A8_UNORM,
                    self.srv_heap.cpu_handle(slot),
                )?
            };
            if let Some(old) = self.tex_map.insert(
                up.texture_id,
                TexEntry {
                    slot,
                    _resource: tex,
                },
            ) {
                self.deferred_releases[frame_idx].push(old._resource);
            }
            self.deferred_releases[frame_idx].push(stage);
        }
        Ok(())
    }

    fn record_overlay_batch(
        &mut self,
        frame_idx: usize,
        batch: &OverlayDrawBatch,
    ) -> Result<(), Dx12Error> {
        if batch.cmds.is_empty() || batch.vertices.is_empty() || batch.indices.is_empty() {
            return Ok(());
        }
        let v_bytes = cast_slice::<OverlayVertex, u8>(&batch.vertices);
        let i_bytes = cast_slice::<u32, u8>(&batch.indices);
        let (_, v_gpu) = self.upload_arenas[frame_idx].alloc_bytes(v_bytes, 16)?;
        let (_, i_gpu) = self.upload_arenas[frame_idx].alloc_bytes(i_bytes, 4)?;
        let cb_gpu = self.upload_arenas[frame_idx].alloc_cbv(&OverlayCb {
            screen_size: [self.width as f32, self.height as f32, 0.0, 0.0],
        })?;
        let vbv = D3D12_VERTEX_BUFFER_VIEW {
            BufferLocation: v_gpu,
            SizeInBytes: v_bytes.len() as u32,
            StrideInBytes: std::mem::size_of::<OverlayVertex>() as u32,
        };
        let ibv = D3D12_INDEX_BUFFER_VIEW {
            BufferLocation: i_gpu,
            SizeInBytes: i_bytes.len() as u32,
            Format: DXGI_FORMAT_R32_UINT,
        };
        let cmd = &self.cmd_list;
        let (vp, _) = viewport_rect(self.width, self.height);
        unsafe {
            cmd.RSSetViewports(&[vp]);
            cmd.SetGraphicsRootSignature(&self.overlay_rs);
            cmd.SetPipelineState(&self.overlay_pso);
            cmd.SetGraphicsRootConstantBufferView(0, cb_gpu);
            cmd.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            cmd.IASetVertexBuffers(0, Some(&[vbv]));
            cmd.IASetIndexBuffer(Some(&ibv));
        }
        for c in &batch.cmds {
            if c.index_count == 0 {
                continue;
            }
            let srv_slot = if c.texture_id == 0 {
                SRV_WHITE
            } else {
                self.tex_map
                    .get(&c.texture_id)
                    .map_or(SRV_WHITE, |e| e.slot)
            };
            let sc = RECT {
                left: c.scissor_px[0].min(self.width) as i32,
                top: c.scissor_px[1].min(self.height) as i32,
                right: c.scissor_px[2].min(self.width) as i32,
                bottom: c.scissor_px[3].min(self.height) as i32,
            };
            if sc.right <= sc.left || sc.bottom <= sc.top {
                continue;
            }
            unsafe {
                cmd.RSSetScissorRects(&[sc]);
                cmd.SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(srv_slot));
                cmd.DrawIndexedInstanced(c.index_count, 1, c.index_offset, 0, 0);
            }
        }
        Ok(())
    }

    fn begin_frame(&mut self) -> Result<usize, Dx12Error> {
        let frame_idx = unsafe { self.swapchain.GetCurrentBackBufferIndex() } as usize;
        self.dev.wait_for(self.frame_fences[frame_idx])?;
        self.deferred_releases[frame_idx].clear();
        self.upload_arenas[frame_idx].reset();
        unsafe { self.cmd_allocs[frame_idx].Reset() }
            .map_err(|e| com_err("CommandAllocator::Reset", e))?;
        unsafe { self.cmd_list.Reset(&self.cmd_allocs[frame_idx], None) }
            .map_err(|e| com_err("CommandList::Reset", e))?;
        let heaps = [Some(self.srv_heap.heap.clone())];
        unsafe { self.cmd_list.SetDescriptorHeaps(&heaps) };
        Ok(frame_idx)
    }

    fn finish_and_present(&mut self, frame_idx: usize, present_sync: u32) -> Result<(), Dx12Error> {
        unsafe { self.cmd_list.Close() }.map_err(|e| com_err("CommandList::Close", e))?;
        let list: ID3D12CommandList = self
            .cmd_list
            .cast()
            .map_err(|e| com_err("cast ID3D12CommandList", e))?;
        unsafe { self.dev.queue.ExecuteCommandLists(&[Some(list)]) };
        let hr = unsafe { self.swapchain.Present(present_sync, DXGI_PRESENT(0)) };
        if hr.is_err() {
            return Err(Dx12Error::Other(format!("DXGI Present failed: {hr:?}")));
        }
        let val = self.dev.signal()?;
        self.frame_fences[frame_idx] = val;
        Ok(())
    }

    /// Renders a clean 2D overlay frame (`studio-testbench` controller window).
    pub fn render_ui_only_frame(
        &mut self,
        clear_rgba: [f32; 4],
        overlay: &OverlayDrawBatch,
    ) -> Result<(), Dx12Error> {
        for &tid in &overlay.freed_textures {
            self.free_texture(tid);
        }
        for up in &overlay.texture_updates {
            self.upload_texture(up.clone());
        }
        let frame_idx = self.begin_frame()?;
        self.flush_pending_textures(frame_idx)?;
        let bb = self.backbuffers[frame_idx].clone();
        let rtv = self.rtv_heap.cpu_handle(RTV_BACK_0 + frame_idx as u32);
        record_barriers(
            &self.cmd_list,
            &mut [transition_barrier(
                &bb,
                D3D12_RESOURCE_STATE_PRESENT,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )],
        );
        unsafe {
            self.cmd_list.OMSetRenderTargets(1, Some(&rtv), false, None);
            self.cmd_list.ClearRenderTargetView(rtv, &clear_rgba, None);
        }
        self.record_overlay_batch(frame_idx, overlay)?;
        record_barriers(
            &self.cmd_list,
            &mut [transition_barrier(
                &bb,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_PRESENT,
            )],
        );
        self.finish_and_present(frame_idx, 1)
    }

    /// Renders the full 14-pass native DX12 studio frame and optionally returns picked `part_id`.
    pub fn render_studio_frame(
        &mut self,
        params: &StudioFrameParams<'_>,
    ) -> Result<Option<u32>, Dx12Error> {
        if let Some(ov) = params.overlay {
            for &tid in &ov.freed_textures {
                self.free_texture(tid);
            }
            for up in &ov.texture_updates {
                self.upload_texture(up.clone());
            }
        }

        // Dynamic render scale & shadow map resolution driven by QualityPreset
        let scale = params.render_scale.clamp(0.5, 1.5);
        let rw = ((self.width as f32) * scale).round().max(1.0) as u32;
        let rh = ((self.height as f32) * scale).round().max(1.0) as u32;
        let ao_scale = params.gtao_scale.clamp(0.5, 1.0);
        let ao_w = ((rw as f32) * ao_scale).round().max(1.0) as u32;
        let ao_h = ((rh as f32) * ao_scale).round().max(1.0) as u32;
        let shadow_res = params.shadow_resolution.clamp(512, 4096);
        let msaa_samples = self.studio.as_ref().map_or(1, |st| st.msaa_samples);
        self.ensure_studio_targets(TargetKey {
            rw,
            rh,
            ao_w,
            ao_h,
            shadow_res,
            msaa_samples,
        })?;

        let frame_idx = self.begin_frame()?;
        self.flush_pending_textures(frame_idx)?;

        let out_w = self.width;
        let out_h = self.height;
        let half_w = (rw / 2).max(1);
        let half_h = (rh / 2).max(1);
        let (full_vp, full_sc) = viewport_rect(rw, rh);
        let (out_vp, out_sc) = viewport_rect(out_w, out_h);
        let (ao_vp, ao_sc) = viewport_rect(ao_w, ao_h);
        let (half_vp, half_sc) = viewport_rect(half_w, half_h);
        let (sh_vp, sh_sc) = viewport_rect(shadow_res, shadow_res);

        let bb = self.backbuffers[frame_idx].clone();
        let bb_rtv = self.rtv_heap.cpu_handle(RTV_BACK_0 + frame_idx as u32);
        let shadow_dsv = self.dsv_heap.cpu_handle(DSV_SHADOW);
        let scene_dsv = self.dsv_heap.cpu_handle(DSV_SCENE);
        let ui_depth_dsv = self.dsv_heap.cpu_handle(DSV_UI_DEPTH);

        let mut do_pick = None;
        let st = self
            .studio
            .as_ref()
            .ok_or_else(|| Dx12Error::Other("studio pipelines missing".to_owned()))?;
        let frame_num = st.frame_counter;
        let taa_read = st.taa_parity;
        let taa_write = 1 - taa_read;
        let taa_reset = params.reset_temporal || !st.taa_valid;
        let prev_vp = st.prev_vp;

        let shadow_tex = st.targets.shadow_tex.clone();
        let hdr_tex = st.targets.hdr_tex.clone();
        let gbuf_n_tex = st.targets.gbuf_normal_tex.clone();
        let gbuf_a_tex = st.targets.gbuf_albedo_tex.clone();
        let depth_tex = st.targets.depth_tex.clone();
        let gtao_raw_tex = st.targets.gtao_raw_tex.clone();
        let gtao_blur_tex = st.targets.gtao_blur_tex.clone();
        let ssr_tex = st.targets.ssr_tex.clone();
        let compose_tex = st.targets.compose_tex.clone();
        let oidn_a_tex = st.targets.oidn_a_tex.clone();
        let oidn_b_tex = st.targets.oidn_b_tex.clone();
        let taa_h_write = st.targets.taa_hist[taa_write].clone();
        let taa_d_write = st.targets.taa_depth[taa_write].clone();
        let coc_tex = st.targets.coc_tex.clone();
        let dof_tex = st.targets.dof_tex.clone();
        let streak_tmp = st.targets.streak_tmp.clone();
        let streak_out = st.targets.streak_out.clone();
        let streak_w = st.targets.streak_w;
        let streak_h = st.targets.streak_h;
        let pick_tex = st.targets.pick_tex.clone();
        let pick_rb = st.pick_readback.clone();
        let ldr_tmp = st.out_targets.ldr_tmp.clone();
        let smaa_edge = st.out_targets.smaa_edge.clone();
        let smaa_weight = st.out_targets.smaa_weight.clone();
        let ui_depth_tex = st.out_targets.ui_depth_tex.clone();
        let bloom_down_clones: Vec<(ID3D12Resource, u32, u32)> = st
            .targets
            .bloom_down
            .iter()
            .map(|(r, w, h)| (r.clone(), *w, *h))
            .collect();
        let bloom_up_clones: Vec<(ID3D12Resource, u32, u32)> = st
            .targets
            .bloom_up
            .iter()
            .map(|(r, w, h)| (r.clone(), *w, *h))
            .collect();

        let shadow_mat = build_shadow_matrix(
            [
                params.material.light_dir_azimuth[0],
                params.material.light_dir_azimuth[1],
                params.material.light_dir_azimuth[2],
            ],
            params.stage_half_extent_m,
        );
        let mat_flags = params.material.flags_fx[0].max(0.0).round() as u32;
        let is_triad = (mat_flags & MAT_FLAG_TRIAD_MODE) != 0;
        let show_xray = (mat_flags & 1) != 0;
        let reduced_motion = (mat_flags & MAT_FLAG_REDUCED_MOTION) != 0;
        let aa_mode = params.post.viewport_inv[2].round() as u32; // 0=SMAA, 1=TAA, 2=FXAA, 3=Off
        let use_taa = aa_mode == 1 && params.ortho_views.is_none();
        let peeler = params.material.render_params[0].clamp(0.0, 1.0);
        let is_anime = params.material.render_params[3] >= 0.5;
        let outline_px = params.material.render_params[2];

        let layers = LayerView::new(peeler, is_triad, show_xray, params.material.flags_fx[2]);
        // In a cutaway the outer shell must not cast a solid shadow over the
        // exposed anatomy. The ground still receives the inner silhouette.
        let shadow_mask = layers.left;
        let outline_mask = if is_anime && outline_px > 0.05 {
            (layers.left | layers.right) & (LAYER_BIT_SKIN_OUT | LAYER_BIT_HAIR_CLOTH)
        } else {
            0
        };
        let use_scene_msaa = st.msaa_samples > 1
            && st.targets.msaa.is_some()
            && st.grid_msaa_pso.is_some()
            && st.char_msaa_pso.is_some()
            && st.outline_msaa_pso.is_some()
            && st.depth_resolve_msaa_pso.is_some()
            && (aa_mode == 0 || aa_mode == 1)
            && params.render_scale >= 0.90;
        let use_ui_msaa = st.msaa_samples > 1
            && st.out_targets.ui_msaa.is_some()
            && st.diegetic_solid_msaa_pso.is_some()
            && st.diegetic_screen_msaa_pso.is_some()
            && st.depth_copy_msaa_pso.is_some()
            && aa_mode != 3;

        let cur_shadow_key = ShadowCacheKey {
            mesh_gen: st.scene_mesh.as_ref().map_or(0, |m| m.generation),
            light_dir_bits: [
                params.material.light_dir_azimuth[0].to_bits(),
                params.material.light_dir_azimuth[1].to_bits(),
                params.material.light_dir_azimuth[2].to_bits(),
            ],
            stage_half_bits: params.stage_half_extent_m.to_bits(),
            shadow_res,
            shadow_mask,
            shadow_enabled: params.shadow_enabled,
        };
        let mut shadow_updated_key: Option<ShadowCacheKey> = None;

        let view_m = Mat4::from_cols_array_2d(&params.view_matrix);
        let ldir_world = Vec3::new(
            params.material.light_dir_azimuth[0],
            params.material.light_dir_azimuth[1],
            params.material.light_dir_azimuth[2],
        )
        .normalize_or_zero();
        let ldir_view = (view_m * Vec4::from((ldir_world, 0.0)))
            .truncate()
            .normalize_or_zero();

        let cam_scene_cb = self.upload_arenas[frame_idx].alloc_cbv(params.camera)?;
        let cam_ui_cb = self.upload_arenas[frame_idx].alloc_cbv(params.unjittered_camera)?;
        let grid_cb = self.upload_arenas[frame_idx].alloc_cbv(params.grid)?;
        let mat_cb = self.upload_arenas[frame_idx].alloc_cbv(params.material)?;
        let face_detail_cb = self.upload_arenas[frame_idx].alloc_cbv(params.face_detail)?;
        let view_extra_cb = self.upload_arenas[frame_idx].alloc_cbv(&ViewExtraCb {
            view_mat: params.view_matrix,
            detail_params: [
                if params.normal_maps_enabled { 1.0 } else { 0.0 },
                params.skin_smoothness,
                if params.is_light_theme { 1.0 } else { 0.0 },
                0.0,
            ],
        })?;
        let shadow_depth_cb = self.upload_arenas[frame_idx].alloc_cbv(&ShadowCb {
            shadow_view_proj: shadow_mat,
            params: [
                params.material.render_params[0],
                if is_triad { 1.0 } else { 0.0 },
                0.0,
                0.0,
            ],
        })?;
        let shadow_sample_cb = self.upload_arenas[frame_idx].alloc_cbv(&ShadowCb {
            shadow_view_proj: shadow_mat,
            params: [
                1.0 / (shadow_res as f32),
                0.0014,
                if params.shadow_enabled { 1.0 } else { 0.0 },
                if params.is_light_theme { 1.0 } else { 0.0 },
            ],
        })?;
        let gtao_cb = self.upload_arenas[frame_idx].alloc_cbv(&GtaoCb {
            inv_proj: params.inv_proj_matrix,
            px_scale_radius_frame: [
                1.0 / (ao_w as f32),
                1.0 / (ao_h as f32),
                0.38,
                if reduced_motion {
                    0.0
                } else {
                    frame_num as f32
                },
            ],
            slices_steps_str_near: [
                params.gtao_slices as f32,
                params.gtao_steps as f32,
                params.proj_scale,
                params.near_z,
            ],
            far_strength_pad: [params.far_z, params.ssao_strength, 0.0, 0.0],
        })?;
        let ssr_cb = self.upload_arenas[frame_idx].alloc_cbv(&SsrComposeCb {
            proj: params.proj_matrix,
            inv_proj: params.inv_proj_matrix,
            light_dir_view_frame: [ldir_view.x, ldir_view.y, ldir_view.z, frame_num as f32],
            near_far_ao_contact: [
                params.near_z,
                params.far_z,
                params.ssao_strength,
                params.contact_strength,
            ],
            steps_params: [
                params.ssr_steps as f32,
                params.ssr_binary_steps as f32,
                params.contact_steps as f32,
                params.ssr_max_roughness,
            ],
            strengths_params: [
                params.ssr_strength,
                1.0,
                params.rim_haze_strength,
                params.camera.camera_pos_time[3],
            ],
            accent_color: [
                params.material.accent_color[0],
                params.material.accent_color[1],
                params.material.accent_color[2],
                if params.is_light_theme { 1.0 } else { 0.0 },
            ],
        })?;

        if let Some(ortho_views) = params.ortho_views {
            // Stage 1 4-view pencil drafting directly to swapchain
            let ui_dsv_match = if rw == out_w && rh == out_h {
                scene_dsv
            } else {
                ui_depth_dsv
            };
            let depth_res = if rw == out_w && rh == out_h {
                &depth_tex
            } else {
                &ui_depth_tex
            };
            let mut bars = vec![transition_barrier(
                &bb,
                D3D12_RESOURCE_STATE_PRESENT,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )];
            if rw == out_w && rh == out_h {
                bars.push(transition_barrier(
                    depth_res,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_DEPTH_WRITE,
                ));
            }
            record_barriers(&self.cmd_list, &mut bars);
            let bg = params.material.skin_base;
            unsafe {
                self.cmd_list
                    .OMSetRenderTargets(1, Some(&bb_rtv), false, Some(&ui_dsv_match));
                self.cmd_list.ClearRenderTargetView(bb_rtv, &bg, None);
                self.cmd_list.ClearDepthStencilView(
                    ui_dsv_match,
                    D3D12_CLEAR_FLAG_DEPTH,
                    1.0,
                    0,
                    None,
                );
                self.cmd_list.SetGraphicsRootSignature(&st.pencil_rs);
                self.cmd_list.SetPipelineState(&st.pencil_pso);
                self.cmd_list.SetGraphicsRootConstantBufferView(1, mat_cb);
                self.cmd_list
                    .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            }
            let hw = (out_w as f32) * 0.5;
            let hh = (out_h as f32) * 0.5;
            let rects = [
                (0.0, 0.0, hw, hh),
                (hw, 0.0, hw, hh),
                (0.0, hh, hw, hh),
                (hw, hh, hw, hh),
            ];
            if let Some(mesh) = &st.scene_mesh {
                for (i, ov) in ortho_views.iter().enumerate() {
                    let ocb = self.upload_arenas[frame_idx].alloc_cbv(ov)?;
                    let (vx, vy, vw, vh) = rects[i];
                    let vp = D3D12_VIEWPORT {
                        TopLeftX: vx,
                        TopLeftY: vy,
                        Width: vw,
                        Height: vh,
                        MinDepth: 0.0,
                        MaxDepth: 1.0,
                    };
                    let sc = RECT {
                        left: vx as i32,
                        top: vy as i32,
                        right: (vx + vw) as i32,
                        bottom: (vy + vh) as i32,
                    };
                    unsafe {
                        self.cmd_list.RSSetViewports(&[vp]);
                        self.cmd_list.RSSetScissorRects(&[sc]);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, ocb);
                        self.cmd_list.IASetVertexBuffers(0, Some(&[mesh.vbv]));
                        self.cmd_list.IASetIndexBuffer(Some(&mesh.ibv));
                        self.cmd_list
                            .DrawIndexedInstanced(mesh.index_count, 1, 0, 0, 0);
                    }
                }
            }
            if rw == out_w && rh == out_h {
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        depth_res,
                        D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    )],
                );
            }
        } else {
            // === Pass 1: Dynamic Directional Shadow Map (Cached when mesh/light/layers unchanged) ===
            let shadow_cache_hit = st.last_shadow_key == Some(cur_shadow_key);
            if !shadow_cache_hit {
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &shadow_tex,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_DEPTH_WRITE,
                    )],
                );
                unsafe {
                    self.cmd_list.RSSetViewports(&[sh_vp]);
                    self.cmd_list.RSSetScissorRects(&[sh_sc]);
                    self.cmd_list
                        .OMSetRenderTargets(0, None, false, Some(&shadow_dsv));
                    self.cmd_list.ClearDepthStencilView(
                        shadow_dsv,
                        D3D12_CLEAR_FLAG_DEPTH,
                        1.0,
                        0,
                        None,
                    );
                }
                if params.shadow_enabled {
                    if let Some(mesh) = &st.scene_mesh {
                        unsafe {
                            self.cmd_list.SetGraphicsRootSignature(&st.shadow_rs);
                            self.cmd_list.SetPipelineState(&st.shadow_pso);
                            self.cmd_list
                                .SetGraphicsRootConstantBufferView(0, shadow_depth_cb);
                            self.cmd_list
                                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                            self.cmd_list.IASetVertexBuffers(0, Some(&[mesh.vbv]));
                            self.cmd_list.IASetIndexBuffer(Some(&mesh.ibv));
                        }
                        draw_scene_ranges(&self.cmd_list, mesh, shadow_mask);
                    }
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &shadow_tex,
                        D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    )],
                );
                shadow_updated_key = Some(cur_shadow_key);
            }

            // === Pass 2: G-Buffer + HDR Scene (3 MRTs + Depth, optional Hardware 4× MSAA) ===
            let env_srv = if params.is_light_theme {
                SRV_ENV_LIGHT
            } else {
                SRV_ENV_DARK
            };
            if use_scene_msaa {
                let ms = st.targets.msaa.as_ref().expect("checked");
                let ms_hdr = ms.hdr.clone();
                let ms_n = ms.gbuf_normal.clone();
                let ms_a = ms.gbuf_albedo.clone();
                let ms_d = ms.depth.clone();
                let ms_dsv = self.dsv_heap.cpu_handle(DSV_SCENE_MS);
                let ms_mrts = [
                    self.rtv_heap.cpu_handle(RTV_HDR_MS),
                    self.rtv_heap.cpu_handle(RTV_GBUF_NORMAL_MS),
                    self.rtv_heap.cpu_handle(RTV_GBUF_ALBEDO_MS),
                ];
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &ms_hdr,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &ms_n,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &ms_a,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &ms_d,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        ),
                    ],
                );
                unsafe {
                    self.cmd_list.RSSetViewports(&[full_vp]);
                    self.cmd_list.RSSetScissorRects(&[full_sc]);
                    self.cmd_list.OMSetRenderTargets(
                        3,
                        Some(ms_mrts.as_ptr()),
                        false,
                        Some(&ms_dsv),
                    );
                    self.cmd_list
                        .ClearRenderTargetView(ms_mrts[0], &[0.0, 0.0, 0.0, 1.0], None);
                    self.cmd_list
                        .ClearRenderTargetView(ms_mrts[1], &[0.5, 0.5, 1.0, 1.0], None);
                    self.cmd_list
                        .ClearRenderTargetView(ms_mrts[2], &[0.0, 0.0, 0.0, 1.0], None);
                    self.cmd_list.ClearDepthStencilView(
                        ms_dsv,
                        D3D12_CLEAR_FLAG_DEPTH,
                        1.0,
                        0,
                        None,
                    );

                    // 2a. Spatial Grid (4× MSAA)
                    self.cmd_list.SetGraphicsRootSignature(&st.grid_rs);
                    self.cmd_list
                        .SetPipelineState(st.grid_msaa_pso.as_ref().expect("checked"));
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(0, cam_scene_cb);
                    self.cmd_list.SetGraphicsRootConstantBufferView(1, grid_cb);
                    self.cmd_list.SetGraphicsRootConstantBufferView(2, mat_cb);
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(3, shadow_sample_cb);
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(4, view_extra_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(5, self.srv_heap.gpu_handle(SRV_BG));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(6, self.srv_heap.gpu_handle(SRV_SHADOW));
                    self.cmd_list
                        .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                if let Some(mesh) = &st.scene_mesh {
                    unsafe {
                        // 2b. Character PBR/NPR (4× MSAA, Early-Z enabled)
                        self.cmd_list.SetGraphicsRootSignature(&st.char_rs);
                        self.cmd_list
                            .SetPipelineState(st.char_msaa_pso.as_ref().expect("checked"));
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(0, cam_scene_cb);
                        self.cmd_list.SetGraphicsRootConstantBufferView(1, mat_cb);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(2, shadow_sample_cb);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(3, view_extra_cb);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(4, face_detail_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            5,
                            self.srv_heap.gpu_handle(SRV_SHADOW),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(6, self.srv_heap.gpu_handle(env_srv));
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            7,
                            self.srv_heap.gpu_handle(SRV_NORM_SKIN),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            8,
                            self.srv_heap.gpu_handle(SRV_NORM_MUSCLE),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            9,
                            self.srv_heap.gpu_handle(SRV_NORM_FABRIC),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            10,
                            self.srv_heap.gpu_handle(self.paint_slot),
                        );
                        self.cmd_list.IASetVertexBuffers(0, Some(&[mesh.vbv]));
                        self.cmd_list.IASetIndexBuffer(Some(&mesh.ibv));
                    }
                    layers.draw(&self.cmd_list, mesh, full_sc, u8::MAX);

                    // 2c. Inverted-hull Anime outline (4× MSAA, layer-culled)
                    if outline_mask != 0 {
                        unsafe {
                            self.cmd_list.SetGraphicsRootSignature(&st.outline_rs);
                            self.cmd_list
                                .SetPipelineState(st.outline_msaa_pso.as_ref().expect("checked"));
                            self.cmd_list
                                .SetGraphicsRootConstantBufferView(0, cam_scene_cb);
                            self.cmd_list.SetGraphicsRootConstantBufferView(1, mat_cb);
                        }
                        layers.draw(&self.cmd_list, mesh, full_sc, outline_mask);
                    }
                }

                // Hardware ResolveSubresource (3 color MRTs) + Conservative Min-Depth Resolve
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &ms_hdr,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                        ),
                        transition_barrier(
                            &ms_n,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                        ),
                        transition_barrier(
                            &ms_a,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                        ),
                        transition_barrier(
                            &hdr_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                        ),
                        transition_barrier(
                            &gbuf_n_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                        ),
                        transition_barrier(
                            &gbuf_a_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                        ),
                        transition_barrier(
                            &ms_d,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &depth_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        ),
                    ],
                );
                let dr_cb = self.upload_arenas[frame_idx].alloc_cbv(&AaCb {
                    px_pad: [rw as f32, rh as f32, 0.0, 0.0],
                })?;
                unsafe {
                    self.cmd_list.ResolveSubresource(
                        &hdr_tex,
                        0,
                        &ms_hdr,
                        0,
                        DXGI_FORMAT_R16G16B16A16_FLOAT,
                    );
                    self.cmd_list.ResolveSubresource(
                        &gbuf_n_tex,
                        0,
                        &ms_n,
                        0,
                        DXGI_FORMAT_R16G16B16A16_FLOAT,
                    );
                    self.cmd_list.ResolveSubresource(
                        &gbuf_a_tex,
                        0,
                        &ms_a,
                        0,
                        DXGI_FORMAT_R8G8B8A8_UNORM,
                    );
                    self.cmd_list.RSSetViewports(&[full_vp]);
                    self.cmd_list.RSSetScissorRects(&[full_sc]);
                    self.cmd_list
                        .OMSetRenderTargets(0, None, false, Some(&scene_dsv));
                    self.cmd_list
                        .SetGraphicsRootSignature(&st.depth_resolve_msaa_rs);
                    self.cmd_list
                        .SetPipelineState(st.depth_resolve_msaa_pso.as_ref().expect("checked"));
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, dr_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_DEPTH_MS));
                    self.cmd_list
                        .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &depth_tex,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &hdr_tex,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &gbuf_n_tex,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &gbuf_a_tex,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                    ],
                );
            } else {
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &hdr_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &gbuf_n_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &gbuf_a_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &depth_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        ),
                    ],
                );
                let mrts = [
                    self.rtv_heap.cpu_handle(RTV_HDR),
                    self.rtv_heap.cpu_handle(RTV_GBUF_NORMAL),
                    self.rtv_heap.cpu_handle(RTV_GBUF_ALBEDO),
                ];
                unsafe {
                    self.cmd_list.RSSetViewports(&[full_vp]);
                    self.cmd_list.RSSetScissorRects(&[full_sc]);
                    self.cmd_list.OMSetRenderTargets(
                        3,
                        Some(mrts.as_ptr()),
                        false,
                        Some(&scene_dsv),
                    );
                    self.cmd_list
                        .ClearRenderTargetView(mrts[0], &[0.0, 0.0, 0.0, 1.0], None);
                    self.cmd_list
                        .ClearRenderTargetView(mrts[1], &[0.5, 0.5, 1.0, 1.0], None);
                    self.cmd_list
                        .ClearRenderTargetView(mrts[2], &[0.0, 0.0, 0.0, 1.0], None);
                    self.cmd_list.ClearDepthStencilView(
                        scene_dsv,
                        D3D12_CLEAR_FLAG_DEPTH,
                        1.0,
                        0,
                        None,
                    );

                    // 2a. Spatial Grid (1×)
                    self.cmd_list.SetGraphicsRootSignature(&st.grid_rs);
                    self.cmd_list.SetPipelineState(&st.grid_pso);
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(0, cam_scene_cb);
                    self.cmd_list.SetGraphicsRootConstantBufferView(1, grid_cb);
                    self.cmd_list.SetGraphicsRootConstantBufferView(2, mat_cb);
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(3, shadow_sample_cb);
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(4, view_extra_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(5, self.srv_heap.gpu_handle(SRV_BG));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(6, self.srv_heap.gpu_handle(SRV_SHADOW));
                    self.cmd_list
                        .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }

                if let Some(mesh) = &st.scene_mesh {
                    unsafe {
                        // 2b. Real sculpted character + PMREM Cube + Sobel micro-normals (1×, Early-Z enabled)
                        self.cmd_list.SetGraphicsRootSignature(&st.char_rs);
                        self.cmd_list.SetPipelineState(&st.char_pso);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(0, cam_scene_cb);
                        self.cmd_list.SetGraphicsRootConstantBufferView(1, mat_cb);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(2, shadow_sample_cb);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(3, view_extra_cb);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(4, face_detail_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            5,
                            self.srv_heap.gpu_handle(SRV_SHADOW),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(6, self.srv_heap.gpu_handle(env_srv));
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            7,
                            self.srv_heap.gpu_handle(SRV_NORM_SKIN),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            8,
                            self.srv_heap.gpu_handle(SRV_NORM_MUSCLE),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            9,
                            self.srv_heap.gpu_handle(SRV_NORM_FABRIC),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            10,
                            self.srv_heap.gpu_handle(self.paint_slot),
                        );
                        self.cmd_list.IASetVertexBuffers(0, Some(&[mesh.vbv]));
                        self.cmd_list.IASetIndexBuffer(Some(&mesh.ibv));
                    }
                    layers.draw(&self.cmd_list, mesh, full_sc, u8::MAX);

                    // 2c. Inverted-hull Anime outline (1×, layer-culled)
                    if outline_mask != 0 {
                        unsafe {
                            self.cmd_list.SetGraphicsRootSignature(&st.outline_rs);
                            self.cmd_list.SetPipelineState(&st.outline_pso);
                            self.cmd_list
                                .SetGraphicsRootConstantBufferView(0, cam_scene_cb);
                            self.cmd_list.SetGraphicsRootConstantBufferView(1, mat_cb);
                        }
                        layers.draw(&self.cmd_list, mesh, full_sc, outline_mask);
                    }
                }

                // Transition G-buffer + depth to SRV
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &depth_tex,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &hdr_tex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &gbuf_n_tex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &gbuf_a_tex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                    ],
                );
            }

            // === Pass 3: Multi-Slice Horizon GTAO + Bilateral Blur ===
            let ao_active = params.gtao_slices > 0 && params.ssao_strength > 0.005;
            if ao_active {
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &gtao_raw_tex,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    )],
                );
                let ao_raw_rtv = self.rtv_heap.cpu_handle(RTV_GTAO_RAW);
                unsafe {
                    self.cmd_list.RSSetViewports(&[ao_vp]);
                    self.cmd_list.RSSetScissorRects(&[ao_sc]);
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&ao_raw_rtv), false, None);
                    self.cmd_list.SetGraphicsRootSignature(&st.gtao_rs);
                    self.cmd_list.SetPipelineState(&st.gtao_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, gtao_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list.SetGraphicsRootDescriptorTable(
                        2,
                        self.srv_heap.gpu_handle(SRV_GBUF_NORMAL),
                    );
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &gtao_raw_tex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &gtao_blur_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                    ],
                );
                let ao_blur_rtv = self.rtv_heap.cpu_handle(RTV_GTAO_BLUR);
                unsafe {
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&ao_blur_rtv), false, None);
                    self.cmd_list.SetPipelineState(&st.aobl_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, gtao_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_GTAO_RAW));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &gtao_blur_tex,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    )],
                );
            }

            // === Pass 4: Screen-Space Reflections ===
            let ssr_active = params.ssr_steps > 0 && params.ssr_strength > 0.005;
            if ssr_active {
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &ssr_tex,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    )],
                );
                let ssr_rtv = self.rtv_heap.cpu_handle(RTV_SSR);
                unsafe {
                    self.cmd_list.RSSetViewports(&[half_vp]);
                    self.cmd_list.RSSetScissorRects(&[half_sc]);
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&ssr_rtv), false, None);
                    self.cmd_list.SetGraphicsRootSignature(&st.ssr_compose_rs);
                    self.cmd_list.SetPipelineState(&st.ssr_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, ssr_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_HDR));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list.SetGraphicsRootDescriptorTable(
                        3,
                        self.srv_heap.gpu_handle(SRV_GBUF_NORMAL),
                    );
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(4, self.srv_heap.gpu_handle(SRV_BLACK));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(5, self.srv_heap.gpu_handle(SRV_WHITE));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(6, self.srv_heap.gpu_handle(SRV_BLACK));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(7, self.srv_heap.gpu_handle(SRV_NOISE_3D));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &ssr_tex,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    )],
                );
            }

            // === Pass 5: HDR Compose (Multi-Bounce AO + Contact Shadows + SSR + 3D Haze) ===
            record_barriers(
                &self.cmd_list,
                &mut [transition_barrier(
                    &compose_tex,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )],
            );
            let comp_rtv = self.rtv_heap.cpu_handle(RTV_COMPOSE);
            let ao_srv = if ao_active { SRV_GTAO_BLUR } else { SRV_WHITE };
            let ssr_srv = if ssr_active { SRV_SSR } else { SRV_BLACK };
            unsafe {
                self.cmd_list.RSSetViewports(&[full_vp]);
                self.cmd_list.RSSetScissorRects(&[full_sc]);
                self.cmd_list
                    .OMSetRenderTargets(1, Some(&comp_rtv), false, None);
                self.cmd_list.SetGraphicsRootSignature(&st.ssr_compose_rs);
                self.cmd_list.SetPipelineState(&st.compose_pso);
                self.cmd_list.SetGraphicsRootConstantBufferView(0, ssr_cb);
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_HDR));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_DEPTH));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(3, self.srv_heap.gpu_handle(SRV_GBUF_NORMAL));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(4, self.srv_heap.gpu_handle(SRV_GBUF_ALBEDO));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(5, self.srv_heap.gpu_handle(ao_srv));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(6, self.srv_heap.gpu_handle(ssr_srv));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(7, self.srv_heap.gpu_handle(SRV_NOISE_3D));
                self.cmd_list.DrawInstanced(3, 1, 0, 0);
            }
            record_barriers(
                &self.cmd_list,
                &mut [transition_barrier(
                    &compose_tex,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                )],
            );

            // === Pass 6: OIDN Edge-Preserving A-Trous Denoiser (0..2 passes) ===
            let mut active_hdr_srv = SRV_COMPOSE;
            let oidn_passes = params.oidn_passes.min(2);
            if oidn_passes > 0 && params.oidn_strength > 0.005 {
                let mut src_srv = SRV_COMPOSE;
                for pass_i in 0..oidn_passes {
                    let (dst_tex, dst_rtv, dst_srv) = if pass_i == 0 {
                        (
                            &oidn_a_tex,
                            self.rtv_heap.cpu_handle(RTV_OIDN_A),
                            SRV_OIDN_A,
                        )
                    } else {
                        (
                            &oidn_b_tex,
                            self.rtv_heap.cpu_handle(RTV_OIDN_B),
                            SRV_OIDN_B,
                        )
                    };
                    let ocb = self.upload_arenas[frame_idx].alloc_cbv(&OidnCb {
                        px_step_str_near: [
                            1.0 / (rw as f32),
                            1.0 / (rh as f32),
                            (1u32 << pass_i) as f32,
                            params.oidn_strength,
                        ],
                        near_far_pad: [params.near_z, params.far_z, 0.0, 0.0],
                    })?;
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            dst_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        )],
                    );
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&dst_rtv), false, None);
                        self.cmd_list.SetGraphicsRootSignature(&st.oidn_rs);
                        self.cmd_list.SetPipelineState(&st.oidn_pso);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, ocb);
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(src_srv));
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            2,
                            self.srv_heap.gpu_handle(SRV_GBUF_ALBEDO),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            3,
                            self.srv_heap.gpu_handle(SRV_GBUF_NORMAL),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(4, self.srv_heap.gpu_handle(SRV_DEPTH));
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            dst_tex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        )],
                    );
                    src_srv = dst_srv;
                    active_hdr_srv = dst_srv;
                }
            }

            // === Pass 7: MRT TAA (with Halton jitter, disocclusion, pixel-age & Catmull-Rom) ===
            if use_taa {
                let taa_cb = self.upload_arenas[frame_idx].alloc_cbv(&TaaCb {
                    inv_unjittered_vp: params.unjittered_camera.inv_view_proj,
                    prev_vp,
                    px_jitter: [
                        1.0 / (rw as f32),
                        1.0 / (rh as f32),
                        params.jitter_px[0],
                        params.jitter_px[1],
                    ],
                    reset_alpha_params: [if taa_reset { 1.0 } else { 0.0 }, 0.055, 0.20, 0.0],
                })?;
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &taa_h_write,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                        transition_barrier(
                            &taa_d_write,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                    ],
                );
                let hist_h_srv = if taa_read == 0 {
                    SRV_TAA_HIST_0
                } else {
                    SRV_TAA_HIST_1
                };
                let hist_d_srv = if taa_read == 0 {
                    SRV_TAA_DEPTH_0
                } else {
                    SRV_TAA_DEPTH_1
                };
                let taa_mrts = [
                    self.rtv_heap.cpu_handle(RTV_TAA_HIST_0 + taa_write as u32),
                    self.rtv_heap.cpu_handle(RTV_TAA_DEPTH_0 + taa_write as u32),
                ];
                unsafe {
                    self.cmd_list
                        .OMSetRenderTargets(2, Some(taa_mrts.as_ptr()), false, None);
                    self.cmd_list.SetGraphicsRootSignature(&st.taa_rs);
                    self.cmd_list.SetPipelineState(&st.taa_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, taa_cb);
                    self.cmd_list.SetGraphicsRootDescriptorTable(
                        1,
                        self.srv_heap.gpu_handle(active_hdr_srv),
                    );
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(hist_h_srv));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(3, self.srv_heap.gpu_handle(hist_d_srv));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(4, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &taa_h_write,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &taa_d_write,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                    ],
                );
                active_hdr_srv = SRV_TAA_HIST_0 + taa_write as u32;
            }

            // === Pass 8: Half-res CoC + 44-tap Golden-Angle Portrait DOF ===
            let dof_active = params.dof_enabled && params.dof_aperture > 0.0005;
            if dof_active {
                let coc_cb = self.upload_arenas[frame_idx].alloc_cbv(&DofCb {
                    px_focus_aperture: [
                        1.0 / (rw as f32),
                        1.0 / (rh as f32),
                        params.focus_distance,
                        params.dof_aperture,
                    ],
                    near_far_rad_frm: [
                        params.near_z,
                        params.far_z,
                        params.dof_max_radius,
                        frame_num as f32,
                    ],
                })?;
                let dof_cb = self.upload_arenas[frame_idx].alloc_cbv(&DofCb {
                    px_focus_aperture: [
                        1.0 / (half_w as f32),
                        1.0 / (half_h as f32),
                        params.focus_distance,
                        params.dof_aperture,
                    ],
                    near_far_rad_frm: [
                        params.near_z,
                        params.far_z,
                        params.dof_max_radius,
                        frame_num as f32,
                    ],
                })?;
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &coc_tex,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    )],
                );
                let coc_rtv = self.rtv_heap.cpu_handle(RTV_COC);
                unsafe {
                    self.cmd_list.RSSetViewports(&[half_vp]);
                    self.cmd_list.RSSetScissorRects(&[half_sc]);
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&coc_rtv), false, None);
                    self.cmd_list.SetGraphicsRootSignature(&st.dof_rs);
                    self.cmd_list.SetPipelineState(&st.coc_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, coc_cb);
                    self.cmd_list.SetGraphicsRootDescriptorTable(
                        1,
                        self.srv_heap.gpu_handle(active_hdr_srv),
                    );
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &coc_tex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &dof_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                    ],
                );
                let dof_rtv = self.rtv_heap.cpu_handle(RTV_DOF);
                unsafe {
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&dof_rtv), false, None);
                    self.cmd_list.SetPipelineState(&st.dof_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, dof_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_COC));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &dof_tex,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    )],
                );
            }

            // === Pass 9: Karis Bloom Pyramid (4..6 levels) + Horizontal Anamorphic Streak ===
            let b_levels = (params.bloom_levels as usize).clamp(0, BLOOM_MAX_DOWNS);
            let bloom_active = b_levels >= 2 && params.bloom_strength > 0.001;
            let mut final_bloom_srv = SRV_BLACK;
            if bloom_active {
                let mut prev_srv = active_hdr_srv;
                let mut prev_w = rw;
                let mut prev_h = rh;
                unsafe {
                    self.cmd_list.SetGraphicsRootSignature(&st.bloom_rs);
                    self.cmd_list.SetPipelineState(&st.bloom_down_pso);
                }
                for (i, (dtex, dw, dh)) in bloom_down_clones.iter().enumerate().take(b_levels) {
                    let bcb = self.upload_arenas[frame_idx].alloc_cbv(&BloomCb {
                        px_param0: [
                            1.0 / (prev_w as f32),
                            1.0 / (prev_h as f32),
                            if i == 0 { 1.0 } else { 0.0 },
                            0.0,
                        ],
                        param1: [i as f32, 0.0, 0.0, 0.0],
                    })?;
                    let (vp, sc) = viewport_rect(*dw, *dh);
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            dtex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        )],
                    );
                    let rtv = self.rtv_heap.cpu_handle(RTV_BLOOM_DOWN_0 + i as u32);
                    unsafe {
                        self.cmd_list.RSSetViewports(&[vp]);
                        self.cmd_list.RSSetScissorRects(&[sc]);
                        self.cmd_list.OMSetRenderTargets(1, Some(&rtv), false, None);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, bcb);
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(prev_srv));
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            dtex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        )],
                    );
                    prev_srv = SRV_BLOOM_DOWN_0 + i as u32;
                    prev_w = *dw;
                    prev_h = *dh;
                }

                // Tent upsample back up to mip 0
                unsafe {
                    self.cmd_list.SetPipelineState(&st.bloom_up_pso);
                }
                for i in (0..(b_levels - 1)).rev() {
                    let (utex, uw, uh) = &bloom_up_clones[i];
                    let base_srv = SRV_BLOOM_DOWN_0 + i as u32;
                    let bcb = self.upload_arenas[frame_idx].alloc_cbv(&BloomCb {
                        px_param0: [1.0 / (prev_w as f32), 1.0 / (prev_h as f32), 0.56, 0.0],
                        param1: [i as f32, 0.0, 0.0, 0.0],
                    })?;
                    let (vp, sc) = viewport_rect(*uw, *uh);
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            utex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        )],
                    );
                    let rtv = self.rtv_heap.cpu_handle(RTV_BLOOM_UP_0 + i as u32);
                    unsafe {
                        self.cmd_list.RSSetViewports(&[vp]);
                        self.cmd_list.RSSetScissorRects(&[sc]);
                        self.cmd_list.OMSetRenderTargets(1, Some(&rtv), false, None);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, bcb);
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(prev_srv));
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(base_srv));
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            utex,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        )],
                    );
                    prev_srv = SRV_BLOOM_UP_0 + i as u32;
                    prev_w = *uw;
                    prev_h = *uh;
                }
                final_bloom_srv = SRV_BLOOM_UP_0;
            }

            let streak_active = params.streak_taps > 0 && params.streak_strength > 0.001;
            let mut final_streak_srv = SRV_BLACK;
            if streak_active {
                let (st_vp, st_sc) = viewport_rect(streak_w, streak_h);
                let scb0 = self.upload_arenas[frame_idx].alloc_cbv(&BloomCb {
                    px_param0: [1.0 / (rw as f32), 1.0 / (rh as f32), 1.0, 1.65],
                    param1: [params.streak_taps as f32, 0.0, 0.0, 0.0],
                })?;
                let scb1 = self.upload_arenas[frame_idx].alloc_cbv(&BloomCb {
                    px_param0: [1.0 / (streak_w as f32), 1.0 / (streak_h as f32), 2.6, 0.0],
                    param1: [params.streak_taps as f32, 0.0, 0.0, 0.0],
                })?;
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &streak_tmp,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    )],
                );
                let st0_rtv = self.rtv_heap.cpu_handle(RTV_STREAK_TMP);
                unsafe {
                    self.cmd_list.RSSetViewports(&[st_vp]);
                    self.cmd_list.RSSetScissorRects(&[st_sc]);
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&st0_rtv), false, None);
                    self.cmd_list.SetGraphicsRootSignature(&st.bloom_rs);
                    self.cmd_list.SetPipelineState(&st.bloom_streak_pso);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, scb0);
                    self.cmd_list.SetGraphicsRootDescriptorTable(
                        1,
                        self.srv_heap.gpu_handle(active_hdr_srv),
                    );
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &streak_tmp,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &streak_out,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                    ],
                );
                let st1_rtv = self.rtv_heap.cpu_handle(RTV_STREAK_OUT);
                unsafe {
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&st1_rtv), false, None);
                    self.cmd_list.SetGraphicsRootConstantBufferView(0, scb1);
                    self.cmd_list.SetGraphicsRootDescriptorTable(
                        1,
                        self.srv_heap.gpu_handle(SRV_STREAK_TMP),
                    );
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                    self.cmd_list.DrawInstanced(3, 1, 0, 0);
                }
                record_barriers(
                    &self.cmd_list,
                    &mut [transition_barrier(
                        &streak_out,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    )],
                );
                final_streak_srv = SRV_STREAK_OUT;
            }

            // === Pass 10: Final Cinema Grade (AgX / Filmic + RCAS + Bloom + Auto-Exp + Split-Tone) ===
            let use_post_aa = aa_mode == 0 || aa_mode == 2; // SMAA or FXAA
            let avg_srv = if bloom_active && b_levels >= 3 {
                SRV_BLOOM_DOWN_0 + (b_levels as u32 - 2)
            } else {
                active_hdr_srv
            };
            let is_agx = params.post.viewport_inv[3] >= 0.5;
            let grade_cb = self.upload_arenas[frame_idx].alloc_cbv(&FinalGradeCb {
                px_flags: [
                    1.0 / (rw as f32),
                    1.0 / (rh as f32),
                    if is_agx { 1.0 } else { 0.0 },
                    if params.catmull_rom_final { 1.0 } else { 0.0 },
                ],
                bloom_params: [
                    if bloom_active {
                        params.bloom_strength
                    } else {
                        0.0
                    },
                    if bloom_active {
                        params.bloom_warm_core
                    } else {
                        0.0
                    },
                    if streak_active {
                        params.streak_strength
                    } else {
                        0.0
                    },
                    if dof_active { 1.0 } else { 0.0 },
                ],
                grade_params: [
                    params.post.grade_params[0],
                    params.post.grade_params[1],
                    params.vignette,
                    params.ca_strength,
                ],
                tone_flags: [
                    if params.auto_exposure { 1.0 } else { 0.0 },
                    if params.split_tone { 1.0 } else { 0.0 },
                    params.post.grade_params[2],
                    if params.is_light_theme { 1.0 } else { 0.0 },
                ],
                sat_con_pad: [1.22, 1.14, 0.0, 0.0],
                lift: [0.002, 0.004, 0.008, 0.0],
                gain: [1.02, 1.00, 0.97, 0.0],
                sh_tint: [-0.008, 0.001, 0.012, 0.0],
                hi_tint: [0.010, 0.003, -0.006, 0.0],
            })?;

            let (grade_dst, grade_rtv) = if use_post_aa {
                (&ldr_tmp, self.rtv_heap.cpu_handle(RTV_LDR_TMP))
            } else {
                (&bb, bb_rtv)
            };
            let grade_before = if use_post_aa {
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE
            } else {
                D3D12_RESOURCE_STATE_PRESENT
            };
            record_barriers(
                &self.cmd_list,
                &mut [transition_barrier(
                    grade_dst,
                    grade_before,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )],
            );
            unsafe {
                self.cmd_list.RSSetViewports(&[out_vp]);
                self.cmd_list.RSSetScissorRects(&[out_sc]);
                self.cmd_list
                    .OMSetRenderTargets(1, Some(&grade_rtv), false, None);
                self.cmd_list.SetGraphicsRootSignature(&st.post_rs);
                self.cmd_list.SetPipelineState(&st.post_pso);
                self.cmd_list.SetGraphicsRootConstantBufferView(0, grade_cb);
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(active_hdr_srv));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(final_bloom_srv));
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(3, self.srv_heap.gpu_handle(final_streak_srv));
                self.cmd_list.SetGraphicsRootDescriptorTable(
                    4,
                    self.srv_heap
                        .gpu_handle(if dof_active { SRV_DOF } else { SRV_BLACK }),
                );
                self.cmd_list
                    .SetGraphicsRootDescriptorTable(5, self.srv_heap.gpu_handle(avg_srv));
                self.cmd_list.DrawInstanced(3, 1, 0, 0);
            }

            // === Pass 11: Post-Tonemap AA (3-pass LUT-free SMAA 1x or FXAA 3.11) ===
            if use_post_aa {
                let aa_cb = self.upload_arenas[frame_idx].alloc_cbv(&AaCb {
                    px_pad: [1.0 / (out_w as f32), 1.0 / (out_h as f32), 0.0, 0.0],
                })?;
                record_barriers(
                    &self.cmd_list,
                    &mut [
                        transition_barrier(
                            &ldr_tmp,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        ),
                        transition_barrier(
                            &bb,
                            D3D12_RESOURCE_STATE_PRESENT,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        ),
                    ],
                );
                if aa_mode == 0 {
                    // SMAA 1x Pass 1: edges
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            &smaa_edge,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        )],
                    );
                    let edge_rtv = self.rtv_heap.cpu_handle(RTV_SMAA_EDGE);
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&edge_rtv), false, None);
                        self.cmd_list.SetGraphicsRootSignature(&st.aa_rs);
                        self.cmd_list.SetPipelineState(&st.smaa_edge_pso);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, aa_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            1,
                            self.srv_heap.gpu_handle(SRV_LDR_TMP),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                    // SMAA 1x Pass 2: weights
                    record_barriers(
                        &self.cmd_list,
                        &mut [
                            transition_barrier(
                                &smaa_edge,
                                D3D12_RESOURCE_STATE_RENDER_TARGET,
                                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            ),
                            transition_barrier(
                                &smaa_weight,
                                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                                D3D12_RESOURCE_STATE_RENDER_TARGET,
                            ),
                        ],
                    );
                    let w_rtv = self.rtv_heap.cpu_handle(RTV_SMAA_WEIGHT);
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&w_rtv), false, None);
                        self.cmd_list.SetPipelineState(&st.smaa_weight_pso);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, aa_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            1,
                            self.srv_heap.gpu_handle(SRV_SMAA_EDGE),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                    // SMAA 1x Pass 3: blend -> backbuffer
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            &smaa_weight,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        )],
                    );
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&bb_rtv), false, None);
                        self.cmd_list.SetPipelineState(&st.smaa_blend_pso);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, aa_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            1,
                            self.srv_heap.gpu_handle(SRV_LDR_TMP),
                        );
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            2,
                            self.srv_heap.gpu_handle(SRV_SMAA_WEIGHT),
                        );
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                } else {
                    // FXAA 3.11 Quality -> backbuffer
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&bb_rtv), false, None);
                        self.cmd_list.SetGraphicsRootSignature(&st.aa_rs);
                        self.cmd_list.SetPipelineState(&st.fxaa_pso);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, aa_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            1,
                            self.srv_heap.gpu_handle(SRV_LDR_TMP),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                }
            }

            // === Pass 11b: Post-TAA Studio Dust Motes (depth-tested, zero TAA trails) ===
            if params.dust_count > 0 && !reduced_motion {
                let d_col = if params.is_light_theme {
                    [0.36, 0.34, 0.30, 0.12]
                } else {
                    [1.0, 0.94, 0.82, 0.22]
                };
                let dust_cb = self.upload_arenas[frame_idx].alloc_cbv(&DustCb {
                    shadow_view_proj: shadow_mat,
                    color_opacity: d_col,
                })?;
                unsafe {
                    self.cmd_list
                        .OMSetRenderTargets(1, Some(&bb_rtv), false, None);
                    self.cmd_list.SetGraphicsRootSignature(&st.dust_rs);
                    self.cmd_list.SetPipelineState(&st.dust_pso);
                    self.cmd_list
                        .SetGraphicsRootConstantBufferView(0, cam_ui_cb);
                    self.cmd_list.SetGraphicsRootConstantBufferView(1, dust_cb);
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_SHADOW));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(3, self.srv_heap.gpu_handle(SRV_DEPTH));
                    self.cmd_list
                        .SetGraphicsRootDescriptorTable(4, self.srv_heap.gpu_handle(SRV_NOISE_3D));
                    self.cmd_list
                        .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    self.cmd_list.DrawInstanced(6, params.dust_count, 0, 0);
                }
            }

            // === Pass 12: Crisp 3D Diegetic UI onto sRGB Backbuffer (Unjittered, Depth-Tested, optional 4× MSAA) ===
            let has_solid = !params.diegetic_solid_vertices.is_empty()
                && !params.diegetic_solid_indices.is_empty();
            if has_solid || !params.diegetic_panels.is_empty() {
                let ui_solid_v_gpu = if has_solid {
                    let v_bytes = cast_slice::<GpuVertex, u8>(params.diegetic_solid_vertices);
                    let i_bytes = cast_slice::<u32, u8>(params.diegetic_solid_indices);
                    let (_, v_gpu) = self.upload_arenas[frame_idx].alloc_bytes(v_bytes, 16)?;
                    let (_, i_gpu) = self.upload_arenas[frame_idx].alloc_bytes(i_bytes, 4)?;
                    Some((
                        D3D12_VERTEX_BUFFER_VIEW {
                            BufferLocation: v_gpu,
                            SizeInBytes: v_bytes.len() as u32,
                            StrideInBytes: std::mem::size_of::<GpuVertex>() as u32,
                        },
                        D3D12_INDEX_BUFFER_VIEW {
                            BufferLocation: i_gpu,
                            SizeInBytes: i_bytes.len() as u32,
                            Format: DXGI_FORMAT_R32_UINT,
                        },
                    ))
                } else {
                    None
                };

                if use_ui_msaa {
                    let ums = st.out_targets.ui_msaa.as_ref().expect("checked");
                    let u_col = ums.color.clone();
                    let u_res = ums.resolved.clone();
                    let u_dsv = self.dsv_heap.cpu_handle(DSV_UI_MS);
                    let u_rtv = self.rtv_heap.cpu_handle(RTV_UI_MS);
                    let dc_cb = self.upload_arenas[frame_idx].alloc_cbv(&AaCb {
                        px_pad: [1.0 / (out_w as f32), 1.0 / (out_h as f32), 0.0, 0.0],
                    })?;
                    // Copy 1× resolved scene depth -> 4× MSAA UI depth DSV
                    unsafe {
                        self.cmd_list.RSSetViewports(&[out_vp]);
                        self.cmd_list.RSSetScissorRects(&[out_sc]);
                        self.cmd_list
                            .OMSetRenderTargets(0, None, false, Some(&u_dsv));
                        self.cmd_list.SetGraphicsRootSignature(&st.depth_copy_rs);
                        self.cmd_list
                            .SetPipelineState(st.depth_copy_msaa_pso.as_ref().expect("checked"));
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, dc_cb);
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(1, self.srv_heap.gpu_handle(SRV_DEPTH));
                        self.cmd_list
                            .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            &u_col,
                            D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        )],
                    );
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&u_rtv), false, Some(&u_dsv));
                        self.cmd_list
                            .ClearRenderTargetView(u_rtv, &[0.0, 0.0, 0.0, 0.0], None);
                        self.cmd_list.SetGraphicsRootSignature(&st.diegetic_rs);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(0, cam_ui_cb);
                        self.cmd_list
                            .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    }
                    if let Some((vbv, ibv)) = ui_solid_v_gpu {
                        let p_cb = self.upload_arenas[frame_idx].alloc_cbv(&PanelCb {
                            model: Mat4::IDENTITY.to_cols_array_2d(),
                            tint: [1.0, 1.0, 1.0, 1.0],
                            ui_params: [
                                0.0,
                                0.0,
                                if params.is_light_theme { 1.0 } else { 0.0 },
                                1.0,
                            ],
                        })?;
                        unsafe {
                            self.cmd_list.SetPipelineState(
                                st.diegetic_solid_msaa_pso.as_ref().expect("checked"),
                            );
                            self.cmd_list.SetGraphicsRootConstantBufferView(1, p_cb);
                            self.cmd_list.SetGraphicsRootDescriptorTable(
                                2,
                                self.srv_heap.gpu_handle(SRV_WHITE),
                            );
                            self.cmd_list.IASetVertexBuffers(0, Some(&[vbv]));
                            self.cmd_list.IASetIndexBuffer(Some(&ibv));
                            self.cmd_list.DrawIndexedInstanced(
                                params.diegetic_solid_indices.len() as u32,
                                1,
                                0,
                                0,
                                0,
                            );
                        }
                    }
                    if !params.diegetic_panels.is_empty() {
                        unsafe {
                            self.cmd_list.SetPipelineState(
                                st.diegetic_screen_msaa_pso.as_ref().expect("checked"),
                            );
                            self.cmd_list
                                .IASetVertexBuffers(0, Some(&[st.screen_quad_vbv]));
                            self.cmd_list.IASetIndexBuffer(Some(&st.screen_quad_ibv));
                        }
                        for panel in params.diegetic_panels {
                            let srv_slot = self
                                .tex_map
                                .get(&panel.texture_id)
                                .map_or(SRV_WHITE, |e| e.slot);
                            let p_cb = self.upload_arenas[frame_idx].alloc_cbv(&PanelCb {
                                model: panel.model,
                                tint: panel.tint,
                                ui_params: [
                                    1.0,
                                    panel.hover_glow,
                                    if params.is_light_theme { 1.0 } else { 0.0 },
                                    1.0,
                                ],
                            })?;
                            unsafe {
                                self.cmd_list.SetGraphicsRootConstantBufferView(1, p_cb);
                                self.cmd_list.SetGraphicsRootDescriptorTable(
                                    2,
                                    self.srv_heap.gpu_handle(srv_slot),
                                );
                                self.cmd_list.DrawIndexedInstanced(6, 1, 0, 0, 0);
                            }
                        }
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [
                            transition_barrier(
                                &u_col,
                                D3D12_RESOURCE_STATE_RENDER_TARGET,
                                D3D12_RESOURCE_STATE_RESOLVE_SOURCE,
                            ),
                            transition_barrier(
                                &u_res,
                                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                                D3D12_RESOURCE_STATE_RESOLVE_DEST,
                            ),
                        ],
                    );
                    unsafe {
                        self.cmd_list.ResolveSubresource(
                            &u_res,
                            0,
                            &u_col,
                            0,
                            DXGI_FORMAT_R8G8B8A8_UNORM,
                        );
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            &u_res,
                            D3D12_RESOURCE_STATE_RESOLVE_DEST,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        )],
                    );
                    let comp_cb = self.upload_arenas[frame_idx].alloc_cbv(&AaCb {
                        px_pad: [1.0 / (out_w as f32), 1.0 / (out_h as f32), 0.0, 0.0],
                    })?;
                    unsafe {
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&bb_rtv), false, None);
                        self.cmd_list.SetGraphicsRootSignature(&st.aa_rs);
                        self.cmd_list.SetPipelineState(&st.ui_composite_pso);
                        self.cmd_list.SetGraphicsRootConstantBufferView(0, comp_cb);
                        self.cmd_list.SetGraphicsRootDescriptorTable(
                            1,
                            self.srv_heap.gpu_handle(SRV_UI_RESOLVED),
                        );
                        self.cmd_list
                            .SetGraphicsRootDescriptorTable(2, self.srv_heap.gpu_handle(SRV_BLACK));
                        self.cmd_list
                            .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                        self.cmd_list.DrawInstanced(3, 1, 0, 0);
                    }
                } else {
                    let same_res = rw == out_w && rh == out_h;
                    let active_ui_dsv = if same_res {
                        record_barriers(
                            &self.cmd_list,
                            &mut [transition_barrier(
                                &depth_tex,
                                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                                D3D12_RESOURCE_STATE_DEPTH_WRITE,
                            )],
                        );
                        scene_dsv
                    } else {
                        let dc_cb = self.upload_arenas[frame_idx].alloc_cbv(&AaCb {
                            px_pad: [1.0 / (out_w as f32), 1.0 / (out_h as f32), 0.0, 0.0],
                        })?;
                        unsafe {
                            self.cmd_list.RSSetViewports(&[out_vp]);
                            self.cmd_list.RSSetScissorRects(&[out_sc]);
                            self.cmd_list
                                .OMSetRenderTargets(0, None, false, Some(&ui_depth_dsv));
                            self.cmd_list.SetGraphicsRootSignature(&st.depth_copy_rs);
                            self.cmd_list.SetPipelineState(&st.depth_copy_pso);
                            self.cmd_list.SetGraphicsRootConstantBufferView(0, dc_cb);
                            self.cmd_list.SetGraphicsRootDescriptorTable(
                                1,
                                self.srv_heap.gpu_handle(SRV_DEPTH),
                            );
                            self.cmd_list
                                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                            self.cmd_list.DrawInstanced(3, 1, 0, 0);
                        }
                        ui_depth_dsv
                    };

                    unsafe {
                        self.cmd_list.RSSetViewports(&[out_vp]);
                        self.cmd_list.RSSetScissorRects(&[out_sc]);
                        self.cmd_list.OMSetRenderTargets(
                            1,
                            Some(&bb_rtv),
                            false,
                            Some(&active_ui_dsv),
                        );
                        self.cmd_list.SetGraphicsRootSignature(&st.diegetic_rs);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(0, cam_ui_cb);
                        self.cmd_list
                            .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    }
                    if let Some((vbv, ibv)) = ui_solid_v_gpu {
                        let p_cb = self.upload_arenas[frame_idx].alloc_cbv(&PanelCb {
                            model: Mat4::IDENTITY.to_cols_array_2d(),
                            tint: [1.0, 1.0, 1.0, 1.0],
                            ui_params: [
                                0.0,
                                0.0,
                                if params.is_light_theme { 1.0 } else { 0.0 },
                                0.0,
                            ],
                        })?;
                        unsafe {
                            self.cmd_list.SetPipelineState(&st.diegetic_solid_pso);
                            self.cmd_list.SetGraphicsRootConstantBufferView(1, p_cb);
                            self.cmd_list.SetGraphicsRootDescriptorTable(
                                2,
                                self.srv_heap.gpu_handle(SRV_WHITE),
                            );
                            self.cmd_list.IASetVertexBuffers(0, Some(&[vbv]));
                            self.cmd_list.IASetIndexBuffer(Some(&ibv));
                            self.cmd_list.DrawIndexedInstanced(
                                params.diegetic_solid_indices.len() as u32,
                                1,
                                0,
                                0,
                                0,
                            );
                        }
                    }
                    if !params.diegetic_panels.is_empty() {
                        unsafe {
                            self.cmd_list.SetPipelineState(&st.diegetic_screen_pso);
                            self.cmd_list
                                .IASetVertexBuffers(0, Some(&[st.screen_quad_vbv]));
                            self.cmd_list.IASetIndexBuffer(Some(&st.screen_quad_ibv));
                        }
                        for panel in params.diegetic_panels {
                            let srv_slot = self
                                .tex_map
                                .get(&panel.texture_id)
                                .map_or(SRV_WHITE, |e| e.slot);
                            let p_cb = self.upload_arenas[frame_idx].alloc_cbv(&PanelCb {
                                model: panel.model,
                                tint: panel.tint,
                                ui_params: [
                                    1.0,
                                    panel.hover_glow,
                                    if params.is_light_theme { 1.0 } else { 0.0 },
                                    0.0,
                                ],
                            })?;
                            unsafe {
                                self.cmd_list.SetGraphicsRootConstantBufferView(1, p_cb);
                                self.cmd_list.SetGraphicsRootDescriptorTable(
                                    2,
                                    self.srv_heap.gpu_handle(srv_slot),
                                );
                                self.cmd_list.DrawIndexedInstanced(6, 1, 0, 0, 0);
                            }
                        }
                    }
                    if same_res {
                        record_barriers(
                            &self.cmd_list,
                            &mut [transition_barrier(
                                &depth_tex,
                                D3D12_RESOURCE_STATE_DEPTH_WRITE,
                                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            )],
                        );
                    }
                }
            }

            // === Pass 13: Optional R32_UINT GPU Picking (scaled coordinates) ===
            if let Some([u, v]) = params.pick_query_uv {
                if let Some(mesh) = &st.scene_mesh {
                    let qx = (u.clamp(0.0, 1.0) * (rw.saturating_sub(1) as f32)) as u32;
                    let qy = (v.clamp(0.0, 1.0) * (rh.saturating_sub(1) as f32)) as u32;
                    let pick_rtv = self.rtv_heap.cpu_handle(RTV_PICK);
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            &depth_tex,
                            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        )],
                    );
                    unsafe {
                        self.cmd_list.RSSetViewports(&[full_vp]);
                        self.cmd_list.RSSetScissorRects(&[full_sc]);
                        self.cmd_list.OMSetRenderTargets(
                            1,
                            Some(&pick_rtv),
                            false,
                            Some(&scene_dsv),
                        );
                        self.cmd_list
                            .ClearRenderTargetView(pick_rtv, &[0.0; 4], None);
                        self.cmd_list.ClearDepthStencilView(
                            scene_dsv,
                            D3D12_CLEAR_FLAG_DEPTH,
                            1.0,
                            0,
                            None,
                        );
                        self.cmd_list.SetGraphicsRootSignature(&st.pick_rs);
                        self.cmd_list.SetPipelineState(&st.pick_pso);
                        self.cmd_list
                            .SetGraphicsRootConstantBufferView(0, cam_ui_cb);
                        self.cmd_list.IASetVertexBuffers(0, Some(&[mesh.vbv]));
                        self.cmd_list.IASetIndexBuffer(Some(&mesh.ibv));
                    }
                    layers.draw(&self.cmd_list, mesh, full_sc, u8::MAX);
                    record_barriers(
                        &self.cmd_list,
                        &mut [
                            transition_barrier(
                                &depth_tex,
                                D3D12_RESOURCE_STATE_DEPTH_WRITE,
                                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                            ),
                            transition_barrier(
                                &pick_tex,
                                D3D12_RESOURCE_STATE_RENDER_TARGET,
                                D3D12_RESOURCE_STATE_COPY_SOURCE,
                            ),
                        ],
                    );
                    let src_loc = D3D12_TEXTURE_COPY_LOCATION {
                        pResource: ManuallyDrop::new(Some(pick_tex.clone())),
                        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                            SubresourceIndex: 0,
                        },
                    };
                    let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
                        pResource: ManuallyDrop::new(Some(pick_rb.clone())),
                        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                                Offset: 0,
                                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                    Format: DXGI_FORMAT_R32_UINT,
                                    Width: 1,
                                    Height: 1,
                                    Depth: 1,
                                    RowPitch: 256,
                                },
                            },
                        },
                    };
                    let bx = D3D12_BOX {
                        left: qx,
                        top: qy,
                        front: 0,
                        right: qx + 1,
                        bottom: qy + 1,
                        back: 1,
                    };
                    unsafe {
                        self.cmd_list
                            .CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, Some(&bx));
                        let mut s = src_loc;
                        let mut d = dst_loc;
                        let _ = ManuallyDrop::take(&mut s.pResource);
                        let _ = ManuallyDrop::take(&mut d.pResource);
                    }
                    record_barriers(
                        &self.cmd_list,
                        &mut [transition_barrier(
                            &pick_tex,
                            D3D12_RESOURCE_STATE_COPY_SOURCE,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                        )],
                    );
                    unsafe {
                        self.cmd_list.RSSetViewports(&[out_vp]);
                        self.cmd_list.RSSetScissorRects(&[out_sc]);
                        self.cmd_list
                            .OMSetRenderTargets(1, Some(&bb_rtv), false, None);
                    }
                    do_pick = Some(pick_rb);
                }
            }
        }

        // === Pass 14: Screen-Space 2D Overlay (Hourglass Loader / Testbench UI) ===
        unsafe {
            self.cmd_list
                .OMSetRenderTargets(1, Some(&bb_rtv), false, None);
        }
        if let Some(ov) = params.overlay {
            self.record_overlay_batch(frame_idx, ov)?;
        }

        record_barriers(
            &self.cmd_list,
            &mut [transition_barrier(
                &bb,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_PRESENT,
            )],
        );
        self.finish_and_present(frame_idx, 1)?;

        if let Some(st) = &mut self.studio {
            st.frame_counter = st.frame_counter.wrapping_add(1);
            st.prev_vp = params.unjittered_camera.view_proj;
            if let Some(sk) = shadow_updated_key {
                st.last_shadow_key = Some(sk);
            }
            if use_taa {
                st.taa_parity = taa_write;
                st.taa_valid = true;
            } else if params.reset_temporal {
                st.taa_valid = false;
            }
        }

        if let Some(rb) = do_pick {
            self.dev.wait_for(self.frame_fences[frame_idx])?;
            let vals: Vec<u32> = crate::resources::read_staging_vec(&rb, 1)?;
            return Ok(Some(vals[0]));
        }
        Ok(None)
    }

    /// Reads back the last presented swapchain backbuffer as tightly packed RGBA8 pixels.
    pub fn capture_backbuffer_rgba8(&mut self) -> Result<(u32, u32, Vec<u8>), Dx12Error> {
        self.dev.flush_gpu()?;
        let w = self.width;
        let h = self.height;
        let pitch = align_up_256((w * 4) as usize);
        let total = pitch * (h as usize);
        let needs_alloc = self
            .capture_readback
            .as_ref()
            .is_none_or(|(_, _, cw, ch)| *cw != w || *ch != h);
        if needs_alloc {
            let buf = create_committed_buffer(
                &self.dev.device,
                D3D12_HEAP_TYPE_READBACK,
                total as u64,
                D3D12_RESOURCE_FLAG_NONE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )?;
            self.capture_readback = Some((buf, pitch, w, h));
        }
        let Some((rb, rb_pitch, _, _)) = &self.capture_readback else {
            return Err(Dx12Error::Other("capture buffer missing".to_owned()));
        };
        let cur = unsafe { self.swapchain.GetCurrentBackBufferIndex() } as usize;
        let last_idx = (cur + FRAME_COUNT - 1) % FRAME_COUNT;
        let bb = self.backbuffers[last_idx].clone();
        let rb_c = rb.clone();
        let pitch_u32 = *rb_pitch as u32;
        self.dev.execute_one_shot(|cmd| {
            record_barriers(
                cmd,
                &mut [transition_barrier(
                    &bb,
                    D3D12_RESOURCE_STATE_PRESENT,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )],
            );
            let src_loc = D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(Some(bb.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
            let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(Some(rb_c.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                            Width: w,
                            Height: h,
                            Depth: 1,
                            RowPitch: pitch_u32,
                        },
                    },
                },
            };
            unsafe {
                cmd.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
                let mut s = src_loc;
                let mut d = dst_loc;
                let _ = ManuallyDrop::take(&mut s.pResource);
                let _ = ManuallyDrop::take(&mut d.pResource);
            }
            record_barriers(
                cmd,
                &mut [transition_barrier(
                    &bb,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_PRESENT,
                )],
            );
            Ok(())
        })?;

        let raw: Vec<u8> = crate::resources::read_staging_vec(rb, total)?;
        let row_bytes = (w * 4) as usize;
        let mut out = vec![0u8; row_bytes * (h as usize)];
        for y in 0..(h as usize) {
            let src_off = y * (*rb_pitch);
            let dst_off = y * row_bytes;
            out[dst_off..dst_off + row_bytes].copy_from_slice(&raw[src_off..src_off + row_bytes]);
        }
        Ok((w, h, out))
    }

    pub fn last_shader_bytes(&self, target: ReloadableShader) -> Option<&str> {
        let st = self.studio.as_ref()?;
        Some(match target {
            ReloadableShader::Grid => st.sources.grid.as_str(),
            ReloadableShader::Character => st.sources.character.as_str(),
            ReloadableShader::Outline => st.sources.outline.as_str(),
            ReloadableShader::Diegetic => st.sources.diegetic.as_str(),
            ReloadableShader::PostProcess => st.sources.post.as_str(),
        })
    }
}

impl Drop for Dx12SurfaceSession {
    fn drop(&mut self) {
        let _ = self.dev.flush_gpu();
        if let Some(st) = &mut self.studio {
            for slot in &mut st.dynamic_vbs {
                *slot = None;
            }
        }
        for d in &mut self.deferred_releases {
            d.clear();
        }
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    #[test]
    fn inspection_matches_editor_stages_and_clips_without_gaps() {
        for (level, solo, left, right) in [
            (0.14, LAYER_BIT_SKEL, LAYER_BIT_SKEL, LOOK),
            (0.48, INNER, LAYER_BIT_SKEL, INNER),
            (1.0, LOOK, INNER, LOOK),
        ] {
            let single = LayerView::new(level, false, false, 0.55);
            assert_eq!((single.left, single.right), (solo, 0));
            let compare = LayerView::new(level, false, true, 0.55);
            let [(a, l), (b, r)] = compare.slices(RECT {
                left: 0,
                right: 1025,
                top: 0,
                bottom: 640,
            });
            assert_eq!(
                (a.left, a.right, b.left, b.right, l, r),
                (0, 564, 564, 1025, left, right)
            );
        }
        let triad = LayerView::new(0.14, true, true, 0.35);
        assert_eq!((triad.left, triad.right), (INNER | LOOK, 0));
    }
}
