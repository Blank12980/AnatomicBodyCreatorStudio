// Multi-level Karis-weighted 13-tap Downsample (`ps_down`), 9-tap Tent Upsample (`ps_up`),
// and horizontal Anamorphic Streak (`ps_streak`).
// Ported from `DOWN_FS`, `UP_FS`, and `STRK_FS` in `planner-engine.js`.
cbuffer BloomCb : register(b0) {
    float4 px_param0; // xy = 1/src_w,1/src_h, z = karis_flag(0/1) or up_weight or spread, w = threshold
    float4 param1;    // x = taps (for streak) or mip_level, yzw = unused
};

Texture2D<float4> src_tex : register(t0);
Texture2D<float4> base_tex : register(t1);
SamplerState linear_samp : register(s0);

struct VsOut {
    float4 clip_pos : SV_Position;
    float2 uv : TEXCOORD0;
};

VsOut vs_main(uint idx : SV_VertexID) {
    float2 pos[3] = {
        float2(-1.0, -1.0),
        float2(3.0, -1.0),
        float2(-1.0, 3.0)
    };
    VsOut o;
    float2 p = pos[idx];
    o.clip_pos = float4(p, 0.0, 1.0);
    o.uv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return o;
}

float luma(float3 c) {
    return dot(c, float3(0.2126, 0.7152, 0.0722));
}

float3 samp_src(float2 uv, float2 px, float2 k, float apply_knee) {
    float3 c = min(max(src_tex.SampleLevel(linear_samp, clamp(uv + k * px, 0.0, 1.0), 0.0).rgb, float3(0.0, 0.0, 0.0)), float3(120.0, 120.0, 120.0));
    if (apply_knee > 0.5) {
        c *= smoothstep(0.95, 1.90, luma(c));
    }
    return c;
}

float4 ps_down(VsOut inp) : SV_Target {
    float2 px = px_param0.xy;
    float karis = px_param0.z;
    float3 a = samp_src(inp.uv, px, float2(-2.0,  2.0), karis);
    float3 b = samp_src(inp.uv, px, float2( 0.0,  2.0), karis);
    float3 c = samp_src(inp.uv, px, float2( 2.0,  2.0), karis);
    float3 d = samp_src(inp.uv, px, float2(-2.0,  0.0), karis);
    float3 e = samp_src(inp.uv, px, float2( 0.0,  0.0), karis);
    float3 f = samp_src(inp.uv, px, float2( 2.0,  0.0), karis);
    float3 g = samp_src(inp.uv, px, float2(-2.0, -2.0), karis);
    float3 h = samp_src(inp.uv, px, float2( 0.0, -2.0), karis);
    float3 i = samp_src(inp.uv, px, float2( 2.0, -2.0), karis);
    float3 j = samp_src(inp.uv, px, float2(-1.0,  1.0), karis);
    float3 k = samp_src(inp.uv, px, float2( 1.0,  1.0), karis);
    float3 l = samp_src(inp.uv, px, float2(-1.0, -1.0), karis);
    float3 m = samp_src(inp.uv, px, float2( 1.0, -1.0), karis);

    if (karis > 0.5) {
        float3 g0 = (a + b + d + e) * 0.25;
        float3 g1 = (b + c + e + f) * 0.25;
        float3 g2 = (d + e + g + h) * 0.25;
        float3 g3 = (e + f + h + i) * 0.25;
        float3 g4 = (j + k + l + m) * 0.25;
        float w0 = 0.125 / (1.0 + luma(g0));
        float w1 = 0.125 / (1.0 + luma(g1));
        float w2 = 0.125 / (1.0 + luma(g2));
        float w3 = 0.125 / (1.0 + luma(g3));
        float w4 = 0.500 / (1.0 + luma(g4));
        return float4((g0 * w0 + g1 * w1 + g2 * w2 + g3 * w3 + g4 * w4) / max(w0 + w1 + w2 + w3 + w4, 1e-5), 1.0);
    }
    return float4(e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125, 1.0);
}

float4 ps_up(VsOut inp) : SV_Target {
    float2 px = px_param0.xy;
    float weight = saturate(px_param0.z);
    float3 c = float3(0.0, 0.0, 0.0);
    [unroll]
    for (int y = -1; y <= 1; ++y) {
        [unroll]
        for (int x = -1; x <= 1; ++x) {
            float w = ((x == 0) ? 2.0 : 1.0) * ((y == 0) ? 2.0 : 1.0) / 16.0;
            c += w * src_tex.SampleLevel(linear_samp, clamp(inp.uv + float2(float(x), float(y)) * px, 0.0, 1.0), 0.0).rgb;
        }
    }
    float3 b = base_tex.SampleLevel(linear_samp, inp.uv, 0.0).rgb;
    return float4(lerp(b, c, weight), 1.0);
}

float4 ps_streak(VsOut inp) : SV_Target {
    float2 px = px_param0.xy;
    float spread = max(px_param0.z, 0.5);
    float threshold = px_param0.w;
    int taps = int(round(clamp(param1.x, 1.0, 12.0)));
    float3 c = float3(0.0, 0.0, 0.0);
    float w = 0.0;
    [loop]
    for (int i = -12; i <= 12; ++i) {
        if (i < -taps || i > taps) {
            continue;
        }
        float x = float(i);
        float k = exp(-abs(x) * 0.17);
        float2 su = clamp(inp.uv + float2(x * spread * px.x, 0.0), 0.0, 1.0);
        float3 sc = src_tex.SampleLevel(linear_samp, su, 0.0).rgb;
        if (threshold > 0.0) {
            sc *= smoothstep(threshold, threshold * 2.8, luma(sc));
        }
        c += min(max(sc, float3(0.0, 0.0, 0.0)), float3(60.0, 60.0, 60.0)) * k;
        w += k;
    }
    return float4(c / max(w, 1e-5), 1.0);
}
