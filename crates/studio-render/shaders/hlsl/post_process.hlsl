// Final Cinema Grade: 5-tap Catmull-Rom + 4-tap DOF blend + CA + True AMD RCAS
// + Karis Bloom/WarmCore/Anamorphic Streak + 9-tap Log-Luminance Auto-Exposure
// + Vignette + True AgX (Inset + Contrast Poly + Split-Toning + Outset) / Anime Filmic
// + exact sRGB OETF + hash2 dither.
// Ported from `FINAL_FS` in `planner-engine.js` with transposed HLSL AgX matrices.
cbuffer FinalGradeCb : register(b0) {
    float4 px_flags;     // xy=1/rw,1/rh, z=use_agx(Real=1/Anime=0), w=use_catmull_rom
    float4 bloom_params; // x=bloom_str, y=warm_core, z=streak_str, w=dof_on
    float4 grade_params; // x=rcas_sharp, y=exposure, z=vignette, w=ca_strength
    float4 tone_flags;   // x=use_auto_exp, y=use_split_tone, z=time_sec, w=is_light_theme
    float4 sat_con_pad;  // x=sat, y=con, z=0, w=0
    float4 lift;
    float4 gain;
    float4 sh_tint;
    float4 hi_tint;
};

Texture2D<float4> color_tex : register(t0);
Texture2D<float4> bloom_tex : register(t1);
Texture2D<float4> streak_tex : register(t2);
Texture2D<float4> dof_tex : register(t3);
Texture2D<float4> avg_tex : register(t4);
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

float hash2(float2 p) {
    float3 q = frac(float3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return frac((q.x + q.y) * q.z);
}

// Transposed from GLSL column-major `mat3` so HLSL row-major `mul(M, v)` sums each row to ~1.0.
static const float3x3 AGX_INSET = float3x3(
    0.842479062253094,  0.0784335999999992, 0.0792237451477643,
    0.0423282422610123, 0.878468636469772,  0.0791661274605434,
    0.0423756549057051, 0.0784336,          0.879142973793104
);

static const float3x3 AGX_OUTSET = float3x3(
    1.19687900512017,   -0.0980208811401368, -0.0990297440797205,
   -0.0528968517574562,  1.15190312990417,  -0.0989611768448433,
   -0.0529716355144438, -0.0980434501171241,  1.15107367264116
);

float3 agx_encode(float3 v) {
    float3 x = mul(AGX_INSET, max(v, float3(0.0, 0.0, 0.0)));
    x = clamp((log2(max(x, float3(1e-8, 1e-8, 1e-8))) + 12.47393) / 16.5, 0.0, 1.0);
    float3 x2 = x * x;
    float3 x4 = x2 * x2;
    return 15.5 * x4 * x2
         - 40.14 * x4 * x
         + 31.96 * x4
         - 6.868 * x2 * x
         + 0.4298 * x2
         + 0.1191 * x
         - 0.00232;
}

float3 agx_decode(float3 v) {
    return pow(max(mul(AGX_OUTSET, v), float3(0.0, 0.0, 0.0)), float3(2.2, 2.2, 2.2));
}

float3 linear_to_srgb(float3 c) {
    float3 x = max(c, float3(0.0, 0.0, 0.0));
    float3 lo = x * 12.92;
    float3 hi = 1.055 * pow(x, float3(1.0 / 2.4, 1.0 / 2.4, 1.0 / 2.4)) - 0.055;
    return float3(
        (x.r <= 0.0031308) ? lo.r : hi.r,
        (x.g <= 0.0031308) ? lo.g : hi.g,
        (x.b <= 0.0031308) ? lo.b : hi.b
    );
}

float3 sample_hdr(float2 u, out float dk) {
    float3 c = max(color_tex.SampleLevel(linear_samp, clamp(u, 0.0, 1.0), 0.0).rgb, float3(0.0, 0.0, 0.0));
    dk = 0.0;
    if (bloom_params.w > 0.5) {
        uint dw, dh;
        dof_tex.GetDimensions(dw, dh);
        float2 k = 1.0 / max(float2(float(dw), float(dh)), float2(1.0, 1.0));
        float4 d = 0.25 * (
            dof_tex.SampleLevel(linear_samp, clamp(u + k * float2(0.5, 1.5), 0.0, 1.0), 0.0) +
            dof_tex.SampleLevel(linear_samp, clamp(u + k * float2(-1.5, 0.5), 0.0, 1.0), 0.0) +
            dof_tex.SampleLevel(linear_samp, clamp(u + k * float2(-0.5, -1.5), 0.0, 1.0), 0.0) +
            dof_tex.SampleLevel(linear_samp, clamp(u + k * float2(1.5, -0.5), 0.0, 1.0), 0.0)
        );
        dk = smoothstep(0.09, 0.34, d.a);
        c = lerp(c, max(d.rgb, float3(0.0, 0.0, 0.0)), dk);
    }
    return c;
}

float4 ps_main(VsOut inp) : SV_Target {
    float2 px = px_flags.xy;
    float2 q = inp.uv - 0.5;
    float r2 = dot(q, q);
    float dk = 0.0;
    float3 b0 = sample_hdr(inp.uv, dk);
    float3 c = b0;

    // 5-tap Catmull-Rom reconstruction for supersampled Ultra tier
    if (px_flags.w > 0.5 && dk < 0.5) {
        float2 s = inp.uv / px;
        float2 ce = floor(s - 0.5) + 0.5;
        float2 f = s - ce;
        float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
        float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
        float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
        float2 w3 = f * f * (-0.5 + 0.5 * f);
        float2 w12 = w1 + w2;
        float2 o12 = w2 / max(w12, float2(1e-5, 1e-5));
        float2 a = (ce - 1.0) * px;
        float2 b = (ce + o12) * px;
        float2 d = (ce + 2.0) * px;
        float3 r =
            color_tex.SampleLevel(linear_samp, clamp(float2(b.x, a.y), 0.0, 1.0), 0.0).rgb * w12.x * w0.y +
            color_tex.SampleLevel(linear_samp, clamp(float2(a.x, b.y), 0.0, 1.0), 0.0).rgb * w0.x * w12.y +
            color_tex.SampleLevel(linear_samp, clamp(b, 0.0, 1.0), 0.0).rgb * w12.x * w12.y +
            color_tex.SampleLevel(linear_samp, clamp(float2(d.x, b.y), 0.0, 1.0), 0.0).rgb * w3.x * w12.y +
            color_tex.SampleLevel(linear_samp, clamp(float2(b.x, d.y), 0.0, 1.0), 0.0).rgb * w12.x * w3.y;
        float w = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
        c = lerp(max(r / max(w, 1e-5), float3(0.0, 0.0, 0.0)), b0, dk * 2.0);
    }

    // Subtle radial chromatic aberration
    float ca_str = grade_params.w;
    if (ca_str > 0.00001) {
        float2 ca = q * r2 * ca_str;
        float unused_dk = 0.0;
        c.r += sample_hdr(inp.uv + ca, unused_dk).r - b0.r;
        c.b += sample_hdr(inp.uv - ca, unused_dk).b - b0.b;
        c = max(c, float3(0.0, 0.0, 0.0));
    }

    // True AMD FidelityFX RCAS adaptive contrast sharpening (no ringing on outlines!)
    float shp = clamp(grade_params.x, 0.0, 1.0) * (1.0 - saturate(dk / 0.6));
    if (shp > 0.01) {
        float3 e = c / (1.0 + max(c.r, max(c.g, c.b)));
        float3 mi = e;
        float3 ma = e;
        float3 su = float3(0.0, 0.0, 0.0);
        float2 offs[4] = {
            float2(1.0, 0.0), float2(-1.0, 0.0),
            float2(0.0, 1.0), float2(0.0, -1.0)
        };
        [unroll]
        for (int i = 0; i < 4; ++i) {
            float3 t = max(color_tex.SampleLevel(linear_samp, clamp(inp.uv + offs[i] * px, 0.0, 1.0), 0.0).rgb, float3(0.0, 0.0, 0.0));
            t /= 1.0 + max(t.r, max(t.g, t.b));
            mi = min(mi, t);
            ma = max(ma, t);
            su += t;
        }
        float3 a1 = mi / max(4.0 * ma, float3(1e-4, 1e-4, 1e-4));
        float3 a2 = (1.0 - ma) / min(4.0 * mi - 4.0, float3(-1e-3, -1e-3, -1e-3));
        float3 lb = max(-a1, a2);
        float lob = max(-0.1875, min(max(lb.r, max(lb.g, lb.b)), 0.0)) * shp;
        float3 sharpened = clamp((lob * su + e) / (4.0 * lob + 1.0), 0.0, 0.9995);
        c = sharpened / max(1.0 - max(sharpened.r, max(sharpened.g, sharpened.b)), 5e-4);
    }

    // Multi-level Karis Bloom + warm core + horizontal anamorphic streak
    float bloom_str = bloom_params.x;
    if (bloom_str > 0.001) {
        float3 bl = max(bloom_tex.SampleLevel(linear_samp, inp.uv, 0.0).rgb, float3(0.0, 0.0, 0.0));
        c += bl * bloom_str * 1.45;
        float warm_core = bloom_params.y;
        if (warm_core > 0.0001) {
            c += bl * float3(1.0, 0.62, 0.34) * warm_core;
        }
    }
    float streak_str = bloom_params.z;
    if (streak_str > 0.001) {
        float3 st = max(streak_tex.SampleLevel(linear_samp, inp.uv, 0.0).rgb, float3(0.0, 0.0, 0.0));
        c += st * float3(1.0, 0.96, 0.90) * streak_str;
    }

    // 9-tap log-luminance auto-exposure kept tight for consistent studio look
    float exp_scale = max(grade_params.y, 0.2);
    if (tone_flags.x > 0.5) {
        float s = 0.0;
        [unroll]
        for (int i = 0; i < 9; ++i) {
            float2 au = float2(float(i % 3), float(i / 3)) * 0.28 + 0.22;
            s += log2(max(luma(avg_tex.SampleLevel(linear_samp, au, 0.0).rgb), 0.005));
        }
        float av = exp2(s / 9.0);
        float target = (tone_flags.w > 0.5) ? 0.34 : 0.22;
        float auto_k = clamp(pow(target / max(av, 0.01), 0.20), 0.86, 1.18);
        exp_scale *= auto_k;
    }
    c *= exp_scale;

    // Subtle studio vignette
    c *= 1.0 - grade_params.z * smoothstep(0.18, 0.88, r2 * 1.55);

    // Tone mapping: true AgX + split-toning for Real PBR, porcelain filmic for Anime NPR
    bool use_split = tone_flags.y > 0.5;
    if (px_flags.z >= 0.5) {
        float3 graded = agx_encode(c);
        float l = luma(graded);
        if (use_split) {
            graded = lerp(float3(l, l, l), graded, sat_con_pad.x);
            graded += lerp(sh_tint.rgb, hi_tint.rgb, smoothstep(0.16, 0.66, l)) * smoothstep(0.0, 0.10, l);
            float3 lifted = max(graded * gain.rgb + lift.rgb * (1.0 - graded), float3(0.0, 0.0, 0.0));
            graded = pow(lifted, float3(sat_con_pad.y, sat_con_pad.y, sat_con_pad.y));
        }
        c = agx_decode(graded);
    } else {
        // Soft filmic shoulder preserving crisp porcelain highlights and rich shadows
        c = clamp(c / (c * 0.52 + 0.86), 0.0, 1.0);
        if (use_split) {
            float l = luma(c);
            c = max(c + lerp(sh_tint.rgb, hi_tint.rgb, smoothstep(0.20, 0.72, l)) * 0.35, float3(0.0, 0.0, 0.0));
        }
    }

    float3 srgb = linear_to_srgb(c);
    float dither = (hash2(inp.clip_pos.xy + frac(tone_flags.z) * 61.7) - 0.5) * 0.0035;
    return float4(saturate(srgb + dither), 1.0);
}
