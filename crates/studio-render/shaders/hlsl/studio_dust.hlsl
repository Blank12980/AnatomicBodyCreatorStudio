// Post-TAA floating studio dust motes (instanced camera-facing billboard quads via SV_VertexID/SV_InstanceID).
// Depth-tested against scene depth, lit by shadow_map, modulated by seamless 3D tileable noise.
// Ported conceptually from `DUST_VS`/`DUST_FS` in `planner-engine.js` so motes never leave TAA trails.
cbuffer CameraCb : register(b0) {
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 camera_pos_time;
    float4 viewport_params;
};

cbuffer DustCb : register(b1) {
    float4x4 shadow_view_proj;
    float4 color_opacity; // rgb = dust linear tint, a = opacity
};

Texture2D<float> shadow_map : register(t0);
Texture2D<float> depth_tex : register(t1);
Texture3D<float> noise_3d : register(t2);
SamplerComparisonState shadow_samp : register(s0);
SamplerState point_samp : register(s1);
SamplerState wrap_linear_samp : register(s2);

struct VsOut {
    float4 clip_pos : SV_Position;
    float2 quad_uv : TEXCOORD0;
    float3 world_pos : TEXCOORD1;
    float alpha : TEXCOORD2;
};

float hash1(float n) {
    return frac(sin(n * 127.1 + 311.7) * 43758.5453123);
}

VsOut vs_main(uint vid : SV_VertexID, uint iid : SV_InstanceID) {
    static const float2 corners[6] = {
        float2(-1.0, -1.0), float2( 1.0, -1.0), float2( 1.0,  1.0),
        float2(-1.0, -1.0), float2( 1.0,  1.0), float2(-1.0,  1.0)
    };
    float fi = float(iid) + 1.0;
    float s0 = hash1(fi);
    float s1 = hash1(fi + 17.3);
    float s2 = hash1(fi + 41.9);
    float s3 = hash1(fi + 93.7);
    float t = camera_pos_time.w;

    // 3D studio drift volume around the hero
    float3 base_p = float3(
        lerp(-2.2, 2.2, s0),
        lerp(0.12, 2.45, s1),
        lerp(-1.8, 1.8, s2)
    );
    float y_span = 2.33;
    float3 p = base_p;
    p.x += sin(t * 0.16 + s3 * 43.1) * 0.18;
    p.y = 0.12 + fmod(base_p.y - 0.12 + t * (0.018 + 0.020 * s3), y_span);
    p.z += cos(t * 0.14 + s0 * 29.7) * 0.18;

    // Build camera-facing billboard basis
    float3 fwd = normalize(camera_pos_time.xyz - p + float3(0.0, 0.0, 1e-5));
    float3 right = normalize(cross(float3(0.0, 1.0, 0.0), fwd) + float3(1e-5, 0.0, 0.0));
    float3 up = cross(fwd, right);
    float dist = length(camera_pos_time.xyz - p);
    float size_m = lerp(0.0028, 0.0068, frac(s3 * 13.7));
    float2 q = corners[vid];
    float3 wp = p + (right * q.x + up * q.y) * size_m;

    VsOut o;
    o.clip_pos = mul(view_proj, float4(wp, 1.0));
    o.quad_uv = q;
    o.world_pos = wp;
    float pulse = 0.35 + 0.65 * sin(t * (0.8 + s3 * 0.9) + s3 * 50.0);
    o.alpha = pulse * smoothstep(0.45, 1.4, dist) * (1.0 - smoothstep(6.0, 11.5, dist));
    return o;
}

float4 ps_main(VsOut inp) : SV_Target {
    float r2 = dot(inp.quad_uv, inp.quad_uv);
    if (r2 > 1.0) {
        discard;
    }
    float2 screen_uv = inp.clip_pos.xy / max(viewport_params.xy, float2(1.0, 1.0));
    float scene_d = depth_tex.SampleLevel(point_samp, clamp(screen_uv, 0.0, 1.0), 0.0);
    if (scene_d < inp.clip_pos.z) {
        discard;
    }

    float4 sc = mul(shadow_view_proj, float4(inp.world_pos, 1.0));
    float lit = 0.35;
    if (sc.w > 0.0) {
        float3 ndc = sc.xyz / sc.w;
        float2 suv = float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (suv.x >= 0.0 && suv.x <= 1.0 && suv.y >= 0.0 && suv.y <= 1.0 && ndc.z >= 0.0 && ndc.z <= 1.0) {
            lit = lerp(0.18, 1.0, shadow_map.SampleCmpLevelZero(shadow_samp, suv, ndc.z - 0.002));
        }
    }
    float n = noise_3d.SampleLevel(wrap_linear_samp, inp.world_pos * 0.45 + float3(0.0, camera_pos_time.w * 0.02, 0.0), 0.0);
    float soft = exp(-r2 * 3.0) * (1.0 - r2);
    float a = soft * inp.alpha * color_opacity.a * (0.45 + 0.55 * n);
    return float4(color_opacity.rgb * lit * a, a);
}
