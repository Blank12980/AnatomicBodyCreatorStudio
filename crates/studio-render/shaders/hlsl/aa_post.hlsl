// Post-tonemap Anti-Aliasing suite + Resolution-matched Depth Copy:
//   - ps_fxaa:        FXAA 3.11 Quality (`FXAA_FS`)
//   - ps_smaa_edge:   LUT-free SMAA 1x Pass 1 luma edge detection (`SMAA_EDGE_FS`)
//   - ps_smaa_weight: LUT-free SMAA 1x Pass 2 analytical trapezoid weights (`SMAA_WEIGHT_FS`)
//   - ps_smaa_blend:  LUT-free SMAA 1x Pass 3 neighborhood blend (`SMAA_BLEND_FS`)
//   - ps_depth_copy:  Copies scaled scene depth -> backbuffer-sized depth DSV for 3D Diegetic UI
cbuffer AaCb : register(b0) {
    float4 px_pad; // xy = 1/w,1/h, zw = unused
};

Texture2D<float4> tex0 : register(t0);
Texture2D<float4> tex1 : register(t1);
Texture2D<float> depth_src : register(t2);
Texture2DMS<float> depth_ms : register(t3);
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

// === FXAA 3.11 Quality ===
float4 ps_fxaa(VsOut inp) : SV_Target {
    float2 px = px_pad.xy;
    float2 uv = inp.uv;
    float3 rgb_m = tex0.SampleLevel(linear_samp, uv, 0.0).rgb;
    float3 rgb_n = tex0.SampleLevel(linear_samp, clamp(uv + float2(0.0, -px.y), 0.0, 1.0), 0.0).rgb;
    float3 rgb_s = tex0.SampleLevel(linear_samp, clamp(uv + float2(0.0, px.y), 0.0, 1.0), 0.0).rgb;
    float3 rgb_e = tex0.SampleLevel(linear_samp, clamp(uv + float2(px.x, 0.0), 0.0, 1.0), 0.0).rgb;
    float3 rgb_w = tex0.SampleLevel(linear_samp, clamp(uv + float2(-px.x, 0.0), 0.0, 1.0), 0.0).rgb;

    float lm = luma(rgb_m);
    float ln = luma(rgb_n);
    float ls = luma(rgb_s);
    float le = luma(rgb_e);
    float lw = luma(rgb_w);

    float lmin = min(lm, min(min(ln, ls), min(le, lw)));
    float lmax = max(lm, max(max(ln, ls), max(le, lw)));
    float rng = lmax - lmin;
    if (rng < max(0.0312, lmax * 0.125)) {
        return float4(rgb_m, 1.0);
    }

    float lnw = luma(tex0.SampleLevel(linear_samp, clamp(uv + float2(-px.x, -px.y), 0.0, 1.0), 0.0).rgb);
    float lne = luma(tex0.SampleLevel(linear_samp, clamp(uv + float2(px.x, -px.y), 0.0, 1.0), 0.0).rgb);
    float lsw = luma(tex0.SampleLevel(linear_samp, clamp(uv + float2(-px.x, px.y), 0.0, 1.0), 0.0).rgb);
    float lse = luma(tex0.SampleLevel(linear_samp, clamp(uv + float2(px.x, px.y), 0.0, 1.0), 0.0).rgb);

    float l_down_up = ln + ls;
    float l_left_right = lw + le;
    float l_left_corners = lnw + lsw;
    float l_down_corners = lsw + lse;
    float l_right_corners = lne + lse;
    float l_up_corners = lnw + lne;

    float edge_h = abs(-2.0 * lw + l_left_corners) + abs(-2.0 * lm + l_down_up) * 2.0 + abs(-2.0 * le + l_right_corners);
    float edge_v = abs(-2.0 * ln + l_up_corners) + abs(-2.0 * lm + l_left_right) * 2.0 + abs(-2.0 * ls + l_down_corners);
    bool is_horiz = edge_h >= edge_v;

    float l1 = is_horiz ? ls : lw;
    float l2 = is_horiz ? ln : le;
    float g1 = abs(l1 - lm);
    float g2 = abs(l2 - lm);
    bool is1_steepest = g1 >= g2;
    float grad_scaled = 0.25 * max(g1, g2);

    float step_len = is_horiz ? px.y : px.x;
    float l_local_avg = 0.5 * ((is1_steepest ? l1 : l2) + lm);
    if (is1_steepest) {
        step_len = -step_len;
    }

    float2 cur_uv = uv;
    if (is_horiz) { cur_uv.y -= step_len * 0.5; } else { cur_uv.x += step_len * 0.5; }

    float2 offset = is_horiz ? float2(px.x, 0.0) : float2(0.0, px.y);
    float2 uv1 = cur_uv - offset;
    float2 uv2 = cur_uv + offset;
    float l_end1 = luma(tex0.SampleLevel(linear_samp, clamp(uv1, 0.0, 1.0), 0.0).rgb) - l_local_avg;
    float l_end2 = luma(tex0.SampleLevel(linear_samp, clamp(uv2, 0.0, 1.0), 0.0).rgb) - l_local_avg;
    bool reached1 = abs(l_end1) >= grad_scaled;
    bool reached2 = abs(l_end2) >= grad_scaled;
    bool reached_both = reached1 && reached2;
    if (!reached1) { uv1 -= offset; }
    if (!reached2) { uv2 += offset; }

    if (!reached_both) {
        static const float q_steps[10] = { 1.0, 1.0, 1.5, 2.0, 2.0, 2.0, 2.0, 4.0, 8.0, 8.0 };
        [loop]
        for (int i = 0; i < 10; ++i) {
            if (!reached1) {
                l_end1 = luma(tex0.SampleLevel(linear_samp, clamp(uv1, 0.0, 1.0), 0.0).rgb) - l_local_avg;
            }
            if (!reached2) {
                l_end2 = luma(tex0.SampleLevel(linear_samp, clamp(uv2, 0.0, 1.0), 0.0).rgb) - l_local_avg;
            }
            reached1 = abs(l_end1) >= grad_scaled;
            reached2 = abs(l_end2) >= grad_scaled;
            reached_both = reached1 && reached2;
            if (!reached1) { uv1 -= offset * q_steps[i]; }
            if (!reached2) { uv2 += offset * q_steps[i]; }
            if (reached_both) { break; }
        }
    }

    float dist1 = is_horiz ? (uv.x - uv1.x) : (uv.y - uv1.y);
    float dist2 = is_horiz ? (uv2.x - uv.x) : (uv2.y - uv.y);
    bool is_dir1 = dist1 < dist2;
    float dist_min = min(dist1, dist2);
    float edge_thick = max(dist1 + dist2, 1e-6);
    float pixel_off = -dist_min / edge_thick + 0.5;
    bool is_center_smaller = lm < l_local_avg;
    bool correct_var = ((is_dir1 ? l_end1 : l_end2) < 0.0) != is_center_smaller;
    float edge_off = correct_var ? pixel_off : 0.0;

    float l_avg = (1.0 / 12.0) * (2.0 * (l_down_up + l_left_right) + l_left_corners + l_right_corners);
    float sub1 = saturate(abs(l_avg - lm) / max(rng, 1e-5));
    float sub2 = (-2.0 * sub1 + 3.0) * sub1 * sub1;
    float sub_off = sub2 * sub2 * 0.75;
    float final_off = max(edge_off, sub_off);

    float2 final_uv = uv;
    if (is_horiz) { final_uv.y -= final_off * step_len; } else { final_uv.x += final_off * step_len; }
    return float4(tex0.SampleLevel(linear_samp, clamp(final_uv, 0.0, 1.0), 0.0).rgb, 1.0);
}

float max_rgb_diff(float3 a, float3 b) {
    float3 d = abs(a - b);
    return max(d.r, max(d.g, d.b));
}

// === SMAA 1x Pass 1: Max-Channel RGB Color Edge Detection ===
float4 ps_smaa_edge(VsOut inp) : SV_Target {
    float2 px = px_pad.xy;
    float2 uv = inp.uv;
    float thr = 0.05;
    float3 C = tex0.SampleLevel(point_samp, uv, 0.0).rgb;
    float3 C_left = tex0.SampleLevel(point_samp, clamp(uv - float2(px.x, 0.0), 0.0, 1.0), 0.0).rgb;
    float3 C_top = tex0.SampleLevel(point_samp, clamp(uv - float2(0.0, px.y), 0.0, 1.0), 0.0).rgb;

    float2 d = float2(max_rgb_diff(C, C_left), max_rgb_diff(C, C_top));
    float2 edges = step(float2(thr, thr), d);
    if (dot(edges, float2(1.0, 1.0)) < 0.5) {
        return float4(0.0, 0.0, 0.0, 1.0);
    }
    float3 C_right = tex0.SampleLevel(point_samp, clamp(uv + float2(px.x, 0.0), 0.0, 1.0), 0.0).rgb;
    float3 C_bottom = tex0.SampleLevel(point_samp, clamp(uv + float2(0.0, px.y), 0.0, 1.0), 0.0).rgb;
    float3 C_left2 = tex0.SampleLevel(point_samp, clamp(uv - float2(2.0 * px.x, 0.0), 0.0, 1.0), 0.0).rgb;
    float3 C_top2 = tex0.SampleLevel(point_samp, clamp(uv - float2(0.0, 2.0 * px.y), 0.0, 1.0), 0.0).rgb;

    float2 d_max = max(d, float2(max_rgb_diff(C, C_right), max_rgb_diff(C, C_bottom)));
    d_max = max(d_max, float2(max_rgb_diff(C_left, C_left2), max_rgb_diff(C_top, C_top2)));
    float max_local = max(d_max.x, d_max.y);
    edges *= step(float2(0.5 * max_local, 0.5 * max_local), d);
    return float4(edges, 0.0, 1.0);
}

// Analytical signed trapezoid coverage returning (self_neg_blend_weight, prev_pos_blend_weight) in [0, 0.5].
// Uses separate integer crossing indicators so upward vs downward Z-staircases never cancel out.
float2 smaa_area_dir(float d1, float d2, float c1_neg, float c1_pos, float c2_neg, float c2_pos) {
    float span = d1 + d2 + 1.0;
    float m1 = max(step(0.5, c1_neg), step(0.5, c1_pos));
    float m2 = max(step(0.5, c2_neg), step(0.5, c2_pos));
    if (m1 + m2 < 0.5) {
        return float2(0.0, 0.0);
    }
    float y_l = 0.5 * (step(0.5, c1_pos) - step(0.5, c1_neg));
    float y_r = 0.5 * (step(0.5, c2_pos) - step(0.5, c2_neg));
    if (m1 > 0.5 && m2 < 0.5) {
        y_r = 0.0;
    } else if (m2 > 0.5 && m1 < 0.5) {
        y_l = 0.0;
    }
    float t0 = d1 / span;
    float t1 = (d1 + 1.0) / span;
    float h0 = lerp(y_l, y_r, t0);
    float h1 = lerp(y_l, y_r, t1);
    float a_neg = 0.0;
    float a_pos = 0.0;
    if (h0 * h1 >= 0.0) {
        float avg = 0.5 * (h0 + h1);
        a_pos = max(avg, 0.0);
        a_neg = max(-avg, 0.0);
    } else {
        float abs0 = abs(h0);
        float abs1 = abs(h1);
        float f = abs0 / max(abs0 + abs1, 1e-5);
        if (h0 > 0.0) {
            a_pos = 0.5 * abs0 * f;
            a_neg = 0.5 * abs1 * (1.0 - f);
        } else {
            a_neg = 0.5 * abs0 * f;
            a_pos = 0.5 * abs1 * (1.0 - f);
        }
    }
    return clamp(float2(a_pos, a_neg), 0.0, 0.5);
}

// === SMAA 1x Pass 2: LUT-free Analytical Directional Blending Weights ===
float4 ps_smaa_weight(VsOut inp) : SV_Target {
    float2 px = px_pad.xy;
    float2 uv = inp.uv;
    float2 e = tex0.SampleLevel(point_samp, uv, 0.0).rg;
    float4 weights = float4(0.0, 0.0, 0.0, 0.0);

    if (e.g > 0.5) {
        float d1 = 0.0;
        float d2 = 0.0;
        [loop]
        for (int i = 1; i <= 24; ++i) {
            float v = tex0.SampleLevel(point_samp, clamp(uv - float2(px.x * float(i), 0.0), 0.0, 1.0), 0.0).g;
            if (v < 0.5) { break; }
            d1 += 1.0;
        }
        [loop]
        for (int i = 1; i <= 24; ++i) {
            float v = tex0.SampleLevel(point_samp, clamp(uv + float2(px.x * float(i), 0.0), 0.0, 1.0), 0.0).g;
            if (v < 0.5) { break; }
            d2 += 1.0;
        }
        // Exact integer vertical crossing taps on top (y-1) and bottom (y) of left/right endpoints
        float lx = uv.x - px.x * d1;
        float rx = uv.x + px.x * (d2 + 1.0);
        float c_lt = tex0.SampleLevel(point_samp, clamp(float2(lx, uv.y - px.y), 0.0, 1.0), 0.0).r;
        float c_lb = tex0.SampleLevel(point_samp, clamp(float2(lx, uv.y), 0.0, 1.0), 0.0).r;
        float c_rt = tex0.SampleLevel(point_samp, clamp(float2(rx, uv.y - px.y), 0.0, 1.0), 0.0).r;
        float c_rb = tex0.SampleLevel(point_samp, clamp(float2(rx, uv.y), 0.0, 1.0), 0.0).r;
        weights.rg = smaa_area_dir(d1, d2, c_lt, c_lb, c_rt, c_rb);
    }

    if (e.r > 0.5) {
        float d1 = 0.0;
        float d2 = 0.0;
        [loop]
        for (int i = 1; i <= 24; ++i) {
            float v = tex0.SampleLevel(point_samp, clamp(uv - float2(0.0, px.y * float(i)), 0.0, 1.0), 0.0).r;
            if (v < 0.5) { break; }
            d1 += 1.0;
        }
        [loop]
        for (int i = 1; i <= 24; ++i) {
            float v = tex0.SampleLevel(point_samp, clamp(uv + float2(0.0, px.y * float(i)), 0.0, 1.0), 0.0).r;
            if (v < 0.5) { break; }
            d2 += 1.0;
        }
        // Exact integer horizontal crossing taps on left (x-1) and right (x) of top/bottom endpoints
        float ty = uv.y - px.y * d1;
        float by = uv.y + px.y * (d2 + 1.0);
        float c_tl = tex0.SampleLevel(point_samp, clamp(float2(uv.x - px.x, ty), 0.0, 1.0), 0.0).g;
        float c_tr = tex0.SampleLevel(point_samp, clamp(float2(uv.x, ty), 0.0, 1.0), 0.0).g;
        float c_bl = tex0.SampleLevel(point_samp, clamp(float2(uv.x - px.x, by), 0.0, 1.0), 0.0).g;
        float c_br = tex0.SampleLevel(point_samp, clamp(float2(uv.x, by), 0.0, 1.0), 0.0).g;
        weights.ba = smaa_area_dir(d1, d2, c_tl, c_tr, c_bl, c_br);
    }

    return weights;
}

// === SMAA 1x Pass 3: Neighborhood Blending ===
float4 ps_smaa_blend(VsOut inp) : SV_Target {
    float2 px = px_pad.xy;
    float2 uv = inp.uv;
    float4 a;
    a.x = tex1.SampleLevel(point_samp, clamp(uv + float2(px.x, 0.0), 0.0, 1.0), 0.0).a;
    a.y = tex1.SampleLevel(point_samp, clamp(uv + float2(0.0, px.y), 0.0, 1.0), 0.0).g;
    float2 wz = tex1.SampleLevel(point_samp, uv, 0.0).rb;
    a.z = wz.y;
    a.w = wz.x;

    if (dot(a, float4(1.0, 1.0, 1.0, 1.0)) < 1e-4) {
        return float4(tex0.SampleLevel(point_samp, uv, 0.0).rgb, 1.0);
    }

    bool use_h = max(a.x, a.z) > max(a.y, a.w);
    float4 bo = use_h ? float4(a.x, 0.0, a.z, 0.0) : float4(0.0, a.y, 0.0, a.w);
    float2 bw = use_h ? float2(a.x, a.z) : float2(a.y, a.w);
    bw /= max(bw.x + bw.y, 1e-5);

    float2 uv1 = clamp(uv + bo.xy * px, 0.0, 1.0);
    float2 uv2 = clamp(uv - bo.zw * px, 0.0, 1.0);
    float3 col = bw.x * tex0.SampleLevel(linear_samp, uv1, 0.0).rgb
               + bw.y * tex0.SampleLevel(linear_samp, uv2, 0.0).rgb;
    return float4(col, 1.0);
}

// === Scaled Depth Copy for Pixel-Exact 3D Diegetic UI Occlusion ===
float ps_depth_copy(VsOut inp) : SV_Depth {
    return depth_src.SampleLevel(point_samp, inp.uv, 0.0);
}

// === Hardware 4x MSAA Depth Resolve (Conservative Closest Sample) ===
float ps_depth_resolve_msaa(VsOut inp) : SV_Depth {
    int2 coord = int2(inp.clip_pos.xy);
    float d0 = depth_ms.Load(coord, 0);
    float d1 = depth_ms.Load(coord, 1);
    float d2 = depth_ms.Load(coord, 2);
    float d3 = depth_ms.Load(coord, 3);
    return min(min(d0, d1), min(d2, d3));
}

// === Premultiplied Composite of 4x MSAA-Resolved 3D Diegetic UI Over Backbuffer ===
float4 ps_ui_composite(VsOut inp) : SV_Target {
    return tex0.SampleLevel(point_samp, inp.uv, 0.0);
}
