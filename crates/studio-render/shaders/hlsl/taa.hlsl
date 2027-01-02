// MRT Temporal Anti-Aliasing with pixel-age history, 4-texel (minZ, maxZ) disocclusion,
// YCoCg variance clipping, and 5-tap Catmull-Rom history reconstruction.
// Ported from `TAA_FS` in `planner-engine.js` with DX12 [0,1] depth & Y-flipped UV reprojection.
cbuffer TaaCb : register(b0) {
    float4x4 inv_unjittered_vp;
    float4x4 prev_vp;
    float4 px_jitter;          // xy = 1/rw,1/rh, zw = jitter in pixels (offset subtracted during gather)
    float4 reset_alpha_params; // x = reset(1/0), y = alpha_static, z = alpha_moving, w = unused
};

Texture2D<float4> curr_tex : register(t0);
Texture2D<float4> hist_tex : register(t1);
Texture2D<float2> hist_z_tex : register(t2);
Texture2D<float> depth_tex : register(t3);
SamplerState linear_samp : register(s0);

struct VsOut {
    float4 clip_pos : SV_Position;
    float2 uv : TEXCOORD0;
};

struct PsOut {
    float4 color_age : SV_Target0; // rgb = HDR color, a = accumulated pixel age (1..96)
    float2 depth_rng : SV_Target1; // r = minZ, g = maxZ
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

float3 tm(float3 c) {
    return c / (1.0 + max(c.r, max(c.g, c.b)));
}

float3 it(float3 c) {
    return c / max(1e-3, 1.0 - max(c.r, max(c.g, c.b)));
}

float3 yc(float3 c) {
    return float3(
        dot(c, float3(0.25, 0.5, 0.25)),
        dot(c, float3(0.5, 0.0, -0.5)),
        dot(c, float3(-0.25, 0.5, -0.25))
    );
}

float3 cy(float3 c) {
    float t = c.x - c.z;
    return float3(t + c.y, c.x + c.z, t - c.y);
}

float4 sample_catmull_rom(float2 u, float2 ox) {
    static const float A = 0.62;
    float2 s = u / ox;
    float2 c = floor(s - 0.5) + 0.5;
    float2 f = s - c;
    float2 w0 = -A * f * (1.0 - f) * (1.0 - f);
    float2 w1 = 1.0 + f * f * ((2.0 - A) * f + A - 3.0);
    float2 w2 = f * (A + f * (3.0 - 2.0 * A + (A - 2.0) * f));
    float2 w3 = A * f * f * (f - 1.0);
    float2 w12 = w1 + w2;
    float2 o12 = w2 / max(w12, float2(1e-5, 1e-5));
    float2 a = (c - 1.0) * ox;
    float2 b = (c + o12) * ox;
    float2 d = (c + 2.0) * ox;
    float4 r =
        hist_tex.SampleLevel(linear_samp, clamp(float2(b.x, a.y), 0.0, 1.0), 0.0) * w12.x * w0.y +
        hist_tex.SampleLevel(linear_samp, clamp(float2(a.x, b.y), 0.0, 1.0), 0.0) * w0.x * w12.y +
        hist_tex.SampleLevel(linear_samp, clamp(b, 0.0, 1.0), 0.0) * w12.x * w12.y +
        hist_tex.SampleLevel(linear_samp, clamp(float2(d.x, b.y), 0.0, 1.0), 0.0) * w3.x * w12.y +
        hist_tex.SampleLevel(linear_samp, clamp(float2(b.x, d.y), 0.0, 1.0), 0.0) * w12.x * w3.y;
    float w = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return r / max(w, 1e-5);
}

PsOut ps_main(VsOut inp) {
    uint cw, ch;
    curr_tex.GetDimensions(cw, ch);
    int2 sz = int2(int(cw), int(ch));
    float2 px = px_jitter.xy;
    float2 jitter = px_jitter.zw;

    float2 st = inp.uv / px + jitter;
    float2 base = floor(st);
    float2 fr = st - base - 0.5;
    int2 bi = int2(base);

    float3 m1 = float3(0.0, 0.0, 0.0);
    float3 m2 = float3(0.0, 0.0, 0.0);
    float3 mn = float3(1e9, 1e9, 1e9);
    float3 mx = float3(-1e9, -1e9, -1e9);
    float3 c = float3(0.0, 0.0, 0.0);
    float ws = 0.0;
    float best = 0.0;
    float zn = 1e9;
    float zx = 0.0;

    [unroll]
    for (int y = -1; y <= 1; ++y) {
        [unroll]
        for (int x = -1; x <= 1; ++x) {
            int2 k = int2(x, y);
            int2 t = clamp(bi + k, int2(0, 0), sz - int2(1, 1));
            float4 s = curr_tex.Load(int3(t, 0));
            float3 q = yc(tm(min(max(s.rgb, float3(0.0, 0.0, 0.0)), float3(120.0, 120.0, 120.0))));
            m1 += q;
            m2 += q * q;
            mn = min(mn, q);
            mx = max(mx, q);
            float az = max(s.a, 0.05);
            zn = min(zn, az);
            zx = max(zx, az);
            float2 e = float2(k) - fr;
            float w = exp(-dot(e, e) * 2.2);
            c += q * w;
            ws += w;
            best = max(best, w);
        }
    }
    c /= max(ws, 1e-5);
    m1 /= 9.0;
    m2 /= 9.0;
    float3 sg = sqrt(max(m2 - m1 * m1, float3(0.0, 0.0, 0.0)));

    PsOut o;
    o.depth_rng = float2(zn, zx);

    // Unjittered DX12 reprojection
    float d = depth_tex.Load(int3(clamp(int2(inp.uv / px), int2(0, 0), sz - int2(1, 1)), 0));
    float4 clip = float4(inp.uv.x * 2.0 - 1.0, 1.0 - inp.uv.y * 2.0, d, 1.0);
    float4 wp = mul(inv_unjittered_vp, clip);
    float3 world_pos = wp.xyz / max(abs(wp.w), 1e-6);
    float4 pp = mul(prev_vp, float4(world_pos, 1.0));
    float2 pndc = pp.xy / max(abs(pp.w), 1e-6);
    float2 pu = float2(pndc.x * 0.5 + 0.5, 0.5 - pndc.y * 0.5);

    if (reset_alpha_params.x > 0.5 || pp.w <= 0.0 || pu.x < 0.0 || pu.x > 1.0 || pu.y < 0.0 || pu.y > 1.0) {
        o.color_age = float4(it(max(cy(c), float3(0.0, 0.0, 0.0))), 1.0);
        return o;
    }

    // 4-texel (minZ, maxZ) disocclusion test
    uint hw, hh;
    hist_z_tex.GetDimensions(hw, hh);
    int2 hsz = int2(int(hw), int(hh));
    float2 g0 = floor(pu / px - 0.5);
    float tol = 0.035 * zn + 0.03;
    float ok = 0.0;
    [unroll]
    for (int i = 0; i < 4; ++i) {
        int2 hp = clamp(int2(g0) + int2(i & 1, i >> 1), int2(0, 0), hsz - int2(1, 1));
        float2 z_rng = hist_z_tex.Load(int3(hp, 0));
        float miss = max(z_rng.x - zn, zn - z_rng.y);
        ok = max(ok, 1.0 - smoothstep(tol, tol * 2.2, miss));
    }

    float4 hs = sample_catmull_rom(pu, px);
    float3 q = yc(tm(max(hs.rgb, float3(0.0, 0.0, 0.0))));
    float n = clamp(hs.a, 1.0, 96.0) * lerp(0.08, 1.0, ok);
    float mo = length((pu - inp.uv) / px);

    float st1 = saturate((n - 6.0) / 26.0) * ok;
    float gm = lerp(1.05, 2.5, st1) * lerp(1.0, 0.72, saturate(mo * 0.08));
    float3 lo = min(m1 - gm * sg, lerp(m1, mn, 0.35 + 0.75 * st1));
    float3 hi = max(m1 + gm * sg, lerp(m1, mx, 0.35 + 0.75 * st1));
    float3 ce = (lo + hi) * 0.5;
    float3 ex = (hi - lo) * 0.5 + 1e-4;
    float3 v = q - ce;
    float3 av = abs(v / ex);
    float ma = max(av.x, max(av.y, av.z));
    if (ma > 1.0) {
        float e = saturate((ma - 1.0) * 1.5);
        float sf = lerp(lerp(1.0, 0.24, st1), 1.0, saturate(mo * 0.30 - 0.1));
        q = lerp(q, ce + v / ma, sf);
        n = min(n, lerp(lerp(60.0, 24.0, e), lerp(26.0, 10.0, e), sf));
    }

    float conf = saturate(best * 1.15);
    float alpha_s = reset_alpha_params.y;
    float alpha_m = reset_alpha_params.z;
    float a = max(1.0 / (n + 1.0), lerp(alpha_s, max(alpha_s, alpha_m), saturate(mo * 1.6))) * lerp(1.0, conf, saturate(n * 0.25));
    a = max(a, 0.018);
    float3 r = lerp(q, c, a);
    o.color_age = float4(it(max(cy(r), float3(0.0, 0.0, 0.0))), min(n + conf, 96.0));
    return o;
}
