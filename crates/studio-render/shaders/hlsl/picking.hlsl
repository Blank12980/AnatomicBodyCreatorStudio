cbuffer CameraCb : register(b0) {
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 camera_pos_time;
    float4 viewport_params;
};

struct VsIn {
    float4 position : POSITION; // xyz = world pos, w = part_id
    float4 normal : NORMAL;
    float4 uv_layer : TEXCOORD0;
    float4 color : COLOR0;
};

struct VsOut {
    float4 clip_pos : SV_Position;
    nointerpolation uint part_id : TEXCOORD0;
};

VsOut vs_main(VsIn inp) {
    VsOut o;
    o.clip_pos = mul(view_proj, float4(inp.position.xyz, 1.0));
    o.part_id = uint(round(max(inp.position.w, 0.0)));
    return o;
}

uint ps_main(VsOut inp) : SV_Target {
    return inp.part_id;
}
