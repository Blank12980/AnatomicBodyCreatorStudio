use bytemuck::{Pod, Zeroable};

/// Camera uniform buffer with explicit 16-byte alignment for WGSL/HLSL/SPIR-V parity.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuCameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    /// `xyz` = world camera position, `w` = elapsed time in seconds.
    pub camera_pos_time: [f32; 4],
    /// `x` = viewport width px, `y` = viewport height px, `z` = camera distance, `w` = ortho flag.
    pub viewport_params: [f32; 4],
}

/// Flag bit: draw the 3D character proportion reference frame on `z = 0`.
pub const GRID_FLAG_SHOW_REFERENCE_FRAME: u32 = 1 << 0;
/// Flag bit: draw the 2x2 orthographic drafting guide crosshair overlay (M2).
pub const GRID_FLAG_SHOW_M2_QUAD_GUIDES: u32 = 1 << 1;
/// Flag bit: hide the floor spatial grid lines (keep theme backdrop and pedestal rings).
pub const GRID_FLAG_HIDE_GRID: u32 = 1 << 2;

/// Material flag bit: show X-Ray skeleton overlay.
pub const MAT_FLAG_XRAY: u32 = 1 << 0;
/// Material flag bit: show muscle tension heatmap.
pub const MAT_FLAG_TENSION_MAP: u32 = 1 << 1;
/// Material flag bit: enable procedural Anime face normal smoothing / SDF mask.
pub const MAT_FLAG_ANIME_FACE_SDF: u32 = 1 << 2;
/// Material flag bit: Stage 1 pencil/blueprint drafting render.
pub const MAT_FLAG_PENCIL_DRAFT: u32 = 1 << 3;
/// Material flag bit: pause animated video background (reduced motion).
pub const MAT_FLAG_REDUCED_MOTION: u32 = 1 << 4;
/// Material flag bit: Triad L1|L2|L3 mode (bypass Layer Peeler discard because layers sit side-by-side).
pub const MAT_FLAG_TRIAD_MODE: u32 = 1 << 5;
/// Material flag bit: flat two-tone skin that matches drawn eyes and painted clothes.
pub const MAT_FLAG_DRAWN_FACE: u32 = 1 << 6;

/// Layer identifier values stored in `GpuVertex::uv_layer.z`.
pub const LAYER_SKELETON: f32 = 0.0;
pub const LAYER_MUSCLE: f32 = 1.0;
pub const LAYER_SKIN: f32 = 2.0;
pub const LAYER_HAIR: f32 = 3.0;
pub const LAYER_CLOTH: f32 = 4.0;
pub const LAYER_ROM_CONE: f32 = 5.0;

/// Studio grid and stage visualization uniform buffer (16-byte aligned, 80B).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuGridUniform {
    /// Background color (linear RGB + alpha).
    pub back_color: [f32; 4],
    /// Primary grid line color (linear RGB + opacity).
    pub grid_color: [f32; 4],
    /// Accent / scan wave color (linear RGB + opacity).
    pub accent_color: [f32; 4],
    /// `x` = major spacing (m), `y` = line width (px), `z` = scan pulse (0..1), `w` = stage mode.
    pub grid_params: [f32; 4],
    /// `x` = height (m), `y` = head ratio, `z` = shoulder width (m), `w` = bit flags (`f32` value of integer bitmask).
    pub character_params: [f32; 4],
}

/// Shared 3D vertex format for skeleton, muscle, canonical skin, hair, and outfit meshes (64B).
/// Opaque ABCS hair (material 18) stores its world-space fibre direction
/// in `normal.w`, `uv_layer.w` and `color.a` instead of the three unused scalars.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuVertex {
    /// `xyz` = world position (m), `w` = picking `part_id` encoded as `f32`.
    pub position: [f32; 4],
    /// `xyz` = unit normal, `w` = tension / rim factor (`0..1`).
    pub normal: [f32; 4],
    /// `xy` = UV, `z` = `layer_id` (`0..5`), `w` = face SDF mask (`0..1`).
    pub uv_layer: [f32; 4],
    /// Linear base RGBA color.
    pub color: [f32; 4],
}

/// Material, Layer Peeler, Shader Sweep, and customizable background uniform buffer (112B).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuMaterialUniform {
    /// `xyz` = normalized key-light direction, `w` = light azimuth in radians.
    pub light_dir_azimuth: [f32; 4],
    /// Active customizable accent color (linear RGBA).
    pub accent_color: [f32; 4],
    /// Linear skin/canvas base color.
    pub skin_base: [f32; 4],
    /// Linear cool/hue-shifted shadow tint.
    pub skin_shadow: [f32; 4],
    /// `x` = layer peeler (`0..1`), `y` = sweep Y height (m), `z` = outline width (px), `w` = style (`1.0`=Anime, `0.0`=Real).
    pub render_params: [f32; 4],
    /// `x` = `MAT_FLAG_*` bitmask, `y` = sweep active (`0..1`), `z` = normalised comparison divider, `w` = head-local light azimuth (radians).
    pub flags_fx: [f32; 4],
    /// `x` = bg source (`0`=None, `1`=Image, `2`=Video), `y` = opacity (`0..1`), `z` = blur px (`0..24`), `w` = dim (`0..0.85`).
    pub bg_params: [f32; 4],
}

impl Default for GpuMaterialUniform {
    fn default() -> Self {
        Self {
            light_dir_azimuth: [0.48, 0.55, 0.68, 0.61],
            accent_color: [0.18, 0.50, 0.37, 1.0],
            skin_base: [0.85, 0.72, 0.64, 1.0],
            skin_shadow: [0.54, 0.42, 0.40, 1.0],
            render_params: [1.0, -1.0, 1.25, 1.0],
            flags_fx: [MAT_FLAG_ANIME_FACE_SDF as f32, 0.0, 0.35, 0.0],
            bg_params: [0.0, 0.65, 8.0, 0.28],
        }
    }
}

/// Post-processing uniform buffer (32B): SMAA/FXAA/TAA, AgX/sRGB tone mapping, and RCAS.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuPostUniform {
    /// `xy` = `1/width, 1/height`, `z` = aa_mode (`0`=SMAA1x, `1`=TAA, `2`=FXAA, `3`=Off), `w` = use_agx (`0`=Anime, `1`=Real).
    pub viewport_inv: [f32; 4],
    /// `x` = RCAS sharpness (`0..1`), `y` = exposure, `z` = elapsed time (s), `w` = reduced motion (`0` or `1`).
    pub grade_params: [f32; 4],
}

impl Default for GpuPostUniform {
    fn default() -> Self {
        Self {
            viewport_inv: [1.0 / 1280.0, 1.0 / 720.0, 0.0, 0.0],
            grade_params: [0.35, 1.0, 0.0, 0.0],
        }
    }
}

/// Input buffer record for `muscle_compute.wgsl` (64B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuMuscleInput {
    /// `xyz` = posed origin point, `w` = rest length `L0` (m).
    pub origin_rest_len: [f32; 4],
    /// `xyz` = posed insertion point, `w` = rest radius X (m).
    pub insertion_rest_rx: [f32; 4],
    /// `x` = rest radius Z (m), `y` = rest volume `V0`, `z` = muscle mass scale, `w` = deep layer flag.
    pub rest_rz_vol_scale: [f32; 4],
    /// Reserved padding for 64-byte alignment (`x` = flags).
    pub meta: [f32; 4],
}

/// Output buffer record written by `muscle_compute.wgsl` (64B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuMuscleOutput {
    /// `xyz` = posed center point, `w` = posed length `L` (m).
    pub center_len: [f32; 4],
    /// `x` = posed radius X, `y` = posed radius Z, `z` = computed volume, `w` = relative delta `|V-V0|/V0`.
    pub radii_vol_err: [f32; 4],
    /// `xyz` = unit axis from origin to insertion, `w` = tension (`0..1`).
    pub axis_tension: [f32; 4],
    /// Reserved padding.
    pub meta: [f32; 4],
}

/// XPBD particle record matching `xpbd_compute.wgsl` (64B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuXpbdParticle {
    /// `xyz` = current position, `w` = inverse mass (`0` = pinned).
    pub pos_inv_mass: [f32; 4],
    /// `xyz` = previous position, `w` = rest segment length to parent (`0` = none).
    pub prev_rest_len: [f32; 4],
    /// `xyz` = velocity, `w` = particle damping (`0..1`).
    pub vel_damping: [f32; 4],
    /// `x` = parent index (`< 0` = root), `y` = compliance, `z` = radius margin, `w` = kind (`0`=tissue, `1`=hair, `2`=cloth).
    pub constraint: [f32; 4],
}

/// Capsule collider record matching `xpbd_compute.wgsl` (32B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuXpbdCollider {
    /// `xyz` = segment start `a`, `w` = radius.
    pub a_radius: [f32; 4],
    /// `xyz` = segment end `b`, `w` = unused.
    pub b_pad: [f32; 4],
}

/// XPBD compute dispatch parameters (32B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuXpbdParams {
    /// `xyz` = gravity vector, `w` = substep `dt` (sec).
    pub gravity_dt: [f32; 4],
    /// `x` = particle_count, `y` = collider_count, `z` = max_speed, `w` = substeps.
    pub counts: [f32; 4],
}

/// Input skin vertex for `skin_fascia_compute.wgsl` (64B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuSkinVertexIn {
    /// `xyz` = base posed position before fascia offset, `w` = face mask (`0..1`).
    pub pos_face_mask: [f32; 4],
    /// `xyz` = base normal before smoothing, `w` = curvature / crease weight.
    pub normal_crease: [f32; 4],
    /// `xyz` = nearest head center for Anime normal spherizing, `w` = unused.
    pub head_center_pad: [f32; 4],
    /// `x` = relief_sample, `y` = fascia_slide_delta, `z` = tension_sample, `w` = unused.
    pub fascia_info: [f32; 4],
}

/// Output skin vertex written by `skin_fascia_compute.wgsl` (48B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuSkinVertexOut {
    /// `xyz` = final position, `w` = tension.
    pub pos_tension: [f32; 4],
    /// `xyz` = normalized final normal, `w` = normal validity (`1.0`).
    pub normal_valid: [f32; 4],
    /// `xyz` = tangent vector, `w` = handedness.
    pub tangent: [f32; 4],
}

/// Parameters for `skin_fascia_compute.wgsl` (32B).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuSkinParams {
    /// `x` = high_freq_relief_weight, `y` = fascia_slide_weight, `z` = face_smooth_weight, `w` = vertex_count.
    pub weights: [f32; 4],
    /// `x` = sweep_y, `y` = sweep_active, `z` = is_anime, `w` = unused.
    pub fx: [f32; 4],
}

/// Procedural face skin detail uniform buffer (208B): freckles, moles, blush, lip tint/gloss,
/// under-eye shade, nose shadow definition, pores, and dynamic UV landmark anchors.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuFaceDetailUniform {
    /// `x`=freckle_density (0..1), `y`=freckle_intensity (0..1), `z`=freckle_size (0.3..2.0), `w`=freckle_spread (0..1)
    pub freckle_params: [f32; 4],
    /// `x`=freckle_pattern (0..3), `y`=freckle_warmth (0..1), `z`=freckle_seed (0..99), `w`=expr_blush_extra (0..1)
    pub freckle_style: [f32; 4],
    /// `x`=blush_intensity (0..1), `y`=nose_blush (0..1), `z`=under_eye_shade (0..1), `w`=face_pore_detail (0..1)
    pub complexion_params: [f32; 4],
    /// `x`=lip_tint_strength (0..1), `y`=lip_gloss (0..1), `z`=nose_definition (0..1), `w`=face_realism_shading (0..1)
    pub feature_shade: [f32; 4],
    /// `xyz`=linear RGB lip color, `w`=mole_preset (0..4)
    pub lip_color_mole_preset: [f32; 4],
    /// `xyz`=linear RGB blush color, `w`=mole_intensity (0..1)
    pub blush_color_mole_int: [f32; 4],
    /// Dynamic face UV anchors from loaded asset:
    /// `x`=uv_sym_v (~0.4832), `y`=uv_nose_tip_u (~0.8746), `z`=uv_eye_u (~0.8345), `w`=uv_mouth_u (~0.908 F / ~0.922 M)
    pub uv_anchors_a: [f32; 4],
    /// `x`=uv_eye_dv (~0.0322), `y`=uv_chin_u (~0.935), `z`=uv_forehead_u (~0.806), `w`=mouth_width_scale (0.7..1.35)
    pub uv_anchors_b: [f32; 4],
    /// Open eye of a drawn face in millimetres of its paint:
    /// `x`=middle, `y`=lower lid, `z`=upper lid, `w`=half width
    pub drawn_eye: [f32; 4],
    /// Beauty marks in the same frame: `xy`=place, `zw`=one over the radius.
    /// Marks that are not wanted lie far outside the face.
    pub drawn_marks: [[f32; 4]; 4],
}

impl Default for GpuFaceDetailUniform {
    fn default() -> Self {
        Self {
            freckle_params: [0.0, 0.62, 1.0, 0.45],
            freckle_style: [1.0, 0.45, 7.0, 0.0],
            complexion_params: [0.16, 0.10, 0.0, 0.25],
            feature_shade: [0.28, 0.22, 0.35, 0.25],
            lip_color_mole_preset: [0.68, 0.24, 0.26, 0.0],
            blush_color_mole_int: [0.88, 0.28, 0.30, 0.78],
            uv_anchors_a: [0.4832, 0.8746, 0.8345, 0.908],
            uv_anchors_b: [0.0322, 0.935, 0.806, 1.0],
            drawn_eye: [38.0, -23.0, 8.0, 20.0],
            drawn_marks: [[1.0e4, 1.0e4, 1.0, 1.0]; 4],
        }
    }
}

const _: () = assert!(std::mem::size_of::<GpuCameraUniform>() == 160);
const _: () = assert!(std::mem::size_of::<GpuCameraUniform>().is_multiple_of(16));
const _: () = assert!(std::mem::size_of::<GpuGridUniform>() == 80);
const _: () = assert!(std::mem::size_of::<GpuGridUniform>().is_multiple_of(16));
const _: () = assert!(std::mem::size_of::<GpuVertex>() == 64);
const _: () = assert!(std::mem::size_of::<GpuMaterialUniform>() == 112);
const _: () = assert!(std::mem::size_of::<GpuPostUniform>() == 32);
const _: () = assert!(std::mem::size_of::<GpuMuscleInput>() == 64);
const _: () = assert!(std::mem::size_of::<GpuMuscleOutput>() == 64);
const _: () = assert!(std::mem::size_of::<GpuXpbdParticle>() == 64);
const _: () = assert!(std::mem::size_of::<GpuXpbdCollider>() == 32);
const _: () = assert!(std::mem::size_of::<GpuXpbdParams>() == 32);
const _: () = assert!(std::mem::size_of::<GpuSkinVertexIn>() == 64);
const _: () = assert!(std::mem::size_of::<GpuSkinVertexOut>() == 48);
const _: () = assert!(std::mem::size_of::<GpuSkinParams>() == 32);
const _: () = assert!(std::mem::size_of::<GpuFaceDetailUniform>() == 208);
const _: () = assert!(std::mem::size_of::<GpuFaceDetailUniform>().is_multiple_of(16));

impl Default for GpuGridUniform {
    fn default() -> Self {
        Self {
            back_color: [0.006, 0.008, 0.008, 1.0],
            grid_color: [0.042, 0.056, 0.050, 0.85],
            accent_color: [0.18, 0.50, 0.37, 1.0],
            grid_params: [0.5, 1.25, 0.0, 0.0],
            character_params: [1.65, 7.0, 0.38, GRID_FLAG_SHOW_REFERENCE_FRAME as f32],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_uniforms_are_16_byte_aligned() {
        assert_eq!(std::mem::size_of::<GpuCameraUniform>(), 160);
        assert_eq!(std::mem::size_of::<GpuGridUniform>(), 80);
        assert_eq!(std::mem::size_of::<GpuVertex>(), 64);
        assert_eq!(std::mem::size_of::<GpuMaterialUniform>(), 112);
        assert_eq!(std::mem::size_of::<GpuPostUniform>(), 32);
        assert_eq!(std::mem::size_of::<GpuMuscleInput>(), 64);
        assert_eq!(std::mem::size_of::<GpuMuscleOutput>(), 64);
        assert_eq!(std::mem::size_of::<GpuXpbdParticle>(), 64);
        assert_eq!(std::mem::size_of::<GpuXpbdCollider>(), 32);
        assert_eq!(std::mem::size_of::<GpuXpbdParams>(), 32);
        assert_eq!(std::mem::size_of::<GpuSkinVertexIn>(), 64);
        assert_eq!(std::mem::size_of::<GpuSkinVertexOut>(), 48);
        assert_eq!(std::mem::size_of::<GpuSkinParams>(), 32);
        assert_eq!(std::mem::size_of::<GpuFaceDetailUniform>(), 208);
        assert_eq!(
            bytemuck::bytes_of(&GpuFaceDetailUniform::default()).len(),
            std::mem::size_of::<GpuFaceDetailUniform>()
        );
        assert_eq!(
            bytemuck::bytes_of(&GpuGridUniform::default()).len(),
            std::mem::size_of::<GpuGridUniform>()
        );
    }
}
