cbuffer ShadowCb : register(b0) {
    float4x4 shadow_view_proj;
    float4 params; // x=peeler, y=triad_mode, z=unused, w=unused
};

struct VsIn {
    float4 position : POSITION;
    float4 normal : NORMAL;
    float4 uv_layer : TEXCOORD0;
    float4 color : COLOR0;
};

float4 vs_main(VsIn inp) : SV_Position {
    // Invisible layers are culled on CPU via SceneLayerRanges.
    return mul(shadow_view_proj, float4(inp.position.xyz, 1.0));
}
