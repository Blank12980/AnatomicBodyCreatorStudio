// Renders BOTH physical 3D diegetic UI housings/knobs/cubes (mode 0)
// and crisp emissive HiDPI Cyrillic UI screen quads (mode 1).
cbuffer CameraCb : register(b0) {
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 camera_pos_time;
    float4 viewport_params;
};

cbuffer PanelCb : register(b1) {
    float4x4 model;
    float4 tint;
    float4 ui_params; // x=mode (0=solid 3D housing, 1=textured screen), y=hover_glow, z=is_light_theme, w=premultiplied_msaa
};

Texture2D<float4> screen_tex : register(t0);
SamplerState linear_samp : register(s0);

struct VsIn {
    float4 position : POSITION;
    float4 normal : NORMAL;
    float4 uv_layer : TEXCOORD0;
    float4 color : COLOR0;
};

struct VsOut {
    float4 clip_pos : SV_Position;
    float3 world_pos : TEXCOORD0;
    float3 world_normal : TEXCOORD1;
    float2 uv : TEXCOORD2;
    float4 base_color : COLOR0;
};

float3 linear_to_srgb(float3 c) {
    float3 x = max(c, 0.0);
    return pow(x, 1.0 / 2.2);
}

VsOut vs_main(VsIn inp) {
    VsOut o;
    float4 wp = mul(model, float4(inp.position.xyz, 1.0));
    o.world_pos = wp.xyz;
    o.world_normal = normalize(mul((float3x3)model, inp.normal.xyz) + float3(1e-6, 0.0, 0.0));
    o.clip_pos = mul(view_proj, wp);
    o.uv = inp.uv_layer.xy;
    o.base_color = inp.color;
    return o;
}

float4 ps_main(VsOut inp) : SV_Target {
    if (ui_params.x > 0.5) {
        // Direct sRGB crisp output onto swapchain or 4x MSAA UI target (untouched by SSAO/Bloom/AgX)
        float4 tex = screen_tex.Sample(linear_samp, inp.uv);
        float2 fw = max(fwidth(inp.uv), float2(1e-4, 1e-4));
        float2 edge_dist = min(inp.uv, 1.0 - inp.uv) / fw;
        float feather = saturate(min(edge_dist.x, edge_dist.y));
        float alpha = saturate(tex.a * tint.a * feather);
        float3 col = tex.rgb * tint.rgb;
        float sheen = (1.0 - abs(inp.uv.x - 0.5) * 1.8) * (1.0 - inp.uv.y) * 0.025;
        col += float3(sheen, sheen, sheen);
        float edge = max(1.0 - smoothstep(0.0, 0.015, min(inp.uv.x, 1.0 - inp.uv.x)),
                         1.0 - smoothstep(0.0, 0.018, min(inp.uv.y, 1.0 - inp.uv.y)));
        col += tint.rgb * edge * ui_params.y * 0.22;
        col = clamp(col, 0.0, 1.0);
        if (ui_params.w > 0.5) {
            return float4(col * alpha, alpha);
        }
        return float4(col, alpha);
    }

    // Physical 3D panel housing / metallic bevel / 3D slider knob / 3D accent color cube (sRGB encoded)
    float3 n = normalize(inp.world_normal);
    float3 v = normalize(camera_pos_time.xyz - inp.world_pos);
    float3 l = normalize(float3(0.45, 0.72, 0.62));
    float3 h = normalize(l + v);
    float ndl = max(dot(n, l), 0.0);
    float ndh = max(dot(n, h), 0.0);
    float rim = pow(1.0 - max(dot(n, v), 0.0), 3.0);
    float3 base = inp.base_color.rgb * tint.rgb;
    float3 lit = base * (0.42 + ndl * 0.62) + float3(0.32, 0.34, 0.36) * pow(ndh, 32.0) * 0.45 + base * rim * 0.22;
    return float4(clamp(linear_to_srgb(lit + base * ui_params.y * 0.28), 0.0, 1.0), 1.0);
}
