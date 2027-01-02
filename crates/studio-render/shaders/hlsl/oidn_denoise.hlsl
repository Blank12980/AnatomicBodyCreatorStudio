// OIDN-guided auxiliary-buffer edge-preserving 5×5 B3-spline A-Trous wavelet denoiser.
// Ported from `OIDN_DENOISE_FS` in `planner-engine.js` with original `vUv`/`uv` mismatch fixed.
// Preserves `.a` (linear view-space depth) for downstream MRT TAA disocclusion.
cbuffer OidnCb : register(b0) {
    float4 px_step_str_near; // xy = 1/rw,1/rh, z = step_size, w = strength
    float4 near_far_pad;     // x = near_z, y = far_z, z = 0, w = 0
};

Texture2D<float4> color_tex : register(t0);
Texture2D<float4> albedo_tex : register(t1);
Texture2D<float4> normal_tex : register(t2);
Texture2D<float> depth_tex : register(t3);
SamplerState linear_samp : register(s0);
SamplerState point_samp : register(s1);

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

float lin_z(float d, float near_z, float far_z) {
    return (near_z * far_z) / max(far_z - d * (far_z - near_z), 1e-5);
}

float3 chroma(float3 c) {
    float3 pos = max(c, float3(0.0, 0.0, 0.0));
    return pos / max(luma(pos) + 0.05, 0.05);
}

float4 ps_main(VsOut inp) : SV_Target {
    float2 px = px_step_str_near.xy;
    float step_sz = max(px_step_str_near.z, 1.0);
    float strength = saturate(px_step_str_near.w);
    float near_z = max(near_far_pad.x, 0.01);
    float far_z = max(near_far_pad.y, near_z + 1.0);

    float4 c0 = color_tex.SampleLevel(point_samp, inp.uv, 0.0);
    float3 col0 = c0.rgb;
    float d0 = depth_tex.SampleLevel(point_samp, inp.uv, 0.0);
    if (d0 >= 0.9999 || strength <= 0.001) {
        return c0;
    }

    float z0 = lin_z(d0, near_z, far_z);
    float4 g0 = normal_tex.SampleLevel(point_samp, inp.uv, 0.0);
    float3 n0 = normalize(g0.xyz * 2.0 - 1.0 + float3(0.0, 0.0, 1e-5));
    float rough0 = saturate(g0.w);
    float3 alb0 = chroma(albedo_tex.SampleLevel(point_samp, inp.uv, 0.0).rgb);

    // Local 3×3 luminance variance to steer edge-preserving filtering
    float m1 = 0.0;
    float m2 = 0.0;
    [unroll]
    for (int dy = -1; dy <= 1; ++dy) {
        [unroll]
        for (int dx = -1; dx <= 1; ++dx) {
            float lv = luma(color_tex.SampleLevel(point_samp, clamp(inp.uv + float2(float(dx), float(dy)) * px, 0.0, 1.0), 0.0).rgb);
            m1 += lv;
            m2 += lv * lv;
        }
    }
    m1 /= 9.0;
    float var_l = max(0.0, m2 / 9.0 - m1 * m1);
    float sigma_l = max(0.06, sqrt(var_l) * 2.2 + 0.04);

    static const float k[3] = { 0.375, 0.25, 0.0625 };
    float3 sum = col0 * (k[0] * k[0]);
    float w_sum = k[0] * k[0];
    float inv_z = 1.0 / max(z0 * 0.06, 0.03);
    float rough_gate = lerp(0.35, 1.0, smoothstep(0.08, 0.55, rough0));
    float eff_str = saturate(strength * rough_gate);
    if (eff_str < 0.01) {
        return c0;
    }
    float l0 = luma(col0);

    [loop]
    for (int iy = -2; iy <= 2; ++iy) {
        [loop]
        for (int ix = -2; ix <= 2; ++ix) {
            if (ix == 0 && iy == 0) {
                continue;
            }
            float2 suv = clamp(inp.uv + float2(float(ix), float(iy)) * px * step_sz, 0.0, 1.0);
            float d = depth_tex.SampleLevel(point_samp, suv, 0.0);
            if (d >= 0.9999) {
                continue;
            }
            float3 c = color_tex.SampleLevel(linear_samp, suv, 0.0).rgb;
            float3 n = normalize(normal_tex.SampleLevel(point_samp, suv, 0.0).xyz * 2.0 - 1.0 + float3(0.0, 0.0, 1e-5));
            float3 alb = chroma(albedo_tex.SampleLevel(point_samp, suv, 0.0).rgb);
            float z = lin_z(d, near_z, far_z);

            float wn = pow(saturate(dot(n0, n)), 48.0);
            float wz = exp(-abs(z - z0) * inv_z);
            float wa = exp(-length(alb - alb0) * 6.5);
            float wl = exp(-abs(luma(c) - l0) / (sigma_l * (0.8 + eff_str * 2.0)));
            float wk = k[abs(ix)] * k[abs(iy)];
            float w = wk * wn * wz * wa * wl;
            sum += c * w;
            w_sum += w;
        }
    }

    float3 filtered = sum / max(w_sum, 1e-4);
    return float4(lerp(col0, filtered, eff_str), c0.a);
}
