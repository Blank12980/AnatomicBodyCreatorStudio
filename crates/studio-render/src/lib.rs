pub mod camera;
pub mod graph;
pub mod ortho;
pub mod procedural_textures;
pub mod scene_mesh;
pub mod shaders;

pub use camera::{CameraMatrices, OrbitCamera};
pub use graph::build_stage_render_graph;
pub use ortho::{OrthoCameraRig, OrthoViewKind};
pub use procedural_textures::{
    generate_contact_shadow_rgba8, generate_fabric_weave_normal_map,
    generate_muscle_fiber_normal_map, generate_skin_pore_normal_map,
    generate_studio_softbox_cubemap, height_to_normal_rgba8, CubemapMipLevel,
    StudioProceduralAssets,
};
pub use scene_mesh::{
    append_character_layers, append_sculpted_character, build_sculpted_stage_mesh,
    build_studio_scene_mesh, build_studio_stage_mesh, picking_part_name, CharacterLayerSet,
    StageBuildConfig, StudioSceneMesh,
};
pub use shaders::{
    StudioShaderSources, AA_POST_HLSL, BLOOM_STREAK_HLSL, CHARACTER_PBR_NPR_HLSL,
    DIEGETIC_UI_3D_HLSL, DOF_HLSL, MUSCLE_COMPUTE_HLSL, OIDN_DENOISE_HLSL, OUTLINE_NPR_HLSL,
    OVERLAY_2D_HLSL, PENCIL_DRAFT_HLSL, PICKING_HLSL, POST_PROCESS_HLSL, PROBE_COMPUTE_HLSL,
    SHADOW_DEPTH_HLSL, SKIN_FASCIA_COMPUTE_HLSL, SPATIAL_GRID_HLSL, SSAO_HLSL, SSR_COMPOSE_HLSL,
    STUDIO_DUST_HLSL, TAA_HLSL, XPBD_COMPUTE_HLSL,
};
