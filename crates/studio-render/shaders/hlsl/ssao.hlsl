// Multi-Slice Horizon GTAO (`ps_main`) + Depth-Aware Bilateral AO Blur (`ps_bilateral`)
// Ported from `GTAO_FS` and `AOBL_FS` in `planner-engine.js` with DX12 [0,1] depth & Y-flipped UV.
cbuffer GtaoCb : register(b0) {
    float4x4 inv_proj;
    float4 px_scale_radius_frame;    // xy=1/ao_w,1/ao_h, z=world_radius, w=frame_index
    float4 slices_steps_str_near;    // x=slices, y=steps, z=proj_scale, w=near_z
    float4 far_strength_pad;         // x=far_z, y=strength, z=0, w=0
};

Texture2D<float> tex0 : register(t0);   // ps_main: depth_tex, ps_bilateral: raw_ao_tex
Texture2D<float4> tex1 : register(t1);  // ps_main: gbuf_normal, ps_bilateral: depth_tex
SamplerState point_samp : register(s0);

static const float PI = 3.14159265359;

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

float3 view_pos_from_depth(float2 uv, float d) {
    float4 clip = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    float4 vp = mul(inv_proj, clip);
    return vp.xyz / max(abs(vp.w), 1e-6);
}

float4 ps_main(VsOut inp) : SV_Target {
    int slices = int(round(clamp(slices_steps_str_near.x, 0.0, 4.0)));
    int steps = int(round(clamp(slices_steps_str_near.y, 0.0, 8.0)));
    float strength = clamp(far_strength_pad.y, 0.0, 1.0);
    if (slices <= 0 || steps <= 0 || strength <= 0.005) {
        return float4(1.0, 1.0, 1.0, 1.0);
    }

    float d = tex0.SampleLevel(point_samp, inp.uv, 0.0);
    if (d >= 0.99995) {
        return float4(1.0, 1.0, 1.0, 1.0);
    }

    float3 P = view_pos_from_depth(inp.uv, d);
    float3 N = normalize(tex1.SampleLevel(point_samp, inp.uv, 0.0).rgb * 2.0 - 1.0 + float3(0.0, 0.0, 1e-5));
    float3 V = normalize(-P);
    float dist = max(-P.z, 0.05);
    float radius = max(px_scale_radius_frame.z, 0.08);
    float proj_scale = max(slices_steps_str_near.z, 0.25);
    float pr = clamp(radius * proj_scale / dist, 0.004, 0.16);
    float frame = px_scale_radius_frame.w;
    // Stratify over the same 4x4 footprint as the bilateral resolve. A
    // second, independent rotation decorrelates the ray radii from azimuth.
    uint2 cell = uint2(inp.clip_pos.xy);
    float rotation = ign(float2(cell >> 2));
    float sequence = float((cell.x & 3u) + ((cell.y & 3u) << 2u));
    float n1 = frac(sequence * 0.618034 + rotation + frac(frame*0.381966));
    float n2 = frac(sequence * 0.3125 + ign(float2(cell.yx >> 2)) + frac(frame*0.754878));
    float2 px = px_scale_radius_frame.xy;
    float aspect = (px.y > 0.0) ? (px.x / px.y) : 1.0;

    float vis = 0.0;
    [loop]
    for (int s = 0; s < 4; ++s) {
        if (s >= slices) {
            break;
        }
        float a = (float(s) + n1) / float(slices) * PI;
        float2 w = float2(cos(a), sin(a));
        float3 dv = float3(w, 0.0);
        float3 ax = cross(dv, V);
        float ax_len = max(dot(ax, ax), 1e-5);
        float3 pn = N - ax * (dot(N, ax) / ax_len);
        float ln = length(pn);
        float cn = clamp(dot(pn, V) / max(ln, 1e-4), -1.0, 1.0);
        float3 proj_dir = dv - V * dot(dv, V);
        float sgn = (dot(pn, normalize(proj_dir + float3(1e-5, 0.0, 0.0))) >= 0.0) ? 1.0 : -1.0;
        float ang = acos(cn) * sgn;

        float h0 = 0.0;
        float h1_raw = 0.0;
        [loop]
        for (int k = 0; k < 2; ++k) {
            float sg = (k == 0) ? 1.0 : -1.0;
            float mx = -1.0;
            [loop]
            for (int j = 0; j < 8; ++j) {
                if (j >= steps) {
                    break;
                }
                float t = (float(j) + n2) / float(steps);
                t = t * t + 0.004;
                // DX12 UV y goes downward, flip w.y relative to view space
                float2 su = inp.uv + float2(w.x, -w.y) * sg * t * pr * float2(aspect, 1.0);
                if (su.x < 0.0 || su.y < 0.0 || su.x > 1.0 || su.y > 1.0) {
                    break;
                }
                float sd = tex0.SampleLevel(point_samp, su, 0.0);
                if (sd >= 0.99995) {
                    continue;
                }
                float3 S = view_pos_from_depth(su, sd) - P;
                float sl = max(length(S), 1e-4);
                float c = dot(S, V) / sl;
                float fo = saturate(1.0 - (sl * sl) / (radius * radius));
                mx = max(mx, lerp(-1.0, c, fo));
            }
            float hk = acos(clamp(mx, -1.0, 1.0));
            if (k == 0) { h0 = hk; } else { h1_raw = hk; }
        }
        float a1 = ang + max(-h1_raw - ang, -PI * 0.5);
        float a2 = ang + min(h0 - ang, PI * 0.5);
        vis += ln * 0.25 * (
            (cn + 2.0 * a1 * sin(ang) - cos(2.0 * a1 - ang)) +
            (cn + 2.0 * a2 * sin(ang) - cos(2.0 * a2 - ang))
        );
    }
    vis /= float(max(slices, 1));
    float ao = saturate(pow(saturate(vis), 1.32));
    ao = lerp(1.0, ao, strength);
    return float4(ao, ao, ao, 1.0);
}

float4 ps_bilateral(VsOut inp) : SV_Target {
    float near_z = max(slices_steps_str_near.w, 0.01);
    float far_z = max(far_strength_pad.x, near_z + 1.0);
    float2 px = px_scale_radius_frame.xy;
    float d0 = tex1.SampleLevel(point_samp, inp.uv, 0.0).r;
    if (d0 >= 0.99995) {
        return float4(1.0, 1.0, 1.0, 1.0);
    }
    float z = linearize_depth(d0, near_z, far_z);
    float s = 0.0;
    float w = 0.0;
    [unroll]
    for (int y = -2; y <= 1; ++y) {
        [unroll]
        for (int x = -2; x <= 1; ++x) {
            float2 su = clamp(inp.uv + (float2(float(x), float(y)) + 0.5) * px, 0.0, 1.0);
            float q = linearize_depth(tex1.SampleLevel(point_samp, su, 0.0).r, near_z, far_z);
            float k = exp(-abs(q - z) / (z * 0.025 + 0.025));
            s += k * tex0.SampleLevel(point_samp, su, 0.0).r;
            w += k;
        }
    }
    float ao = saturate(s / max(w, 1e-4));
    return float4(ao, ao, ao, 1.0);
}
