cbuffer CameraCb : register(b0) {
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 camera_pos_time;
    float4 viewport_params;
};

cbuffer MatCb : register(b1) {
    float4 light_dir_azimuth;
    float4 accent_color;
    float4 skin_base;
    float4 skin_shadow;
    float4 render_params;
    float4 flags_fx;
    float4 bg_params;
};

struct VsIn {
    float4 position : POSITION;
    float4 normal : NORMAL;
    float4 uv_layer : TEXCOORD0;
    float4 color : COLOR0;
};

struct VsOut {
    float4 clip_pos : SV_Position;
    float3 world_normal : TEXCOORD0;
    nointerpolation uint layer_id : TEXCOORD1;
};

VsOut vs_main(VsIn inp) {
    VsOut o;
    o.clip_pos = mul(view_proj, float4(inp.position.xyz, 1.0));
    o.world_normal = normalize(inp.normal.xyz + float3(1e-6, 0.0, 0.0));
    o.layer_id = uint(clamp(floor(inp.uv_layer.z + 1e-4), 0.0, 5.0));
    return o;
}

float4 ps_main(VsOut inp) : SV_Target {
    if (inp.layer_id != 2u) {
        discard;
    }
    float3 n = normalize(inp.world_normal);
    float3 v = float3(0.0, 0.0, 1.0);
    float edge = 1.0 - abs(dot(n, v));
    float hatch = step(0.5, frac((inp.clip_pos.x + inp.clip_pos.y) * 0.14));
    float3 paper = skin_base.rgb;
    float3 ink = skin_shadow.rgb;
    float3 col = lerp(paper, ink, clamp(edge * 1.15 + hatch * (1.0 - smoothstep(0.25, 0.65, dot(n, normalize(float3(0.4, 0.6, 0.7))))) * 0.35, 0.0, 0.92));
    return float4(col, 1.0);
}
