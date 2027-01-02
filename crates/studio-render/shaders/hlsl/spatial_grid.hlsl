// Studio backdrop and floor with G-buffer MRT outputs (HDR + ViewNormal/Rough + Albedo + Depth):
// a seamless paper sweep lit from behind the model, a pool of light on the floor, a quiet grid,
// superellipse contact shadows and a penumbra that widens away from the feet.
cbuffer CameraCb : register(b0) {
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 camera_pos_time;
    float4 viewport_params;
};

cbuffer GridCb : register(b1) {
    float4 back_color;
    float4 grid_color;
    float4 grid_accent;
    float4 grid_params;      // x=spacing, y=line_width_px, z=scan_pulse, w=stage_layout (0=Single,1=Twin,2=Triad)
    float4 character_params; // x=height_m, y=head_ratio, z=shoulder_w, w=flags
};

cbuffer MatCb : register(b2) {
    float4 light_dir_azimuth;
    float4 accent_color;
    float4 skin_base;
    float4 skin_shadow;
    float4 render_params;
    float4 flags_fx;
    float4 bg_params;
};

cbuffer ShadowCb : register(b3) {
    float4x4 shadow_view_proj;
    float4 shadow_params; // x=inv_res, y=bias, z=shadow_enabled, w=is_light_theme
};

cbuffer ViewExtraCb : register(b4) {
    float4x4 view_mat;
    float4 view_extra; // x=normal_maps_on, y=skin_smoothness, z=is_light_theme, w=unused
};

Texture2D<float4> bg_tex : register(t0);
Texture2D<float> shadow_map : register(t1);
SamplerState linear_samp : register(s0);
SamplerComparisonState shadow_samp : register(s1);

struct VsOut {
    float4 clip_pos : SV_Position;
    float2 ndc : TEXCOORD0;
};

struct PsOut {
    float4 hdr : SV_Target0;
    float4 gbuf_normal : SV_Target1; // rgb = view-space normal * 0.5 + 0.5, a = roughness
    float4 gbuf_albedo : SV_Target2;
    float depth : SV_Depth;
};

VsOut vs_main(uint idx : SV_VertexID) {
    float2 positions[3] = {
        float2(-1.0, -1.0),
        float2(3.0, -1.0),
        float2(-1.0, 3.0)
    };
    VsOut o;
    float2 p = positions[idx];
    o.clip_pos = float4(p, 0.0, 1.0);
    o.ndc = p;
    return o;
}

float aa_line_with_deriv(float2 coord, float2 deriv, float width_px) {
    float2 d = max(deriv, float2(1e-4, 1e-4));
    float2 g = abs(frac(coord - 0.5) - 0.5) / d;
    float line_d = min(g.x, g.y);
    return 1.0 - smoothstep(width_px * 0.25, width_px + 0.55, line_d);
}

float3 unproject_ndc(float2 ndc, float z) {
    float4 world = mul(inv_view_proj, float4(ndc, z, 1.0));
    float w_safe = (abs(world.w) < 1e-6) ? 1e-6 : world.w;
    return world.xyz / w_safe;
}

float superellipse_contact(float2 p, float rx, float rz) {
    float nx = abs(p.x) / max(rx, 1e-4);
    float nz = abs(p.y) / max(rz, 1e-4);
    float r = pow(pow(nx, 2.8) + pow(nz, 2.8), 1.0 / 2.8);
    if (r >= 1.0) {
        return 0.0;
    }
    float k = 1.0 - r;
    return k * k * (0.95 - 0.1 * r);
}

// Softbox shadow on the floor: sharp under the soles, wide at the head.
float floor_shadow(float3 world_pos, float2 pixel) {
    if (shadow_params.z < 0.5) return 1.0;
    float3 ndc = mul(shadow_view_proj, float4(world_pos, 1.0)).xyz;
    float2 uv = float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(uv < 0.0) || any(uv > 1.0) || ndc.z < 0.0 || ndc.z > 1.0) return 1.0;
    float inv_r = max(shadow_params.x, 1.0 / 4096.0);
    float3 scale = float3(length(shadow_view_proj[0].xyz), length(shadow_view_proj[1].xyz),
                          length(shadow_view_proj[2].xyz));
    // Slope of the horizontal plane in shadow space.
    float3 axis = float3(shadow_view_proj[0].y, shadow_view_proj[1].y, shadow_view_proj[2].y) / scale;
    float2 tilt = float2(2.0, -2.0) * (axis.xy / max(-axis.z, 0.2)) * scale.z / scale.xy;
    float z = ndc.z - max(shadow_params.y, 0.0008);
    float spin = 1.4 * frac(52.9829189 * frac(dot(pixel, float2(0.06711056, 0.00583715))));

    float2 search = 0.5 * scale.xy * 0.075;
    float depth = 0.0;
    float found = 0.0;
    [loop]
    for (int i = 0; i < 16; ++i) {
        float a = spin + 2.3999632 * i;
        float2 d = float2(cos(a), sin(a)) * sqrt((i + 0.5) / 16.0) * search;
        float blocker = shadow_map.SampleLevel(linear_samp, uv + d, 0.0);
        if (blocker < z + dot(tilt, d)) {
            depth += blocker;
            found += 1.0;
        }
    }
    if (found < 0.5) return 1.0;
    float gap = max(z - depth / found, 0.0) / scale.z;
    float2 radius = max(0.5 * scale.xy * min(gap * 0.11, 0.075), inv_r * 1.6);
    float lit = 0.0;
    [loop]
    for (int k = 0; k < 40; ++k) {
        float a = spin + 2.3999632 * k;
        float2 d = float2(cos(a), sin(a)) * sqrt((k + 0.5) / 40.0) * radius;
        lit += shadow_map.SampleCmpLevelZero(shadow_samp, uv + d, z + dot(tilt, d));
    }
    return lit / 40.0;
}

float3 sample_blurred_bg(float2 uv_raw, float blur_px) {
    float2 uv = (uv_raw - 0.5) / 1.06 + 0.5;
    float2 vp = max(viewport_params.xy, float2(1.0, 1.0));
    float2 step_uv = (blur_px / vp) * 0.5;
    float3 acc = bg_tex.SampleLevel(linear_samp, clamp(uv, 0.0, 1.0), 0.0).rgb * 0.25;
    float2 offsets[8] = {
        float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0),
        float2(0.7, 0.7), float2(-0.7, 0.7), float2(0.7, -0.7), float2(-0.7, -0.7)
    };
    [unroll]
    for (int i = 0; i < 8; ++i) {
        acc += bg_tex.SampleLevel(linear_samp, clamp(uv + offsets[i] * step_uv, 0.0, 1.0), 0.0).rgb * (0.75 / 8.0);
    }
    return acc;
}

PsOut ps_main(VsOut inp) {
    float3 near_p = unproject_ndc(inp.ndc, 0.0);
    float3 far_p = unproject_ndc(inp.ndc, 1.0);
    float3 ray_dir = normalize(far_p - near_p);
    float3 ray_origin = near_p;

    float spacing = max(grid_params.x, 0.05);
    float width_px = max(grid_params.y, 0.5);
    float scan_pulse = clamp(grid_params.z, 0.0, 1.0);
    float elapsed = camera_pos_time.w;
    uint mat_flags = uint(round(max(flags_fx.x, 0.0)));
    bool reduced_motion = (mat_flags & 16u) != 0u;
    uint grid_flags = uint(round(max(character_params.w, 0.0)));
    bool hide_grid = (grid_flags & 4u) != 0u;
    uint stage_layout = uint(round(clamp(grid_params.w, 0.0, 2.0)));

    // A paper sweep: a cool lamp behind the model, warm spill on the side of
    // the key light and edges that fall off towards the theme colour. There
    // is no horizon, the floor fades into the same gradient.
    bool light_theme = shadow_params.w > 0.5;
    bool studio = bg_params.x < 0.5;
    float aspect = viewport_params.x / max(viewport_params.y, 1.0);
    float4 anchor = mul(view_proj, float4(0.0, 1.08, 0.0, 1.0));
    float2 centre = anchor.w > 0.05 ? clamp(anchor.xy / anchor.w, -0.7, 0.7) : 0.0;
    float2 off = (inp.ndc - centre) * float2(aspect, 1.0);
    float glow = exp(-dot(off * float2(0.86, 0.80), off * float2(0.86, 0.80)));
    float key_side = dot(normalize(view_mat[0].xyz), light_dir_azimuth.xyz);
    float2 spill_at = off - float2(1.05 * sign(key_side) * smoothstep(0.0, 0.3, abs(key_side)), 0.35);
    float spill = exp(-dot(spill_at, spill_at) * 0.75);
    float low = smoothstep(0.35, -1.0, inp.ndc.y);
    float3 col;
    if (light_theme) {
        col = back_color.rgb * lerp(0.74, 1.04, glow) * lerp(float3(1.0, 1.0, 1.0), float3(1.03, 0.99, 0.93), spill);
    } else {
        col = back_color.rgb * 0.52 + float3(0.004, 0.006, 0.012);
        col += float3(0.122, 0.136, 0.172) * glow + float3(0.058, 0.035, 0.026) * spill;
        col = lerp(col, col * float3(0.80, 0.82, 0.88), low);
    }

    // Optional media backdrop
    float2 bg_uv = float2(inp.ndc.x * 0.5 + 0.5, 0.5 - inp.ndc.y * 0.5);
    float bg_mode = bg_params.x;
    if (bg_mode > 0.5 && bg_mode < 1.5) {
        col = lerp(col, sample_blurred_bg(bg_uv, clamp(bg_params.z, 0.0, 24.0)), clamp(bg_params.y, 0.0, 1.0));
        col *= (1.0 - clamp(bg_params.w, 0.0, 0.85));
    } else if (bg_mode >= 1.5) {
        float phase = reduced_motion ? 0.8 : (elapsed * 0.42);
        float2 c1 = float2(0.5 + sin(phase) * 0.24, 0.42 + cos(phase * 0.7) * 0.14);
        float g1 = exp(-dot(bg_uv - c1, bg_uv - c1) * 5.0);
        float3 vid = back_color.rgb * 0.85 + accent_color.rgb * (g1 * 0.30);
        col = lerp(col, vid, clamp(bg_params.y, 0.0, 1.0)) * (1.0 - clamp(bg_params.w, 0.0, 0.85));
    }

    // Floor plane intersection
    float denom_y = (abs(ray_dir.y) < 1e-6) ? -1e-6 : ray_dir.y;
    float t_floor = -ray_origin.y / denom_y;
    float3 floor_hit = ray_origin + ray_dir * max(t_floor, 0.0);
    float2 maj_coord = floor_hit.xz / spacing;
    float2 maj_deriv = fwidth(maj_coord);
    float2 sub_coord = floor_hit.xz / (spacing * 0.2);
    float2 sub_deriv = fwidth(sub_coord);
    float2 axis_deriv = max(fwidth(floor_hit.xz), float2(1e-4, 1e-4));

    float out_depth = 0.99999;
    float3 view_n = float3(0.0, 0.0, 1.0);
    float out_rough = 1.0;
    float floor_coverage = 0.0;

    if (t_floor > 0.0 && abs(ray_dir.y) >= 1e-6) {
        float4 fclip = mul(view_proj, float4(floor_hit, 1.0));
        out_depth = (fclip.w > 1e-5) ? saturate(fclip.z / fclip.w) : 0.99999;

        float dist = length(floor_hit - camera_pos_time.xyz);
        float radial_len = length(floor_hit.xz);
        float angle_fade = smoothstep(0.015, 0.18, abs(ray_dir.y));
        float dist_fade = 1.0 - smoothstep(8.0, 26.0, dist);
        float fade = angle_fade * dist_fade;

        // Wider stages need a wider pool, or the outer figures stand in the dark.
        float reach = stage_layout == 0u ? 1.0 : (stage_layout == 1u ? 1.35 : 1.75);
        if (studio) {
            fade *= smoothstep(0.0, 0.30, abs(ray_dir.y)) * (1.0 - smoothstep(0.8 * reach, 2.7 * reach, radial_len));
            floor_coverage = fade;
        }
        float pool = exp(-pow(radial_len / (1.25 * reach), 2.0));
        float3 lit_floor = light_theme
            ? back_color.rgb * lerp(0.86, 1.05, pool)
            : back_color.rgb * 0.55 + float3(0.168, 0.162, 0.170) * pool;
        col = lerp(col, lit_floor, fade * (studio ? 0.80 : 0.55));

        if (!hide_grid) {
            float maj = aa_line_with_deriv(maj_coord, maj_deriv, width_px);
            float sub = aa_line_with_deriv(sub_coord, sub_deriv, 0.85) * 0.24 * (1.0 - smoothstep(3.5, 11.5, dist));
            col = lerp(col, grid_color.rgb, clamp(maj + sub, 0.0, 1.0) * fade * grid_color.a * (studio ? 0.42 : 1.0));

            float x_axis = 1.0 - smoothstep(0.9, 2.0, abs(floor_hit.z) / axis_deriv.y);
            float z_axis = 1.0 - smoothstep(0.9, 2.0, abs(floor_hit.x) / axis_deriv.x);
            col = lerp(col, lerp(grid_color.rgb, float3(0.72, 0.30, 0.26), 0.72), x_axis * fade * (studio ? 0.22 : 0.75));
            col = lerp(col, lerp(grid_color.rgb, float3(0.28, 0.48, 0.74), 0.72), z_axis * fade * (studio ? 0.22 : 0.75));
        }

        if (scan_pulse > 0.01 && !reduced_motion) {
            float wave = frac(elapsed * 0.28) * 4.5;
            float ring = exp(-pow((radial_len - wave) * 4.0, 2.0));
            col = lerp(col, accent_color.rgb, ring * fade * scan_pulse * 0.55);
        }

        float ring_aa = max(length(axis_deriv) * 1.15, 0.004);
        float cs_shadow = 0.0;
        if (stage_layout == 1u) {
            float rl = length(floor_hit.xz - float2(-0.66, 0.0));
            float rr = length(floor_hit.xz - float2(0.66, 0.0));
            float ring_l = 1.0 - smoothstep(0.010, 0.010 + ring_aa, abs(rl - 0.54));
            float ring_r = 1.0 - smoothstep(0.010, 0.010 + ring_aa, abs(rr - 0.54));
            col = lerp(col, accent_color.rgb, ring_l * fade * 0.85);
            col = lerp(col, float3(0.38, 0.60, 0.82), ring_r * fade * 0.85);
            cs_shadow = max(
                superellipse_contact(floor_hit.xz - float2(-0.66, 0.0), 0.36, 0.28),
                superellipse_contact(floor_hit.xz - float2(0.66, 0.0), 0.38, 0.30)
            );
        } else if (stage_layout == 2u) {
            float r1 = length(floor_hit.xz - float2(-1.14, 0.0));
            float r2 = length(floor_hit.xz - float2(0.0, 0.0));
            float r3 = length(floor_hit.xz - float2(1.14, 0.0));
            float3 c1 = float3(0.40, 0.62, 0.82);
            float3 c2 = float3(0.82, 0.38, 0.32);
            col = lerp(col, c1, (1.0 - smoothstep(0.010, 0.010 + ring_aa, abs(r1 - 0.50))) * fade * 0.85);
            col = lerp(col, c2, (1.0 - smoothstep(0.010, 0.010 + ring_aa, abs(r2 - 0.50))) * fade * 0.85);
            col = lerp(col, accent_color.rgb, (1.0 - smoothstep(0.010, 0.010 + ring_aa, abs(r3 - 0.50))) * fade * 0.85);
            float bar_z = 1.0 - smoothstep(0.012, 0.012 + axis_deriv.y * 1.4, abs(floor_hit.z));
            if (floor_hit.x > -0.64 && floor_hit.x < -0.50) { col = lerp(col, c1, bar_z * fade * 0.9); }
            if (floor_hit.x > 0.50 && floor_hit.x < 0.64) { col = lerp(col, c2, bar_z * fade * 0.9); }
            cs_shadow = max(
                superellipse_contact(floor_hit.xz - float2(-1.14, 0.0), 0.34, 0.26),
                max(
                    superellipse_contact(floor_hit.xz, 0.34, 0.26),
                    superellipse_contact(floor_hit.xz - float2(1.14, 0.0), 0.34, 0.26)
                )
            );
        } else {
            // A thin mark on the floor with a faint inner lip.
            float ring = 1.0 - smoothstep(0.002, 0.002 + ring_aa, abs(radial_len - 0.78));
            float lip = smoothstep(0.62, 0.78, radial_len) * (1.0 - step(0.78, radial_len));
            col = lerp(col, accent_color.rgb, lip * lip * 0.10 * fade);
            col = lerp(col, accent_color.rgb, ring * fade * 0.62);
            cs_shadow = superellipse_contact(floor_hit.xz, 0.42, 0.32);
        }

        float shadow = floor_shadow(floor_hit, inp.clip_pos.xy);
        float sh_strength = light_theme ? 0.30 : 0.62;
        col *= lerp(1.0 - sh_strength * (studio ? fade : 1.0), 1.0, shadow);
        col *= (1.0 - cs_shadow * (light_theme ? 0.20 : 0.40) * fade);

        // Satin studio floor normal + roughness for smooth SSR reflection near podiums
        view_n = normalize(mul((float3x3)view_mat, float3(0.0, 1.0, 0.0)) + float3(0.0, 0.0, 1e-5));
        float satin = lerp(0.30, 0.46, smoothstep(0.75, 1.8, radial_len));
        out_rough = lerp(satin, 1.0, smoothstep(5.5, 12.0, dist));
    }

    float3 out_col = max(col, 0.0);
    PsOut res;
    res.hdr = float4(out_col, 1.0);
    res.gbuf_normal = float4(view_n * 0.5 + 0.5, out_rough);
    // Alpha conveys only the studio floor coverage to the composite pass.
    // Character pixels and media backgrounds keep full coverage.
    res.gbuf_albedo = float4(saturate(out_col), studio ? 0.55 * floor_coverage : 1.0);
    res.depth = out_depth;
    return res;
}
