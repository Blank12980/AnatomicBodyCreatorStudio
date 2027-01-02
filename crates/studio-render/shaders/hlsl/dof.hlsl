// Half-res Circle-of-Confusion downsample (`ps_coc`) + 44-tap Golden-Angle Portrait DOF (`ps_dof`).
// Ported from `COC_FS` and `DOF_FS` in `planner-engine.js` with DX12 [0,1] depth.
cbuffer DofCb : register(b0) {
    float4 px_focus_aperture; // xy = 1/tex_w,1/tex_h, z = focus_dist, w = aperture
    float4 near_far_rad_frm;  // x = near_z, y = far_z, z = max_radius, w = frame_index
};

Texture2D<float4> color_tex : register(t0);
Texture2D<float> depth_tex : register(t1);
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

float ign(float2 p) {
    return frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715))));
}

float linearize_depth(float d, float n, float f) {
    return (n * f) / max(f - d * (f - n), 1e-5);
}

float4 ps_coc(VsOut inp) : SV_Target {
    float2 px = px_focus_aperture.xy;
    float focus_dist = max(px_focus_aperture.z, 0.25);
    float aperture = px_focus_aperture.w;
    float near_z = max(near_far_rad_frm.x, 0.01);
    float far_z = max(near_far_rad_frm.y, near_z + 1.0);

    float3 c = float3(0.0, 0.0, 0.0);
    float m = 0.0;
    [unroll]
    for (int i = 0; i < 4; ++i) {
        float2 su = clamp(inp.uv + (float2(float(i & 1), float(i >> 1)) - 0.5) * px, 0.0, 1.0);
        float z = max(linearize_depth(depth_tex.SampleLevel(point_samp, su, 0.0), near_z, far_z), 0.1);
        float k = clamp(aperture * (z - focus_dist) / z * 36.0, -1.0, 1.0);
        c += min(max(color_tex.SampleLevel(linear_samp, su, 0.0).rgb, float3(0.0, 0.0, 0.0)), float3(40.0, 40.0, 40.0));
        if (abs(k) > abs(m)) {
            m = k;
        }
    }
    return float4(c * 0.25, m);
}

float4 ps_dof(VsOut inp) : SV_Target {
    float2 px = px_focus_aperture.xy;
    float max_radius = max(near_far_rad_frm.z, 1.0);
    float frame = near_far_rad_frm.w;

    float4 c = color_tex.SampleLevel(linear_samp, inp.uv, 0.0);
    float3 s = c.rgb;
    float w = 1.0;
    float cc = abs(c.a) * max_radius;
    float a = ign(inp.clip_pos.xy + frame * 5.588) * 6.2831853;
    float bl = abs(c.a);

    [loop]
    for (int i = 1; i < 44; ++i) {
        float r = sqrt(float(i) / 44.0) * max_radius;
        float t = a + float(i) * 2.39996323;
        float2 su = clamp(inp.uv + float2(cos(t), sin(t)) * r * px, 0.0, 1.0);
        float4 q = color_tex.SampleLevel(linear_samp, su, 0.0);
        float k = abs(q.a) * max_radius;
        if (q.a > c.a) {
            k = min(k, cc * 2.0);
        }
        float e = smoothstep(r - 1.5, r + 1.5, k);
        s += lerp(s / w, q.rgb, e);
        w += 1.0;
        if (q.a < 0.0) {
            bl = max(bl, abs(q.a) * e);
        }
    }
    return float4(s / w, bl);
}
