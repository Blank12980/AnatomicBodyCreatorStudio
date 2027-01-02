pub mod color;
pub mod geom;
pub mod gpu_types;
pub mod noise;
pub mod telemetry;

pub use geom::{
    closest_point_on_segment, project_point, ray_plane_intersect, unproject_point, Capsule3,
};
pub use glam::{camera, IVec3, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
pub use gpu_types::{
    GpuCameraUniform, GpuFaceDetailUniform, GpuGridUniform, GpuMaterialUniform, GpuMuscleInput,
    GpuMuscleOutput, GpuPostUniform, GpuSkinParams, GpuSkinVertexIn, GpuSkinVertexOut, GpuVertex,
    GpuXpbdCollider, GpuXpbdParams, GpuXpbdParticle, GRID_FLAG_HIDE_GRID,
    GRID_FLAG_SHOW_M2_QUAD_GUIDES, GRID_FLAG_SHOW_REFERENCE_FRAME, LAYER_CLOTH, LAYER_HAIR,
    LAYER_MUSCLE, LAYER_ROM_CONE, LAYER_SKELETON, LAYER_SKIN, MAT_FLAG_ANIME_FACE_SDF,
    MAT_FLAG_DRAWN_FACE, MAT_FLAG_PENCIL_DRAFT, MAT_FLAG_REDUCED_MOTION, MAT_FLAG_TENSION_MAP,
    MAT_FLAG_TRIAD_MODE, MAT_FLAG_XRAY,
};
pub use noise::{
    fbm_tileable, generate_noise_volume_3d, halton, hash2, hash3, value_noise_2d,
    value_noise_3d_tileable, value_noise_tileable, Mulberry32,
};
pub use telemetry::{FrameTelemetry, TelemetrySnapshot};
