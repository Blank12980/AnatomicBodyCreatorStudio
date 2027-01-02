// Screen-Space Reflections with binary refinement (`ps_ssr`) + HDR Compose (`ps_compose`):
// Jimenez Multi-Bounce Colored AO + Screen-Space Contact Shadows + Specular Occlusion
// + Fresnel SSR blend + subtle 3D-noise Studio Rim Haze.
// Ported from `SSR_FS` and `COMPOSE_FS` in `planner-engine.js` with DX12 [0,1] depth.
cbuffer SsrComposeCb : register(b0) {
    float4x4 proj;
    float4x4 inv_proj;
    float4 light_dir_view_frame;   // xyz = normalized light dir in view space, w = frame_index
    float4 near_far_ao_contact;    // x=near_z, y=far_z, z=ao_intensity, w=contact_strength
    float4 steps_params;           // x=ssr_steps, y=ssr_binary_steps, z=contact_steps, w=ssr_max_rough
    float4 strengths_params;       // x=ssr_strength, y=use_spec_occ, z=rim_haze_str, w=elapsed_sec
    float4 accent_color;           // rgb = linear studio accent tint, w = is_light_theme
};

// `ps_ssr` bindings: t0=scene_hdr, t1=depth_tex, t2=gbuf_normal
// `ps_compose` bindings: t0=scene_hdr, t1=depth_tex, t2=gbuf_normal, t3=gbuf_albedo, t4=ao_tex, t5=ssr_tex, t6=noise_3d
Texture2D<float4> scene_tex : register(t0);
Texture2D<float> depth_tex : register(t1);
Texture2D<float4> normal_tex : register(t2);
Texture2D<float4> albedo_tex : register(t3);
Texture2D<float> ao_tex : register(t4);
Texture2D<float4> ssr_tex : register(t5);
Texture3D<float> noise_3d : register(t6);

SamplerState linear_samp : register(s0);
SamplerState point_samp : register(s1);
SamplerState wrap_linear_samp : register(s2);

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

float2 project_view_to_uv(float3 q) {
    float4 cp = mul(proj, float4(q, 1.0));
    float2 ndc = cp.xy / max(abs(cp.w), 1e-6);
    return float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

float4 ps_ssr(VsOut inp) : SV_Target {
    int ssr_steps = int(round(clamp(steps_params.x, 0.0, 32.0)));
    int bin_steps = int(round(clamp(steps_params.y, 0.0, 6.0)));
    float max_rough = steps_params.w;
    if (ssr_steps <= 0 || max_rough <= 0.01) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float near_z = max(near_far_ao_contact.x, 0.01);
    float far_z = max(near_far_ao_contact.y, near_z + 1.0);
    float d = depth_tex.SampleLevel(point_samp, inp.uv, 0.0);
    if (d >= 0.9999) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }
    float4 nr = normal_tex.SampleLevel(point_samp, inp.uv, 0.0);
    float rough = nr.a;
    if (rough >= max_rough) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float3 P = view_pos_from_depth(inp.uv, d);
    float3 N = normalize(nr.rgb * 2.0 - 1.0 + float3(0.0, 0.0, 1e-5));
    float3 V = normalize(P);
    float3 R = reflect(V, N);
    if (R.z > 0.15) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float z0 = -P.z;
    float jitter = ign(inp.clip_pos.xy + light_dir_view_frame.w * 3.17);
    float max_dist = 6.5;
    float step_len = max_dist / float(max(ssr_steps, 1));
    float2 best_uv = float2(0.0, 0.0);
    float hit_dist = 0.0;
    float hit = 0.0;
    float prev_t = 0.02;

    [loop]
    for (int i = 1; i <= 32; ++i) {
        if (i > ssr_steps) {
            break;
        }
        float t = (float(i) - 0.5 + jitter) * step_len;
        float3 Q = P + R * t;
        if (Q.z > -near_z) {
            break;
        }
        float2 su = project_view_to_uv(Q);
        if (su.x < 0.0 || su.x > 1.0 || su.y < 0.0 || su.y > 1.0) {
            break;
        }
        float sd = depth_tex.SampleLevel(point_samp, su, 0.0);
        if (sd >= 0.9999) {
            prev_t = t;
            continue;
        }
        float sz = linearize_depth(sd, near_z, far_z);
        float qz = -Q.z;
        float diff = qz - sz;
        float thick = 0.09 + 0.035 * qz;
        if (diff > 0.01 && diff < thick) {
            float lo = prev_t;
            float hi = t;
            float2 refined_u = su;
            [loop]
            for (int b = 0; b < 6; ++b) {
                if (b >= bin_steps) {
                    break;
                }
                float mid = 0.5 * (lo + hi);
                float3 M = P + R * mid;
                float2 mu = project_view_to_uv(M);
                if (mu.x < 0.0 || mu.x > 1.0 || mu.y < 0.0 || mu.y > 1.0) {
                    break;
                }
                float mz = linearize_depth(depth_tex.SampleLevel(point_samp, mu, 0.0), near_z, far_z);
                if (-M.z > mz) {
                    hi = mid;
                    refined_u = mu;
                } else {
                    lo = mid;
                }
            }
            best_uv = refined_u;
            hit_dist = t;
            hit = 1.0;
            break;
        }
        prev_t = t;
    }

    if (hit < 0.5) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float2 edge = smoothstep(float2(0.0, 0.0), float2(0.08, 0.08), best_uv)
                * smoothstep(float2(1.0, 1.0), float2(0.92, 0.92), best_uv);
    float rough_fade = 1.0 - smoothstep(0.06, max_rough, rough);
    float dist_fade = 1.0 - smoothstep(max_dist * 0.55, max_dist, hit_dist);
    float view_fade = smoothstep(0.0, 0.25, -R.z) * (1.0 - smoothstep(10.0, 20.0, z0));
    float conf = saturate(edge.x * edge.y * rough_fade * dist_fade * (0.45 + 0.55 * view_fade));
    float3 refl_col = min(scene_tex.SampleLevel(linear_samp, best_uv, 0.0).rgb, float3(8.0, 8.0, 8.0));
    return float4(refl_col, conf);
}

// How far something in front of this place hides it, from nothing to one.
float hidden_at(float3 Q, float bias, float limit, float near_z, float far_z) {
    float2 su = project_view_to_uv(Q);
    if (any(su < 0.0) || any(su > 1.0)) return 0.0;
    float sz = linearize_depth(depth_tex.SampleLevel(point_samp, su, 0.0), near_z, far_z);
    float diff = -Q.z - sz;
    return smoothstep(bias, bias + 0.005, diff) * (1.0 - smoothstep(0.55 * limit, limit, diff));
}

// Share of the short way to the light that is hidden. An outline between two
// samples is looked up, or every sample would repeat it as a step.
float contact_shadow(float3 P, float3 N, float z, int steps, float near_z, float far_z, float3 ldir_v) {
    float ln = 0.025 + 0.012 * z;
    float bias = 0.004 + 0.0015 * z;
    float limit = 0.055 + 0.28 * ln;
    float3 from = P + N * (0.004 + 0.0012 * z);
    float occlusion = 0.0;
    float t0 = 0.0;
    float h0 = 0.0;
    [loop]
    for (int i = 1; i <= 16; ++i) {
        if (i > steps) {
            break;
        }
        float t1 = float(i) / float(steps);
        float h1 = hidden_at(from + ldir_v * (ln * t1 * t1), bias, limit, near_z, far_z);
        float lo = t0;
        float hi = t1;
        if (abs(h1 - h0) > 0.1) {
            [loop]
            for (int k = 0; k < 4; ++k) {
                float mid = 0.5 * (lo + hi);
                float h = hidden_at(from + ldir_v * (ln * mid * mid), bias, limit, near_z, far_z);
                if (abs(h - h0) < abs(h - h1)) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
        }
        float edge = 0.5 * (lo + hi);
        // Blockers at the far end of the way fade out.
        occlusion += h0 * (edge - t0) * (1.0 - smoothstep(0.55, 1.0, 0.5 * (t0 + edge)))
                   + h1 * (t1 - edge) * (1.0 - smoothstep(0.55, 1.0, 0.5 * (edge + t1)));
        t0 = t1;
        h0 = h1;
    }
    return 1.0 - smoothstep(0.0, 0.32, occlusion);
}

float4 ps_compose(VsOut inp) : SV_Target {
    float near_z = max(near_far_ao_contact.x, 0.01);
    float far_z = max(near_far_ao_contact.y, near_z + 1.0);
    float d = depth_tex.SampleLevel(point_samp, inp.uv, 0.0);
    float3 c = max(scene_tex.SampleLevel(linear_samp, inp.uv, 0.0).rgb, float3(0.0, 0.0, 0.0));
    float rim_haze = strengths_params.z;
    float elapsed = strengths_params.w;

    float4 base = albedo_tex.SampleLevel(point_samp, inp.uv,0.0);
    float coverage = base.a;
    if (d >= 0.99995 || coverage < 0.999) {
        if (rim_haze > 0.005) {
            float center_glow = exp(-dot(inp.uv - float2(0.52, 0.46), inp.uv - float2(0.52, 0.46)) * 3.8);
            float n = noise_3d.SampleLevel(wrap_linear_samp, float3(inp.uv * 1.4, elapsed * 0.025), 0.0);
            float3 haze_col = lerp(float3(0.18, 0.22, 0.26), accent_color.rgb, 0.35);
            float theme_scale = (accent_color.w > 0.5) ? 0.28 : 0.65;
            float haze = d >= 0.99995 ? 1.0 : 1.0 - coverage;
            c += haze_col * center_glow * (0.45 + 0.55 * n) * rim_haze * theme_scale * haze;
        }
        if (d >= 0.99995 || coverage < 0.001) return float4(c,far_z);
    }

    float3 P = view_pos_from_depth(inp.uv, d);
    float z = max(-P.z, near_z);
    float4 nr = normal_tex.SampleLevel(point_samp, inp.uv, 0.0);
    float3 N = normalize(nr.rgb * 2.0 - 1.0 + float3(0.0, 0.0, 1e-5));
    float3 V = normalize(-P);
    float nv = max(dot(N, V), 0.02);
    float rough = nr.a;

    // Keep the horizon continuous. Occlusion noise on a flat grazing plane
    // must not modulate the unoccluded studio backdrop.
    // Drawn surfaces carry some shadows of their own, so occlusion stays light.
    float drawn = smoothstep(0.975, 1.0, rough);
    float ao_int = near_far_ao_contact.z * coverage * coverage * (1.0 - 0.40 * drawn);
    float raw_ao = (ao_int > 0.001) ? ao_tex.SampleLevel(linear_samp, inp.uv, 0.0) : 1.0;
    float ao = lerp(1.0, raw_ao, saturate(ao_int));

    // Jimenez Multi-Bounce Colored AO preserves warm skin tones in creases instead of grey dirt
    float3 df = saturate(base.rgb);
    if (ao_int > 0.001) {
        float3 mb = max(
            float3(ao, ao, ao),
            ((ao * (2.04 * df - 0.33) + (-4.80 * df + 0.64)) * ao + (2.76 * df + 0.69)) * ao
        );
        c *= mb;
    }

    // Screen-space contact shadows toward key light (under nose, chin, fingers, toes)
    int cs_steps = int(round(clamp(steps_params.z, 0.0, 16.0)));
    float cs_str = near_far_ao_contact.w * coverage * (1.0 - drawn);
    if (cs_steps > 0 && cs_str > 0.001 && z < 18.0) {
        float3 ldir_v = normalize(light_dir_view_frame.xyz + float3(1e-5, 0.0, 0.0));
        float ndl = dot(N, ldir_v);
        if (ndl > 0.04) {
            float cs = contact_shadow(P, N, z, cs_steps, near_z, far_z, ldir_v);
            float fade = 1.0 - smoothstep(10.0, 18.0, z);
            c *= lerp(1.0, cs, cs_str * fade * saturate(ndl * 2.0));
        }
    }

    // Roughness-aware Specular Occlusion
    float spec_occ = (strengths_params.y > 0.5)
        ? saturate(pow(max(nv + ao,0.0), exp2(-16.0 * rough - 1.0)) - 1.0 + ao)
        : 1.0;

    // SSR Fresnel blend (5-tap soft filter eliminates half-res IGN stipple on satin floor)
    float ssr_str = strengths_params.x * coverage;
    if (ssr_str > 0.001) {
        uint sw, sh;
        ssr_tex.GetDimensions(sw, sh);
        float2 spx = 1.0 / max(float2(float(sw), float(sh)), float2(1.0, 1.0));
        float4 ssr = ssr_tex.SampleLevel(linear_samp, inp.uv, 0.0) * 0.40
                   + ssr_tex.SampleLevel(linear_samp, clamp(inp.uv + float2(spx.x, 0.0), 0.0, 1.0), 0.0) * 0.15
                   + ssr_tex.SampleLevel(linear_samp, clamp(inp.uv - float2(spx.x, 0.0), 0.0, 1.0), 0.0) * 0.15
                   + ssr_tex.SampleLevel(linear_samp, clamp(inp.uv + float2(0.0, spx.y), 0.0, 1.0), 0.0) * 0.15
                   + ssr_tex.SampleLevel(linear_samp, clamp(inp.uv - float2(0.0, spx.y), 0.0, 1.0), 0.0) * 0.15;
        if (ssr.a > 0.001) {
            float F = 0.04 + 0.96 * pow(1.0 - nv, 5.0);
            float k = ssr.a * F * (1.0 - rough * 0.68) * ssr_str * lerp(0.65, 1.0, spec_occ);
            c = lerp(c, ssr.rgb, saturate(k));
        }
    }

    // Gentle 3D-noise atmospheric haze behind distant floor grid
    if (rim_haze > 0.005 && z > 2.6) {
        float haze_t = smoothstep(2.6, 12.0, z) * coverage * rim_haze * ((accent_color.w > 0.5) ? 0.14 : 0.28);
        float n = noise_3d.SampleLevel(wrap_linear_samp, float3(inp.uv * 1.6, elapsed * 0.02), 0.0);
        float3 haze_col = lerp(float3(0.14, 0.17, 0.20), accent_color.rgb, 0.25);
        c = lerp(c, max(c, haze_col), haze_t * (0.5 + 0.5 * n));
    }

    // Preserve linear view depth in `.a` for downstream OIDN & MRT TAA!
    return float4(max(c, float3(0.0, 0.0, 0.0)), z);
}
