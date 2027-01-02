// Dual Anime NPR + Real PBR shader with 3-MRT G-buffer output (HDR, ViewNormal+Roughness, Albedo),
// pre-filtered PMREM studio softbox cubemap IBL, Sobel micro-normal maps (skin pores, muscle fibers,
// fabric weave), contact-hardening shadows, subsurface skin light, a three-point studio rig,
// Layer Peeler, X-Ray, Tension & Sweep.
cbuffer CameraCb : register(b0) {
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 camera_pos_time;
    float4 viewport_params;
};

cbuffer MatCb : register(b1) {
    float4 light_dir_azimuth;
    float4 accent_color;
    float4 skin_base;
    float4 skin_shadow;
    float4 render_params; // x=peeler, y=sweep_y, z=outline_px, w=is_anime(1/0)
    float4 flags_fx;      // x=flags, y=sweep_active, z=divider, w=head-local light azimuth
    float4 bg_params;
};

cbuffer ShadowCb : register(b2) {
    float4x4 shadow_view_proj;
    float4 shadow_params; // x=inv_res, y=bias, z=shadow_enabled, w=is_light_theme
};

cbuffer ViewExtraCb : register(b3) {
    float4x4 view_mat;
    float4 detail_params; // x=normal_maps_on, y=skin_smoothness, z=is_light_theme, w=unused
};

cbuffer FaceDetailCb : register(b4) {
    float4 freckle_params;        // x=density, y=intensity, z=size, w=spread
    float4 freckle_style;         // x=pattern (0..3), y=warmth, z=seed, w=expr_blush_extra
    float4 complexion_params;     // x=blush_int, y=nose_blush, z=under_eye_shade, w=face_pore_detail
    float4 feature_shade;         // x=lip_tint_str, y=lip_gloss, z=nose_def, w=face_realism_shading
    float4 lip_color_mole_preset; // xyz=linear lip color, w=mole_preset (0..4)
    float4 blush_color_mole_int;  // xyz=linear blush color, w=mole_intensity
    float4 uv_anchors_a;          // x=sym_v, y=nose_tip_u, z=eye_u, w=mouth_u
    float4 uv_anchors_b;          // x=eye_dv, y=chin_u, z=forehead_u, w=mouth_width_scale
    float4 drawn_eye;             // drawn face, mm: x=middle, y=lower lid, z=upper lid, w=half width
    float4 drawn_marks[4];        // beauty marks there: xy=place, zw=one over the radius
};

Texture2D<float> shadow_map : register(t0);
TextureCube<float4> env_cube : register(t1);
Texture2D<float4> norm_skin : register(t2);
Texture2D<float4> norm_muscle : register(t3);
Texture2D<float4> norm_fabric : register(t4);
Texture2D<float4> paint_map : register(t5); // display colour, alpha = polished finish

SamplerComparisonState shadow_samp : register(s0);
SamplerState linear_wrap_samp : register(s1);
SamplerState paint_samp : register(s2);

static const float PI = 3.14159265359;

struct VsIn {
    float4 position : POSITION; // xyz = pos, w = part_id
    float4 normal : NORMAL;     // xyz = normal, w = tension
    float4 uv_layer : TEXCOORD0;// xy = uv, z = layer_id + mat_id * 0.01, w = face_mask
    float4 color : COLOR0;
};

struct VsOut {
    float4 clip_pos : SV_Position;
    float3 world_pos : TEXCOORD0;
    float3 world_normal : TEXCOORD1;
    float2 uv : TEXCOORD2;
    nointerpolation uint layer_id : TEXCOORD3;
    nointerpolation uint mat_id : TEXCOORD4;
    float face_mask : TEXCOORD5;
    float tension : TEXCOORD6;
    float3 fibre : TEXCOORD7;
    float4 base_color : COLOR0;
};

struct PsOut {
    float4 hdr : SV_Target0;
    float4 gbuf_normal : SV_Target1;
    float4 gbuf_albedo : SV_Target2;
};

VsOut vs_main(VsIn inp) {
    VsOut o;
    o.clip_pos = mul(view_proj, float4(inp.position.xyz, 1.0));
    o.world_pos = inp.position.xyz;
    o.world_normal = normalize(inp.normal.xyz + float3(1e-6, 0.0, 0.0));
    o.uv = inp.uv_layer.xy;
    float lf = floor(inp.uv_layer.z + 1e-4);
    o.layer_id = uint(clamp(lf, 0.0, 5.0));
    o.mat_id = uint(round(max(inp.uv_layer.z - lf, 0.0) * 100.0));
    o.face_mask = inp.uv_layer.w;
    o.tension = inp.normal.w;
    o.base_color = inp.color;
    o.fibre = float3(inp.normal.w, inp.uv_layer.w, inp.color.a);
    if (o.mat_id == 18u) {
        o.fibre *= rsqrt(max(dot(o.fibre,o.fibre),1e-12));
        o.tension = 0.0;
        o.face_mask = 0.0;
        o.base_color.a = 1.0;
    }
    return o;
}

float distribution_ggx(float ndh, float alpha) {
    float a2 = alpha * alpha;
    float denom = ndh * ndh * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 1e-5);
}

float3 fresnel_schlick(float cos_theta, float3 f0) {
    return f0 + (1.0 - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

float3 perturb_normal(float3 n, float3 wp, float2 uv, float3 map_n, float strength) {
    float3 dp1 = ddx(wp);
    float3 dp2 = ddy(wp);
    float2 duv1 = ddx(uv);
    float2 duv2 = ddy(uv);
    float det = duv1.x * duv2.y - duv1.y * duv2.x;
    float3 dp2perp = cross(dp2, n);
    float3 dp1perp = cross(n, dp1);
    float3 t = dp2perp * duv1.x + dp1perp * duv2.x;
    float3 b = dp2perp * duv1.y + dp1perp * duv2.y;
    float max_len = max(dot(t, t), dot(b, b));
    float3 result = n;
    if (abs(det) >= 1e-7 && max_len >= 1e-9) {
        float inv_max = rsqrt(max_len);
        float3 ts = float3(map_n.xy * strength, map_n.z);
        result = normalize(t * (ts.x * inv_max) + b * (ts.y * inv_max) + n * ts.z);
    }
    return result;
}

// Shadow of a softbox: crisp where hair or cloth touches the skin and wider
// the further away the blocker is. `face` is one on a face.
float soft_shadow(float3 wp, float3 n, float3 l, float2 pixel, float face) {
    if (shadow_params.z < 0.5) return 1.0;
    float inv_r = max(shadow_params.x, 1.0 / 4096.0);
    float ndl = saturate(dot(n, l));
    float offset = min(0.004, inv_r * (3.0 + 2.6 * (1.0 - ndl)));
    float3 ndc = mul(shadow_view_proj, float4(wp + n * offset, 1.0)).xyz;
    float2 uv = float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(uv < 0.0) || any(uv > 1.0) || ndc.z < 0.0 || ndc.z > 1.0) return 1.0;

    // The receiver's own slope in shadow space, so that a wide kernel does
    // not read a tilted surface as its own blocker. The steep places of a face
    // are small: followed further, they would hide the nose above them.
    float3 scale = float3(length(shadow_view_proj[0].xyz), length(shadow_view_proj[1].xyz),
                          length(shadow_view_proj[2].xyz));
    float3 axis = float3(dot(n, shadow_view_proj[0].xyz), dot(n, shadow_view_proj[1].xyz),
                         dot(n, shadow_view_proj[2].xyz)) / scale;
    float2 slope = axis.xy / max(-axis.z, lerp(0.30, 0.62, saturate(face)));
    float2 tilt = float2(2.0, -2.0) * slope * scale.z / scale.xy;
    // One texel of the map laid along the light.
    float grain = 2.0 * inv_r * scale.z / scale.x;
    float z = ndc.z - grain * (0.6 + 1.2 * (1.0 - ndl));

    // A small turn per pixel is enough to hide the steps of the pattern.
    float spin = 0.9 * frac(52.9829189 * frac(dot(pixel, float2(0.06711056, 0.00583715))));
    float2 search = 0.5 * scale.xy * 0.020;
    float height = 0.0;
    float found = 0.0;
    [loop]
    for (int i = 0; i < 16; ++i) {
        float a = spin + 2.3999632 * i;
        // Closer samples near the middle: what stands over it must be found.
        float2 d = float2(cos(a), sin(a)) * ((i + 0.5) / 16.0) * search;
        float above = z + dot(tilt, d) - shadow_map.SampleLevel(linear_wrap_samp, uv + d, 0.0);
        // What hardly stands out counts little, or it would sharpen the
        // shadow of the tall part next to it.
        float share = saturate(above / grain - 1.0);
        height += share * above;
        found += share;
    }
    if (found < 0.001) return 1.0;

    float gap = height / found / scale.z;
    float2 radius = max(0.5 * scale.xy * min(gap * 0.16, 0.020), inv_r * 1.5);
    float lit = 0.0;
    [loop]
    for (int k = 0; k < 32; ++k) {
        float a = spin + 2.3999632 * k;
        float2 d = float2(cos(a), sin(a)) * sqrt((k + 0.5) / 32.0) * radius;
        lit += shadow_map.SampleCmpLevelZero(shadow_samp, uv + d, z + dot(tilt, d));
    }
    return lit / 32.0;
}

float2 hash22(float2 p, float seed) {
    float3 p3 = frac(float3(p.x + seed * 1.37, p.y + seed * 2.13, p.x * 0.73 + p.y * 1.19 + seed) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.xx + p3.yz) * p3.zy);
}

// How a pattern laid out in `at` stretches over the surface, its area taken
// out: the upper triangle that turns steps of the pattern into even ones.
float3 surface_shape(float2 at, float3 pos) {
    float2 ax = ddx(at);
    float2 ay = ddy(at);
    float3 px = ddx(pos);
    float3 py = ddy(pos);
    float3 u = px * ay.y - py * ax.y;
    float3 w = py * ax.x - px * ay.x;
    float a = max(length(u), 1e-12);
    float b = dot(u, w) / a;
    float c = sqrt(max(dot(w, w) - b * b, 1e-24));
    return clamp(float3(a, b, c) * rsqrt(a * c), float3(0.4, -1.5, 0.4), float3(2.5, 1.5, 2.5));
}

// Single Voronoi cellular freckle octave returning soft organic melanin coverage (0..1)
float freckle_octave(float2 uv_f, float scale, float density, float seed, float edge_soft, float3 shape) {
    float2 p = uv_f * scale;
    float2 ip = floor(p);
    float2 fp = frac(p);
    float acc = 0.0;
    [unroll]
    for (int j = -1; j <= 1; ++j) {
        [unroll]
        for (int i = -1; i <= 1; ++i) {
            float2 g = float2(i, j);
            float2 h = hash22(ip + g, seed);
            float2 rnd = hash22(ip + g, seed + 19.7);
            float present = step(1.0 - saturate(density * 0.88), rnd.x);
            float2 diff = g + lerp(0.16, 0.84, h) - fp;
            diff = float2(shape.x * diff.x + shape.y * diff.y, shape.z * diff.y);
            // Subtle organic anisotropy so spots read like melanin, not geometric dots
            float ang = rnd.y * 6.283185;
            float ca = cos(ang);
            float sa = sin(ang);
            float2 rd = float2(diff.x * ca - diff.y * sa, (diff.x * sa + diff.y * ca) * (1.0 + (rnd.y - 0.5) * 0.45));
            float dist = length(rd);
            float rad = lerp(0.115, 0.255, rnd.y * rnd.y);
            float spot = (1.0 - smoothstep(rad * (1.0 - edge_soft), rad, dist)) * present * lerp(0.45, 1.0, rnd.y);
            acc = max(acc, spot);
        }
    }
    return acc;
}

float evaluate_freckles(float2 fxy, float3 shape, float density, float size_mul, float spread, float pattern_f, float seed, float exclude_mask) {
    float pat = round(clamp(pattern_f, 0.0, 3.0));
    float sp = lerp(0.75, 1.45, saturate(spread));
    float env = 0.0;
    if (pat < 0.5) {
        // NoseBridge
        env = exp(-pow(fxy.x / (0.68 * sp), 2.0) - pow((fxy.y - 0.22) / (0.42 * sp), 2.0));
    } else if (pat < 1.5) {
        // CheeksAndNose
        float n_band = exp(-pow(fxy.x / (0.62 * sp), 2.0) - pow((fxy.y - 0.20) / (0.40 * sp), 2.0));
        float chk_l = exp(-pow((fxy.x - 0.90) / (0.72 * sp), 2.0) - pow((fxy.y - 0.26) / (0.46 * sp), 2.0));
        float chk_r = exp(-pow((fxy.x + 0.90) / (0.72 * sp), 2.0) - pow((fxy.y - 0.26) / (0.46 * sp), 2.0));
        env = saturate(max(n_band, max(chk_l, chk_r) * 0.95));
    } else if (pat < 2.5) {
        // FullFace
        env = exp(-pow(fxy.x / (1.75 * sp), 2.0) - pow((fxy.y - 0.20) / (1.90 * sp), 2.0));
        float cheek_boost = exp(-pow((abs(fxy.x) - 0.85) / 0.72, 2.0) - pow((fxy.y - 0.24) / 0.55, 2.0));
        env = saturate(env * 0.75 + cheek_boost * 0.35);
    } else {
        // SunKissed (rich cheeks/bridge + forehead + temples)
        float cheeks = exp(-pow((abs(fxy.x) - 0.86) / (0.78 * sp), 2.0) - pow((fxy.y - 0.26) / (0.58 * sp), 2.0));
        float bridge = exp(-pow(fxy.x / (0.78 * sp), 2.0) - pow((fxy.y - 0.25) / (0.48 * sp), 2.0));
        float fh = exp(-pow(fxy.x / (1.35 * sp), 2.0) - pow((fxy.y - 1.38) / (0.52 * sp), 2.0)) * 0.65;
        env = saturate(max(max(cheeks, bridge), fh));
    }
    env *= (1.0 - saturate(exclude_mask));
    float result = 0.0;
    if (density > 0.002 && env > 0.01) {
        float inv_sz = 1.0 / clamp(size_mul, 0.30, 2.0);
        float o1 = freckle_octave(fxy, 6.8 * inv_sz, density * 0.78 * env, seed, 0.28, shape);
        float o2 = freckle_octave(fxy + float2(3.7, -1.9), 12.2 * inv_sz, density * 0.92 * env, seed + 11.3, 0.34, shape);
        float o3 = freckle_octave(fxy + float2(-2.1, 4.3), 21.5 * inv_sz, density * 0.95 * env, seed + 29.1, 0.40, shape) * 0.68;
        result = saturate(max(o1, max(o2 * 0.88, o3)) * env);
    }
    return result;
}

float evaluate_moles(float2 fxy, float preset_f) {
    float p = round(clamp(preset_f, 0.0, 4.0));
    float m;
    if (p < 0.5) {
        m = 0.0;
    } else if (p < 1.5) {
        // UnderEye (classic teardrop beauty mark under character-left eye)
        m = 1.0 - smoothstep(0.032, 0.056, length(fxy - float2(1.02, 0.64)));
    } else if (p < 2.5) {
        // UpperLip (classic beauty mark near upper-left mouth corner)
        m = 1.0 - smoothstep(0.034, 0.058, length(fxy - float2(0.46, -0.52)));
    } else if (p < 3.5) {
        // Cheek (soft beauty mark on mid cheek)
        m = 1.0 - smoothstep(0.038, 0.066, length(fxy - float2(-1.12, 0.14)));
    } else {
        // Scatter (tasteful asymmetric constellation)
        float m1 = 1.0 - smoothstep(0.028, 0.050, length(fxy - float2(1.04, 0.62)));
        float m2 = 1.0 - smoothstep(0.024, 0.044, length(fxy - float2(-0.48, -0.56)));
        float m3 = 1.0 - smoothstep(0.026, 0.048, length(fxy - float2(0.68, 1.34)));
        float m4 = 1.0 - smoothstep(0.022, 0.040, length(fxy - float2(-1.28, 0.04)));
        m = max(max(m1, m2), max(m3, m4));
    }
    return saturate(m);
}

// The sun-kissed pattern goes on over chest and shoulders. It lies in the
// skin texture, so that it stays in place when the body moves.
float shoulder_freckles(float2 uv) {
    float env = smoothstep(0.735, 0.790, uv.y) * (1.0 - smoothstep(0.860, 0.900, uv.y))
              * (1.0 - smoothstep(0.165, 0.215, abs(uv.x - 0.375)));
    if (freckle_style.x < 2.5 || freckle_params.x <= 0.002 || env <= 0.01) return 0.0;
    float inv_sz = 1.0 / clamp(freckle_params.z, 0.30, 2.0);
    float2 at = uv * 40.0;
    float seed = freckle_style.z + 5.0;
    float wide = freckle_octave(at, 5.2 * inv_sz, freckle_params.x * 0.55 * env, seed, 0.34, float3(1.0, 0.0, 1.0));
    float fine = freckle_octave(at + float2(4.1, 2.3), 10.4 * inv_sz, freckle_params.x * 0.70 * env, seed + 7.9, 0.38, float3(1.0, 0.0, 1.0));
    return max(wide, 0.8 * fine) * env;
}

// Beauty marks of a drawn face, round on the face whatever its paint does.
float drawn_moles(float2 q) {
    float cover = 0.0;
    [unroll]
    for (int i = 0; i < 4; ++i) {
        float d = length((q - drawn_marks[i].xy) * drawn_marks[i].zw);
        float aa = 0.5 * min(fwidth(d), 2.0);
        cover = max(cover, (1.0 - smoothstep(0.62 - aa, 1.12 + aa, d)) / (1.0 + aa * aa));
    }
    return cover;
}

PsOut make_out(float3 hdr, float3 world_n, float roughness, float3 albedo) {
    float3 vn = normalize(mul((float3x3)view_mat, world_n) + float3(0.0, 0.0, 1e-5));
    PsOut o;
    o.hdr = float4(max(hdr, 0.0), 1.0);
    o.gbuf_normal = float4(vn * 0.5 + 0.5, saturate(roughness));
    o.gbuf_albedo = float4(saturate(albedo), 1.0);
    return o;
}

// Head-local face coordinates: X in eye spacings, Y in nose-to-eye heights.
float2 face_coords(float2 uv) {
    return float2(
        (uv.y - uv_anchors_a.x) / max(uv_anchors_b.x, 0.012),
        (uv_anchors_a.y - uv.x) / max(uv_anchors_a.y - uv_anchors_a.z, 0.018)
    );
}

// Inverse of the anime shoulder in post_process.hlsl, so an evenly lit surface
// reaches the screen in exactly the colour that was painted.
float3 painted_to_scene(float3 c) {
    c = min(c, 0.93);
    return c * 0.827 / (1.0 - 0.52 * c);
}

float hard_step(float at, float x) {
    float aa = 0.012 + min(0.10, 0.6 * fwidth(x));
    return smoothstep(at - aa, at + aa, x);
}

float bell(float2 p) {
    return exp(-dot(p, p));
}

// Light scatters furthest in red, so both the terminator and the edge of a
// cast shadow turn warm before they turn dark.
float3 skin_light(float nl, float cast) {
    const float3 wrap = float3(0.46, 0.27, 0.23);
    float3 d = saturate((nl + wrap) / (0.60 + wrap));
    return d * d * (3.0 - 2.0 * d) * pow(saturate(cast), float3(0.60, 0.95, 1.05));
}

// Two strips behind the model: a cool one opposite the key light and a
// narrow warm one on its own side. They only graze the silhouette.
float3 back_light(float3 n, float3 v, float3 l) {
    float edge = 1.0 - saturate(dot(n, v));
    float cool = saturate(dot(n, normalize(float3(-l.x, 0.40, -l.z))));
    float warm = saturate(dot(n, normalize(float3(l.x, 0.55, -0.55 * l.z))));
    float3 glow = float3(0.50, 0.66, 1.0) * cool * smoothstep(0.46, 0.94, edge)
                + float3(1.0, 0.74, 0.52) * warm * 0.55 * smoothstep(0.62, 0.96, edge);
    // An edge narrower than a pixel would break up into dashes.
    return glow * (1.0 - smoothstep(0.25, 0.90, length(fwidth(n))));
}

// Sky above, warm floor below. Averages to one over a sphere.
float3 fill_light(float3 n) {
    float up = 0.5 + 0.5 * n.y;
    return lerp(float3(1.06, 0.90, 0.84), float3(0.97, 1.06, 1.16), up);
}

// A wide lamp behind the model, opposite the key light. It gives a form to the
// side that the key does not reach and leaves the front as it is.
float far_light(float3 n, float3 l) {
    float d = saturate((dot(n, normalize(float3(-l.x, 0.48, -l.z))) + 0.22) / 1.16);
    return d * d * (3.0 - 2.0 * d);
}

// What a chosen colour takes away from the skin, against the value that the
// face was drawn with.
float3 stain(float3 color, float value) {
    return saturate(1.0 - color / value);
}

// What is painted on a drawn face. Both styles light the same paint.
struct FacePaint {
    float3 skin;  // colour of the skin under all its paint
    float2 q;     // place on the face in millimetres of the head
    float face;   // one on the face, none on the body
    float lips;
};

// Colour is laid over the sculpture in millimetres of the head, see visage.rs.
// couture/face.rs repeats it as a texture for exported models.
FacePaint paint_face(VsOut inp) {
    float2 f = face_coords(inp.uv);
    float face = smoothstep(0.74, 0.79, inp.uv.x) * (1.0 - smoothstep(0.950, 0.972, inp.uv.x))
               * smoothstep(0.12, 0.55, inp.face_mask) * (1.0 - smoothstep(1.55, 1.95, abs(f.x)));
    float2 q = float2(f.x * 38.5, f.y * 28.97 - 33.0);
    float2 p = float2(abs(q.x), q.y);
    float nose = saturate(feature_shade.z);
    float relief = saturate(feature_shade.w);

    float3 skin = inp.base_color.rgb;
    float blush = saturate(complexion_params.x + freckle_style.w * 0.65);
    float3 rouge = stain(blush_color_mole_int.rgb, 0.88);
    float3 tint = 1.0;
    tint -= (float3(0.02, 0.0, 0.0) + 0.90 * rouge) * blush * bell((p - float2(46.0, -29.0)) / float2(18.0, 9.5));
    float cold = saturate(complexion_params.y);
    tint -= rouge * (0.095 + 0.42 * cold)
          * bell((p - float2(0.0, -33.0)) / float2(6.0 + 5.0 * cold, 4.0 + 3.0 * cold));
    // Lids and inner corners stay warm, the nostrils are only hinted at.
    tint -= float3(0.02, 0.18, 0.16) * bell((p - float2(42.0, 9.0)) / float2(21.0, 7.0));
    // The flush around the eye keeps the proportions of the large round one.
    float open = (drawn_eye.z - drawn_eye.y) / 31.4;
    float2 corner = float2(drawn_eye.x + 1.02 * drawn_eye.w, drawn_eye.y + 10.9 * open);
    tint -= float3(0.02, 0.34, 0.31) * bell((p - corner) / float2(0.42 * drawn_eye.w, 11.0 * open));
    float2 below = (p - float2(drawn_eye.x, drawn_eye.y - 3.0)) / float2(0.80 * drawn_eye.w, 3.6);
    tint -= float3(0.02, 0.12, 0.11) * bell(below);
    float tired = complexion_params.z * complexion_params.z;
    tint -= float3(0.16, 0.32, 0.20) * tired * bell(below * float2(0.94, 0.78));
    // The nose: a shade below the tip, the nostrils and the edge of the wings.
    tint -= float3(0.06, 0.17, 0.16) * (0.82 + 2.0 * nose)
          * bell((p - float2(0.0, -39.6)) / float2(4.4 + 2.0 * nose, 1.0 + 0.5 * nose));
    tint -= float3(0.10, 0.30, 0.27) * nose * bell((p - float2(5.0, -38.6)) / float2(2.1, 0.9));
    tint -= float3(0.04, 0.15, 0.14) * nose * bell((p - float2(9.8, -35.4)) / float2(1.5, 3.2));
    // Lips: a fuller, lighter lower one and a darker upper one with a bow.
    float t = saturate(1.0 - p.x * p.x / (12.2 * 12.2));
    float y = p.y + 57.2 - 0.9 * (1.0 - t);
    float bow = 2.9 * pow(t, 1.15) - 0.5 * bell(float2(p.x / 2.2, 0.0));
    float rouged = saturate(0.04 + feature_shade.x * (0.50 + 0.46 * feature_shade.x));
    float soft = (0.75 - 0.35 * rouged) * min(1.0, 0.35 + 2.0 * t) + min(1.5, fwidth(y));
    float upper = smoothstep(-0.2, 0.2, y) * (1.0 - smoothstep(bow - soft, bow + soft, y));
    float full = 4.4 * pow(t, 0.85);
    float lower = smoothstep(-0.2, 0.2, -y) * (1.0 - smoothstep(full - 2.0 * soft, full + soft, -y));
    float lips = smoothstep(0.0, 0.10, t);
    tint -= float3(0.02, 0.07, 0.07) * (1.0 + 1.5 * relief) * bell((p - float2(0.0, -64.6)) / float2(6.0, 1.5));
    tint = max(tint, 0.03);
    // Lip colour is a glaze: it deepens the skin before it covers it.
    float3 rose = max(lip_color_mole_preset.rgb, 0.005) / max(skin, 0.04);
    tint *= pow(rose, lips * rouged * (upper + 0.84 * lower));

    // Freckles and beauty marks lie over the paint.
    float spots = evaluate_freckles(f, surface_shape(f, inp.world_pos),
                                    freckle_params.x, freckle_params.z, freckle_params.w,
                                    freckle_style.x, freckle_style.z, lips * max(upper, lower));
    // Seen from afar a freckle is smaller than a pixel and would only flicker.
    spots *= 1.0 - smoothstep(0.8, 2.4, length(fwidth(q)));
    float3 melanin = lerp(float3(0.44, 0.27, 0.20), float3(0.64, 0.33, 0.17), saturate(freckle_style.y));
    tint *= lerp(1.0, melanin, saturate(1.15 * spots * freckle_params.y));
    tint *= lerp(1.0, float3(0.17, 0.07, 0.05), drawn_moles(q) * saturate(blush_color_mole_int.w));
    skin *= lerp(1.0, tint, face);
    skin *= lerp(1.0, melanin, saturate(0.8 * shoulder_freckles(inp.uv) * freckle_params.y));

    FacePaint painted;
    painted.skin = skin;
    painted.q = q;
    painted.face = face;
    painted.lips = face * lips * max(upper, lower);
    return painted;
}

// Skin of the illustrated characters. The light follows the sculpted face.
float3 drawn_skin(VsOut inp, float3 n, float3 v, float3 l, float shadow) {
    FacePaint painted = paint_face(inp);
    float3 skin = painted.skin;
    float face = painted.face;
    float2 q = painted.q;
    float2 p = float2(abs(q.x), q.y);
    float nose = saturate(feature_shade.z);
    float relief = saturate(feature_shade.w);

    // Clean skin is the rule here, so pores begin above the usual setting and
    // the coarse skin of the body well below it. Evenly lit planes would hide
    // them, a grain of light and dark does not.
    float grain = 1.0;
    float even = detail_params.y;
    float coarse = max(complexion_params.w - 0.30, 0.0) * face + 0.5 * saturate(1.0 - even / 0.80);
    if (detail_params.x > 0.5 && coarse > 0.0) {
        float2 tile = inp.uv * 18.0;
        float2 wide = fwidth(tile) * 256.0;
        float depth = coarse * (1.0 - smoothstep(2.0, 5.0, max(wide.x, wide.y)));
        float3 tn = norm_skin.SampleLevel(linear_wrap_samp, tile, 0.0).xyz * 2.0 - 1.0;
        n = perturb_normal(n, inp.world_pos, tile, tn, 0.3 * depth);
        grain += 0.42 * depth * dot(tn.xy, float2(0.78, 0.62));
    }

    // A calmer arc carries part of the light over sockets and lips. It follows
    // the outline of the face and is gone before the sides of the head, or its
    // end would show as a line from the temple to the corner of the jaw.
    float x = q.x / (38.5 * lerp(1.0, 0.56, smoothstep(-24.0, -62.0, p.y)));
    float side = clamp(x * 0.50, -0.98, 0.98);
    float az = flags_fx.w;
    float arc = 0.86 * (side * sin(az) + sqrt(1.0 - side * side) * cos(az))
              - 0.20 * smoothstep(-52.0, -86.0, p.y);
    float calm = face * (1.0 - smoothstep(1.15, 1.75, abs(x)));
    // Depth hands the light back to the sculpture, a defined nose its own part.
    calm *= (1.0 - 0.60 * relief)
          * (1.0 - 0.90 * nose * bell((p - float2(0.0, -24.0)) / float2(13.0, 18.0)));
    // Cheeks that lean down to the chin do not darken like a beard.
    float3 m = normalize(float3(n.x, n.y * lerp(1.0, 0.3, face * step(n.y, 0.0)), n.z));
    float nl = lerp(dot(m, l), arc, 0.66 * calm);
    float3 light = skin_light(nl, lerp(shadow, 1.0, 0.62 * calm));

    float3 shade = skin * fill_light(n)
                 * lerp(float3(0.74, 0.515, 0.50), float3(0.95, 0.87, 0.84), far_light(n, l));
    float3 c = lerp(shade, skin, light) * grain;
    // Broad sheen on the lit planes, small wet highlights on nose and lip.
    // Smooth skin gathers the sheen to a brighter spot, coarse skin spreads it.
    float3 h = normalize(l + v);
    float ndh = saturate(dot(n, h));
    float sheen = pow(ndh, lerp(7.0, 20.0, even)) * (0.018 + 0.032 * even + 0.055 * smoothstep(0.86, 1.0, even));
    float2 at = float2(q.x - 1.2 * sin(az), q.y);
    float wet = (0.08 * bell((at - float2(0.0, -30.6)) / float2(1.7, 1.5))
               + 0.03 * bell((at - float2(0.0, -14.0)) / float2(1.8, 9.0))) * (0.82 + 2.0 * nose)
              + (0.064 + 0.30 * feature_shade.y)
                * pow(bell((at - float2(-2.6, -59.6)) / float2(3.2, 0.8)), 1.0 + 1.6 * feature_shade.y);
    c += float3(1.0, 0.93, 0.88) * (sheen + wet * face) * light.g;
    return painted_to_scene(c) + (0.30 * skin + 0.06) * back_light(n, v, l) * lerp(0.35, 1.0, shadow);
}

// Painted surfaces keep their drawn folds and highlights. Light rounds them
// with a soft terminator, and polished metal gets a crisp stripe.
float3 drawn_surface(VsOut inp, float4 paint, float3 n, float3 v, float3 l, float shadow) {
    float3 c = paint.rgb * inp.base_color.rgb;
    float cast = smoothstep(0.02, 0.96, shadow);
    if (inp.mat_id == 23u) return painted_to_scene(inp.base_color.rgb);
    if (inp.mat_id == 22u) return painted_to_scene(c * lerp(float3(0.84, 0.78, 0.86), 1.0, cast));

    bool hair = inp.mat_id == 21u;
    // Vertex alpha holds geometry that never opens to the key light.
    float open = 1.3 * (inp.base_color.a - 1.0);
    float nl = dot(n, l) + open;
    float key = smoothstep(-0.16, 0.26, nl);
    float lit = key * cast;
    float value = dot(c, float3(0.2126, 0.7152, 0.0722));
    float3 dim = hair
        ? lerp(float3(0.62, 0.51, 0.57), float3(0.71, 0.72, 0.83), smoothstep(0.22, 0.62, value))
        : lerp(float3(0.50, 0.43, 0.54), float3(0.72, 0.67, 0.80), smoothstep(0.03, 0.55, value));
    dim = lerp(dim, float3(0.90, 0.90, 0.94), far_light(n, l));
    float3 cloth = c * lerp(dim * fill_light(n), 1.0, lit);
    // The plane that faces the key light is a little brighter still.
    cloth *= 1.0 + 0.15 * smoothstep(0.35, 0.95, nl) * lit;
    float3 h = normalize(l + v);
    float ndh = saturate(dot(n, h));
    cloth += (0.35 * c + 0.010) * pow(ndh, hair ? 26.0 : 9.0) * (hair ? 0.55 : 0.30) * cast;

    float3 vn = mul((float3x3)view_mat, n);
    float slope = vn.y * 0.86 + vn.x * 0.42;
    float3 metal = c * lerp(0.46, 1.0, smoothstep(-0.40, 0.02, slope));
    metal *= lerp(1.0, 1.46, smoothstep(0.22, 0.36, slope) * (1.0 - smoothstep(0.56, 0.74, slope)));
    metal *= lerp(float3(0.70, 0.62, 0.70), 1.0, lerp(0.35, 1.0, cast));
    metal += c * 0.65 * hard_step(0.965, ndh) * cast;
    c = lerp(cloth, metal, paint.a);

    return painted_to_scene(c) + (c * 0.85 + 0.022) * back_light(n, v, l) * lerp(0.45, 1.0, shadow);
}

PsOut ps_main(VsOut inp) {
    float sweep_y = render_params.y;
    bool is_anime = render_params.w >= 0.5;
    uint flags = uint(round(max(flags_fx.x, 0.0)));
    bool show_tension = (flags & 2u) != 0u;
    float sweep_active = flags_fx.y;

    // Layer visibility is culled on CPU via SceneLayerRanges so hardware Early-Z (Hi-Z) stays enabled.
    float3 n_geom = normalize(inp.world_normal + float3(1e-6, 0.0, 0.0));
    // Fade fine ribbons as they approach subpixel widths.
    float2 footprint = fwidth(inp.uv);
    float fibre_width = footprint.x;

    float4 paint = paint_map.Sample(paint_samp, inp.uv);
    bool is_painted = inp.mat_id >= 20u && inp.mat_id <= 23u;
    bool drawn_face = inp.mat_id == 7u && (flags & 64u) != 0u;
    float skin_face = inp.mat_id == 7u ? inp.face_mask : 0.0;
    if (is_anime && (is_painted || (drawn_face && !show_tension))) {
        float3 view = normalize(camera_pos_time.xyz - inp.world_pos);
        float3 light = normalize(light_dir_azimuth.xyz);
        // Panels are single sheets, so either side can face the viewer.
        float3 facing = is_painted && dot(n_geom, view) < 0.0 ? -n_geom : n_geom;
        float cast = soft_shadow(inp.world_pos, facing, light, inp.clip_pos.xy, skin_face);
        float3 c = drawn_face ? drawn_skin(inp, facing, view, light, cast)
                              : drawn_surface(inp, paint, facing, view, light, cast);
        // Full roughness marks drawn shading, see `drawn` in ssr_compose.hlsl.
        float rough = is_painted ? lerp(1.0, 0.30, paint.a) : 1.0;
        return make_out(c, facing, rough, drawn_face ? inp.base_color.rgb : paint.rgb * inp.base_color.rgb);
    }

    // Crisp unlit emissive materials for anime eye catchlights & deep ink lines
    if (inp.mat_id == 14u) {
        return make_out(float3(1.55, 1.55, 1.62), n_geom, 0.04, float3(1.0, 1.0, 1.0));
    }
    bool pupil = is_anime && inp.mat_id == 10u && inp.face_mask < -0.5;
    if ((inp.mat_id == 10u && !pupil) || inp.mat_id == 15u || inp.mat_id == 23u) {
        return make_out(inp.base_color.rgb, n_geom, 0.90, inp.base_color.rgb);
    }

    bool is_face_skin = (inp.mat_id == 7u)
        && (inp.face_mask > 0.12)
        && (inp.uv.x >= 0.76 && inp.uv.x <= 0.985 && inp.uv.y >= 0.34 && inp.uv.y <= 0.63);
    float face_pores = saturate(complexion_params.w);
    float face_real = saturate(feature_shade.w);
    float nose_def = saturate(feature_shade.z);

    float3 n = n_geom;
    // Apply procedural Sobel micro-normal maps (skin pores, muscle striations, fabric weave)
    if (detail_params.x > 0.5) {
        float skin_rough_mod = clamp(1.0 - detail_params.y, 0.10, 1.0);
        if (inp.mat_id == 7u) {
            float3 tn = norm_skin.SampleLevel(linear_wrap_samp, inp.uv * 18.0, 0.0).xyz * 2.0 - 1.0;
            float body_str = skin_rough_mod * (is_anime ? 0.05 : 0.20);
            float face_str = lerp(is_anime ? 0.015 : 0.10, is_anime ? 0.14 : 0.32, face_pores);
            float str = lerp(body_str, face_str, saturate(inp.face_mask));
            n = perturb_normal(n, inp.world_pos, inp.uv * 18.0, tn, str);
        } else if (inp.mat_id == 3u || inp.mat_id == 4u) {
            float3 tn = norm_muscle.SampleLevel(linear_wrap_samp, inp.uv * 10.0, 0.0).xyz * 2.0 - 1.0;
            float str = is_anime ? 0.16 : 0.34;
            n = perturb_normal(n, inp.world_pos, inp.uv * 10.0, tn, str);
        } else if (inp.layer_id == 4u || inp.mat_id == 19u) {
            float3 tn = norm_fabric.SampleLevel(linear_wrap_samp, inp.uv * 14.0, 0.0).xyz * 2.0 - 1.0;
            // The weave fades before its threads get thinner than a pixel.
            float threads = max(footprint.x, footprint.y) * 14.0 * 256.0;
            float str = (is_anime ? 0.14 : 0.38) * (1.0 - smoothstep(0.7, 3.0, threads));
            n = perturb_normal(n, inp.world_pos, inp.uv * 14.0, tn, str);
        }
    }

    float3 v = normalize(camera_pos_time.xyz - inp.world_pos);
    if (is_painted && dot(n_geom, v) < 0.0) {
        n_geom = -n_geom;
        n = -n;
    }
    float3 l = normalize(light_dir_azimuth.xyz);
    float3 fill_l = normalize(float3(-l.x * 0.85, 0.35, l.z * 0.65 + 0.35));
    float3 h = normalize(l + v + float3(0.0,0.00001,0.0));
    float ndl = dot(n, l);
    float ndv = clamp(dot(n, v), 0.001, 1.0);
    float ndh = saturate(dot(n, h));
    float fresnel = pow(1.0 - ndv, 3.2);
    float shadow = soft_shadow(inp.world_pos, n_geom, l, inp.clip_pos.xy, skin_face);

    float3 albedo = inp.base_color.rgb;
    float polish = 0.0;
    if (is_painted) {
        albedo *= paint.rgb;
        polish = paint.a;
    }
    // Eye white / irises stay luminous with crisp glossy PMREM reflection
    if (pupil || inp.mat_id == 9u || (inp.mat_id >= 11u && inp.mat_id <= 13u)) {
        float lum = lerp(0.84, 1.12, clamp(ndl * 0.5 + 0.5, 0.0, 1.0));
        float3 refl = env_cube.SampleLevel(linear_wrap_samp, reflect(-v, n), 0.2).rgb;
        bool iris = inp.mat_id != 9u;
        float eye_spec = pow(ndh, 128.0) * (iris ? 0.36 : 0.24);
        float3 eye_col = albedo * lum + refl * (iris ? 0.024 : 0.055)
                       + float3(eye_spec, eye_spec, eye_spec * 1.04);
        if (iris) {
            float2 q = inp.uv;
            float a = atan2(q.y, q.x+1e-7);
            float pattern = sin(34.0*a+1.5*sin(9.0*a)) + 0.42*sin(63.0*a);
            float fibres = smoothstep(0.44,0.58,length(q)) * (1.0-smoothstep(0.8,0.90,length(q)));
            float resolved = 1.0-smoothstep(0.045,0.16,fibre_width);
            eye_col *= 1.0 + 0.14 * pattern * fibres * resolved;
            // The cornea gathers the light at the far side of the iris.
            if (!is_anime) eye_col *= lerp(0.70, 1.45, smoothstep(-0.75, 0.75, -q.y));
            if (is_anime) {
                // Concave iris below a convex corneal reflection. All markings
                // use iris-local coordinates, including when the pupil dilates.
                float r = length(q);
                float aa = min(0.18,max(footprint.x,footprint.y)*0.5);
                float lower = smoothstep(-0.16,0.78,-q.y);
                float shade = smoothstep(-0.14,0.47,q.y+0.26*q.x*q.x);
                float3 jewel = saturate(albedo*2.6 + float3(0.025,0.034,0.078));
                float inner = 0.535 + 0.042*sin(9.0*a + 0.68*sin(4.0*a));
                float petal = 1.0-smoothstep(0.0,0.047+aa,abs(r-inner));
                float ray = 17.0*a + 1.1*sin(5.0*a)+1.8*(r-0.7);
                float rays = pow(saturate(0.54+0.46*sin(ray)),4.0);
                float lightPool = length((q-float2(-0.046,-0.035))*float2(0.95,1.06));
                float caustic = 1.0-smoothstep(0.016,0.113+aa,abs(lightPool-0.72+0.021*sin(ray)));
                float crescent = smoothstep(0.41,0.8,-q.y+0.32*q.x)*(1.0-smoothstep(0.72,0.88,r));
                eye_col = albedo * lerp(float3(0.89,0.77,0.92),float3(0.21,0.17,0.34),shade);
                eye_col *= 1.0 + 0.17*pattern*fibres*resolved;
                eye_col += jewel*(0.42*petal*lower*resolved + 0.49*lower*fibres*rays*resolved
                              + 0.20*caustic*lower + 0.15*crescent);
                eye_col += float3(0.97,0.60,0.25)*caustic*lower*(0.054+0.26*rays*resolved);
                // The convex cornea and painted iris have different parallax.
                // Use the reflected view ray for the key light, and a softer
                // cool window behind the two modelled catchlights.
                float3 reflected = reflect(-v,n);
                float2 pane = q - 0.14*reflected.xy;
                float sky = pane.y + 0.37*pane.x*pane.x - 0.08*l.y;
                float dome = smoothstep(-0.16,0.13+aa,sky)*(1.0-smoothstep(0.13,0.94,sky));
                float arc = 1.0-smoothstep(0.012,0.055+aa,abs(sky-0.065));
                float soft = 1.0-smoothstep(0.65,0.99,r);
                float window = 1.0-smoothstep(0.08,0.23+aa,abs(pane.x+0.37-0.34*pane.y));
                eye_col += soft*(float3(0.043,0.046,0.099)*dome*(0.79+0.94*window)
                               + float3(0.052,0.069,0.115)*arc*smoothstep(0.12,0.75,abs(pane.x)));
                float2 facet = (q-float2(0.329,-0.519))*float2(1.27,0.79);
                float spark = 1.0-smoothstep(0.036,0.097+aa,abs(facet.x)+abs(facet.y));
                // A small four-point reflection at portrait distance. Fade it
                // before either axis is smaller than a pixel at full length.
                float2 star = abs(q-float2(-0.085,0.015))*float2(1.23,0.87);
                float flare = dot(star,float2(1.0,1.0))+9.0*min(star.x,star.y);
                float core = 1.0-smoothstep(0.024,0.086+aa,length(star));
                float gleam = 1.0-smoothstep(0.095,0.225+2.0*aa,flare);
                eye_col += float3(1.0,0.78,0.54)*(0.42*core+0.63*gleam)*resolved;
                float key = smoothstep(0.972,0.999,dot(reflected,l));
                eye_col += float3(0.85,0.93,1.0)*(1.39*spark+0.46*key*key+0.119*pow(ndh,108.0));
                eye_col += float3(0.117,0.054,0.072)*smoothstep(0.13,0.44,-q.y)*soft;
                // A painted iris has a common tangent space across all four
                // material rings. Preserve the petal shape as the gaze turns.
                // Negative pupil intervals carry motif id and blend amount.
                float code = max(-inp.face_mask - 1.0,0.0);
                float motif = floor(0.5 * code + 0.125);
                float blossom = saturate(pupil ? code - 2.0*motif : inp.face_mask);
                float causticEdge = 1.0-smoothstep(0.014,0.060+aa,abs(r-0.75));
                float3 enamel = albedo*lerp(float3(1.01,0.85,0.88),float3(0.29,0.21,0.35),shade);
                enamel += soft*(float3(0.034,0.014,0.032)*dome*(0.48+window) +
                                float3(0.030,0.018,0.036)*arc);
                enamel += float3(1.0,0.59,0.18)*lower*causticEdge*(0.15+0.42*rays*resolved);
                enamel += float3(1.0,0.85,0.58)*spark*1.68;
                if (pupil && blossom>0.0) {
                    // Screen-space antialiasing for the central five petals.
                    float sector = atan2(q.x,q.y+1e-7);
                    sector -= 1.25663706*round(0.79577472*sector);
                    float2 bud = float2(r*sin(sector),r*cos(sector)-0.14)*float2(1.39,1.0);
                    float flower = 1.0-smoothstep(0.131-aa,0.143+aa,length(bud));
                    float2 aq = abs(q);
                    if (motif == 1.0) {
                        flower=1.0-smoothstep(0.275-aa,0.32+aa,aq.x+aq.y+14.0*aq.x*aq.y);
                    } else if (motif == 2.0) {
                        flower=1.0-smoothstep(0.265-aa,0.31+aa,1.6*aq.x+aq.y);
                    } else if (motif == 3.0) {
                        flower=(1.0-smoothstep(0.221-aa,0.266+aa,r))
                            *smoothstep(0.155-aa,0.2+aa,length(q-float2(0.092,0.055)));
                    } else if (motif == 4.0) {
                        flower=1.0-smoothstep(0.045-aa,0.075+aa,length(q-float2(-0.11,0.15)));
                    } else if (motif == 5.0) {
                        float slit=0.075*sqrt(saturate(1.0-aq.y*aq.y/0.16));
                        flower=smoothstep(-aa,0.03+aa,aq.x-slit);
                    }
                    float3 ink = float3(0.063,0.012,0.016)+float3(0.098,0.019,0.016)*lower;
                    enamel = lerp(ink,float3(1.52,1.21,0.91),flower);
                    enamel += float3(0.13,0.062,0.056)*dome;
                }
                eye_col=lerp(eye_col,enamel,blossom);
            }
        } else {
            float lidShade = smoothstep(-0.05,0.32,n.y);
            eye_col *= lerp(float3(1.0,0.98,0.99),float3(0.54,0.48,0.62),lidShade);
            if (is_anime) {
                float corner = smoothstep(0.40,0.87,abs(n.x));
                eye_col *= 1.0-float3(0.07,0.24,0.21)*corner;
                eye_col += float3(0.105,0.086,0.094)*smoothstep(0.05,0.33,-n.y);
            }
        }
        return make_out(eye_col, n, 0.08, albedo);
    }

    // Pixel-crisp procedural facial skin features (freckles, moles, blush, lips, nose shadow, under-eye)
    float face_light = dot(n_geom,l);
    float face_blend = 0.0;
    float lip_mask = 0.0;
    float lip_light = 0.0;
    float nose_light = 0.0;
    float nose_tip_sheen = 0.0;
    if (drawn_face) {
        // The sculpture is lit like any other, only the paint is its own.
        FacePaint painted = paint_face(inp);
        albedo = painted.skin;
        lip_mask = painted.lips;
        float2 tip = (painted.q - float2(0.0, -30.6)) / float2(6.0, 5.0);
        float2 bridge = (painted.q - float2(0.0, -16.0)) / float2(4.0, 11.0);
        nose_tip_sheen = nose_def * painted.face * saturate(bell(tip) + 0.65 * bell(bridge));
    } else if (is_face_skin) {
        float uv_sym_v = uv_anchors_a.x;
        float uv_nt_u = uv_anchors_a.y;
        float uv_eye_u = uv_anchors_a.z;
        float uv_mouth_u = uv_anchors_a.w;
        float uv_eye_dv = max(uv_anchors_b.x, 0.012);
        float uv_du = max(uv_nt_u - uv_eye_u, 0.018);
        float m_w_scale = max(uv_anchors_b.w, 0.65);

        float2 fxy = float2(
            (inp.uv.y - uv_sym_v) / uv_eye_dv,
            (uv_nt_u - inp.uv.x) / uv_du
        );

        if (is_anime && (flags & 4u) != 0u) {
            // A calm arc through forehead, cheeks and chin takes over most of
            // the light, so sockets and lips never break the terminator. It
            // fades out long before the edge of the face.
            float lateral = clamp(fxy.x * 0.47, -0.98, 0.98);
            float forward = sqrt(saturate(1.0 - lateral * lateral));
            float side = sin(flags_fx.w);
            face_light = 0.92 * (lateral * side + forward * cos(flags_fx.w))
                       - 0.24 * smoothstep(0.7, 2.1, -fxy.y);
            float2 shine = (fxy - float2(0.045 * side, 0.030)) * float2(13.0, 15.0);
            float bridge_glow = bell((fxy - float2(0.025 * side, 0.30)) * float2(17.0, 5.0));
            nose_light = (0.85 * bell(shine) + 0.34 * bridge_glow) * nose_def;
            face_blend = saturate(inp.face_mask) * (1.0 - smoothstep(1.05, 2.05, abs(fxy.x)))
                       * (1.0 - smoothstep(1.5, 2.2, -fxy.y)) * lerp(0.62, 0.12, face_real)
                       * smoothstep(0.76, 0.804, inp.uv.x) * smoothstep(0.12, 0.38, inp.face_mask);
        }
        // Exclusion masks so freckles never land on eyeballs or vermilion lips
        float eye_hole_l = exp(-pow((fxy.x - 1.0) / 0.50, 2.0) - pow((fxy.y - 1.02) / 0.30, 2.0));
        float eye_hole_r = exp(-pow((fxy.x + 1.0) / 0.50, 2.0) - pow((fxy.y - 1.02) / 0.30, 2.0));
        float eye_hole = saturate(max(eye_hole_l, eye_hole_r) * 1.4);

        // Anatomical vermilion lip mask with Cupid's bow M-arch (calibrated to UV u ∈ [0.892, 0.923])
        float my_f = (uv_nt_u - uv_mouth_u) / uv_du;
        float lx_n = fxy.x / (0.56 * m_w_scale);
        float ly_rel = fxy.y - my_f;
        float bow_dip = 0.055 * exp(-pow(lx_n / 0.24, 2.0)) - 0.035 * exp(-pow((abs(lx_n) - 0.34) / 0.20, 2.0));
        float upper_h = max(0.01,0.22 * (1.0 - lx_n * lx_n) - bow_dip);
        float lower_h = max(0.01,0.49 * (1.0 - lx_n * lx_n * 0.90));
        float in_u = (1.0 - smoothstep(upper_h * 0.58, upper_h, ly_rel)) * smoothstep(-0.035, 0.020, ly_rel);
        float in_l = (1.0 - smoothstep(lower_h * 0.58, lower_h, -ly_rel)) * smoothstep(-0.035, 0.020, -ly_rel);
        lip_mask = saturate(max(in_u, in_l) * (1.0 - smoothstep(0.88, 1.05, abs(lx_n))));

        // Under-eye warm-mauve orbital crescent
        float under_eye = saturate(
            exp(-pow((abs(fxy.x) - 1.0) / 0.48, 2.0) - pow((fxy.y - 0.68) / 0.18, 2.0))
        ) * saturate(complexion_params.z);
        albedo = lerp(albedo, albedo * float3(0.76, 0.66, 0.68), under_eye * 0.48);

        // Subtle nostril alar shadow crease & nose definition
        float alar_sh = max(
            exp(-pow((abs(fxy.x) - 0.34) / 0.16, 2.0) - pow((fxy.y + 0.08) / 0.14, 2.0)),
            exp(-pow(fxy.x / 0.24, 2.0) - pow((fxy.y + 0.22) / 0.10, 2.0)) * 0.80
        ) * nose_def;
        float bridge_side_sh = exp(-pow((abs(fxy.x) - 0.26) / 0.14, 2.0) - pow((fxy.y - 0.45) / 0.38, 2.0)) * nose_def * 0.42;
        albedo *= (1.0 - saturate((alar_sh * 0.26 + bridge_side_sh * 0.18)));
        nose_tip_sheen = saturate(
            exp(-pow(fxy.x / 0.20, 2.0) - pow(fxy.y / 0.18, 2.0))
            + exp(-pow(fxy.x / 0.12, 2.0) - pow((fxy.y - 0.46) / 0.36, 2.0)) * 0.65
        ) * nose_def;

        // Cheek + Nose-tip blush (combines manual blush & emotion blush cleanly)
        float blush_tot = saturate(complexion_params.x + freckle_style.w * 0.65);
        float cheek_b = max(
            exp(-pow((fxy.x - 0.98) / 0.56, 2.0) - pow((fxy.y - 0.24) / 0.30, 2.0)),
            exp(-pow((fxy.x + 0.98) / 0.56, 2.0) - pow((fxy.y - 0.24) / 0.30, 2.0))
        );
        float nose_b = exp(-pow(fxy.x / 0.42, 2.0) - pow((fxy.y - 0.04) / 0.24, 2.0)) * saturate(complexion_params.y);
        float b_amt = saturate(cheek_b * blush_tot * (is_anime ? 1.28 : 0.88) + nose_b * 0.57) * (1.0 - lip_mask * 0.8);
        albedo = lerp(albedo, blush_color_mole_int.rgb, b_amt);
        if (is_anime) {
            float lash = exp(-pow((abs(fxy.x)-1.02)/0.59,2.0) - pow((fxy.y-1.32)/0.26,2.0));
            albedo *= lerp(1.0,float3(0.88,0.48,0.56),lash*0.72);
            float orbit = (abs(fxy.x)-1.0) / 0.402;
            // The two heads share an eye UV row but have different bridge lengths.
            float lid_arc = 0.0446/uv_du + 0.022*orbit - 0.101*orbit*orbit;
            float aa = min(0.09,0.46*footprint.x/uv_du);
            float crease = (1.0-smoothstep(0.002,0.015+aa,abs(fxy.y-lid_arc)))
                          * (1.0-smoothstep(0.50,0.96,abs(orbit)));
            float under = exp(-pow((fxy.y-0.63-0.16*orbit*orbit)*22.0,2.0))
                        * (1.0-smoothstep(0.38,0.88,abs(orbit)));
            albedo *= 1.0-float3(0.22,0.39,0.37)*crease;
            albedo += float3(0.16,0.106,0.086)*under*complexion_params.z;
            float flush = exp(-pow((abs(fxy.x)-1.13)/0.58,2.0)-pow((fxy.y-0.43)/0.28,2.0));
            albedo *= 1.0 + float3(0.10,-0.47,-0.37)*flush*blush_tot;
            float2 high = float2((abs(fxy.x)-1.13)*4.6,(fxy.y-0.49-0.08*orbit)*14.0);
            float cheek_light = exp(-dot(high,high))*smoothstep(-0.12,0.69,dot(n_geom,l));
            albedo += float3(0.18,0.113,0.096)*cheek_light*sqrt(blush_tot);
            float liner = exp(-pow((fxy.y-lid_arc+0.049)*21.0,2.0))
                        *(1.0-smoothstep(0.52,1.0,abs(orbit)));
            albedo += float3(0.108,0.063,0.047)*liner;
            // The two lip margins are different UV islands. At the centre
            // U jumps by ~0.013 across the opening. Use the lower island.
            float lip_u = 0.9174 - 0.0032*lx_n*lx_n;
            float lower = exp(-pow((inp.uv.x-lip_u)/0.00106,2.0));
            float corner = exp(-pow((abs(lx_n)-0.93)*9.0,2.0)-pow((ly_rel-0.025)*14.0,2.0));
            albedo *= 1.0-float3(0.08,0.22,0.18)*corner;
            lip_light = lower * (exp(-pow((lx_n+0.16)*7.3,2.0))
                               +0.93*exp(-pow((lx_n-0.11)*13.0,2.0)));
            float beneath = exp(-pow(lx_n*1.97,2.0)-pow((ly_rel+0.45)*8.8,2.0));
            albedo *= 1.0-float3(0.07,0.14,0.14)*beneath;
        }
        // A warm penumbra follows the rim of the orbit on the head UVs.
        float lid = exp(-pow((abs(fxy.x)-1.03)/0.50,2.0) - pow((fxy.y-1.02)/0.20,2.0));
        albedo *= lerp(1.0, float3(0.88,0.61,0.65), lid);

        // 3-octave organic cellular freckles (melanin multiply preserves natural tone across all skin colors)
        float f_cov = evaluate_freckles(
            fxy,
            surface_shape(fxy, inp.world_pos),
            freckle_params.x,
            freckle_params.z,
            freckle_params.w,
            freckle_style.x,
            freckle_style.z,
            saturate(eye_hole + lip_mask)
        );
        float f_amt = saturate(f_cov * freckle_params.y * 1.15);
        float3 freckle_tint = lerp(float3(0.24, 0.11, 0.05), float3(0.42, 0.16, 0.04), saturate(freckle_style.y));
        albedo = lerp(albedo, albedo * freckle_tint, f_amt);

        // Beauty marks / moles
        float mole_cov = evaluate_moles(fxy, lip_color_mole_preset.w);
        float mole_amt = saturate(mole_cov * blush_color_mole_int.w * (1.0 - lip_mask));
        albedo = lerp(albedo, albedo * float3(0.16, 0.10, 0.08), mole_amt);

        // Lip vermilion tint
        float lt_amt = lip_mask * saturate(feature_shade.x * (1.42 + 0.24*smoothstep(-0.2,0.1,ly_rel)));
        if (is_anime) {
            float bow = smoothstep(-0.11,0.07,ly_rel);
            lt_amt = saturate(lt_amt*(1.09+0.28*bow));
            albedo *= 1.0-bow*lip_mask*float3(0.085,0.21,0.19);
        }
        albedo = lerp(albedo, lip_color_mole_preset.rgb, lt_amt);
    } else if (inp.mat_id == 7u) {
        float3 freckle_tint = lerp(float3(0.28, 0.14, 0.07), float3(0.46, 0.19, 0.06), saturate(freckle_style.y));
        albedo = lerp(albedo, albedo * freckle_tint, saturate(0.45 * shoulder_freckles(inp.uv) * freckle_params.y));
    }

    float trim = 0.0;
    if (inp.mat_id == 19u && inp.face_mask < -0.005) {
        bool suit = inp.face_mask < -0.4;
        float mm = 1000.0 * (-inp.face_mask - (suit ? 0.50 : 0.01));
        float seam = 1.0-smoothstep(0.24,0.79,abs(mm-4.3));
        float binding = 1.0-smoothstep(4.8,5.7,mm);
        float stitch = 1.0-smoothstep(0.08,0.48,abs(mm-2.85));
        trim = 1.0-smoothstep(0.34,1.9,mm);
        if (suit) {
            float x = abs(inp.uv.x-0.50);
            float y = inp.uv.y;
            float px = clamp(footprint.x+footprint.y,0.00045,0.009);
            float channel = x - (0.09 + 0.52*abs(y-0.43) - 0.001);
            float inset = smoothstep(-px,px,channel);
            float dart = y-0.472-0.67*x;
            float panel = smoothstep(-px,px,dart);
            float3 accent = float3(0.16,0.38,0.43);
            float piping = 1.0-smoothstep(0.0007,0.0012+px,abs(channel+0.003));
            float dart_edge = 1.0-smoothstep(0.0006,0.001+px,abs(dart));
            albedo *= (0.62+0.38*panel)*(1.0-0.58*inset);
            albedo += accent*(0.51*piping + 0.23*dart_edge);
            float glyph = abs(x)+abs(y-0.615)*0.60;
            float border = 1.0-smoothstep(0.0004,0.00094+px,abs(glyph-0.015));
            float core = 1.0-smoothstep(0.005,0.006+px,glyph);
            albedo += float3(0.73,0.52,0.27)*(0.75*border + core);
            albedo = albedo*(1.0-0.64*binding-0.26*seam) +
                     float3(0.039,0.041,0.055)*(trim+0.38*stitch);
        } else {
            albedo += float3(0.020,0.022,0.034)*trim;
        }
    }
    float roughness = 0.55;
    if (inp.mat_id == 7u) {
        roughness = lerp(0.38, 0.28, nose_tip_sheen * 0.65);
        roughness = lerp(roughness, 0.10, lip_mask * saturate(feature_shade.y));
    }
    else if (inp.mat_id == 18u) { roughness = 0.36; }
    else if (inp.mat_id == 19u) {
        // Raised trims and cabochons have their own geometry and finish.
        roughness = inp.face_mask>0.52 ? 0.18 : (inp.face_mask>0.24 ? 0.38 : 0.78);
    }
    else if (is_painted) {
        roughness = inp.mat_id == 22u ? 0.12 : lerp(inp.mat_id == 21u ? 0.46 : 0.74, 0.30, polish);
    }
    else if (inp.mat_id == 3u || inp.mat_id == 4u) { roughness = 0.36; }
    else if (inp.mat_id == 0u) { roughness = 0.58; }
    else if (inp.layer_id == 3u) { roughness = 0.32; }

    float3 env_spec = env_cube.SampleLevel(linear_wrap_samp, reflect(-v, n), roughness * 5.0).rgb;
    float3 env_diff = env_cube.SampleLevel(linear_wrap_samp, n, 4.5).rgb;

    float3 shaded;
    if (is_anime) {
        bool skin = inp.mat_id == 7u;
        float nl = lerp(dot(n_geom, l), face_light, face_blend);
        float cast = smoothstep(0.02, 0.96, shadow);
        float behind = far_light(n_geom, l);
        float light;
        if (skin) {
            float3 lit = skin_light(nl, lerp(shadow, 1.0, 0.25 * face_blend));
            float3 shade = float3(0.72, 0.445, 0.465);
            // Under the chin and the hair even the fill has to come round.
            shade *= lerp(float3(0.78, 0.66, 0.70), 1.0, max(cast, face_blend));
            shade = lerp(shade, float3(1.04, 0.90, 0.90), behind) * fill_light(n_geom);
            light = lit.g;
            shaded = albedo * lerp(shade, float3(1.21, 1.09, 1.08), lit);
            float sheen = 0.055 * pow(ndh, 16.0) + 0.30 * nose_tip_sheen * pow(ndh, 40.0);
            shaded += float3(1.0, 0.90, 0.83) * (sheen + nose_light * 0.17
                    + lip_light * feature_shade.y * 1.2) * lit.g;
        } else {
            // A soft terminator, wider on cloth than on the fine hair locks.
            float width = 0.17 + min(0.10, 0.5 * fwidth(nl));
            light = smoothstep(0.08 - width, 0.08 + width, nl) * cast;
            float3 dim = lerp(float3(0.36, 0.34, 0.48), float3(1.04, 1.01, 1.06), behind);
            float3 tint = lerp(dim * fill_light(n_geom), float3(1.13, 1.08, 1.045), light);
            tint *= lerp(0.80, 1.04, max(smoothstep(-0.2, 0.9, nl), behind));
            shaded = albedo * (tint + env_diff * 0.10);
        }
        if (inp.mat_id == 3u || inp.mat_id == 4u) {
            shaded += float3(0.19,0.10,0.085)*pow(ndh,26.0)*cast;
        } else if (inp.mat_id == 19u) {
            // A soft fabric edge and directional satin reflection.
            float weave = saturate(0.5+4.0*(ndl-dot(n_geom,l)));
            float gloss = pow(ndh,22.0)*(0.67+0.33*weave)*cast;
            shaded += float3(0.038,0.043,0.063)*gloss + float3(0.035,0.039,0.053)*fresnel;
            shaded += float3(0.066,0.078,0.104)*trim*(0.3+0.7*cast)*pow(ndh,6.0);
        } else if (inp.mat_id == 18u) {
            float3 tangent = inp.fibre - n*dot(inp.fibre,n);
            float th = dot(tangent,h)*rsqrt(max(dot(tangent,tangent),1e-20));
            float u = inp.uv.x;
            float t = saturate(inp.uv.y);
            // Resolve long, curved streaks separately from their fine edges.
            // Filter across the fibre and along the reflection to keep the
            // silhouette clean on distant shots and as the head rotates.
            float resolved = 1.0-smoothstep(0.012,0.056,fibre_width);
            float comb = u + 0.026*sin(5.5*t + 4.0*u) - 0.016*sin(10.5*t-u);
            float flow = 36.0*comb;
            float strands = (sin(flow)+0.46*sin(2.14*flow-2.4*t))*resolved;
            float groove = pow(saturate(0.48+0.52*cos(flow*1.73)),8.0)*resolved;
            float primary = th + 0.092*(u-0.37)*(u-0.37) + 0.009*strands;
            float blur = min(0.075,0.52*fwidth(th));
            float band = 1.0-smoothstep(0.045,0.083+blur,abs(primary));
            float halo = 1.0-smoothstep(0.025,0.34,abs(primary+0.035));
            float sheen = 1.0-smoothstep(0.012,0.034+blur,abs(primary-0.048));
            float glint = smoothstep(0.09,0.63,sin(12.7*comb+2.3*t)+0.28*strands)*resolved;
            float spec = smoothstep(0.17,0.94,ndh)*lerp(0.18,1.0,cast);
            float3 silk = lerp(float3(0.70,0.77,1.0),float3(1.0,0.84,0.61),
                               smoothstep(0.03,0.27,albedo.r));
            float root = smoothstep(0.01,0.40,t);
            float sides = smoothstep(0.29,0.51,abs(u-0.5));
            float tip = smoothstep(0.68,1.0,t);
            shaded *= (0.59+0.42*root+0.18*tip+0.058*strands-0.24*groove-0.19*sides);
            shaded *= lerp(float3(0.84,0.72,1.02),float3(1.04,0.99,1.0),light);
            shaded += silk*(0.062*band+0.102*halo+0.28*sheen*glint)
                    *spec*(0.94+0.13*strands-0.30*groove);
            // Warm secondary reflection and cool transmitted light at the tips.
            float echo = (1.0-smoothstep(0.009,0.21,abs(primary+0.53)))*t*spec;
            shaded += (float3(0.045,0.031,0.043)+albedo*0.22)*echo*saturate(ndv*1.32);
            shaded += float3(0.032,0.034,0.065)*tip*(0.21+0.79*light);
        }
        shaded += (albedo * (skin ? 0.42 : 0.85) + (skin ? 0.07 : 0.035))
                * back_light(n_geom, v, l) * lerp(0.40, 1.0, shadow);
    } else {
        // Real PBR: GGX key light, scattering skin, image based fill and two
        // strips that part the silhouette from the backdrop.
        bool skin = inp.mat_id == 7u;
        float alpha = roughness * roughness;
        float3 f0 = lerp(float3(0.04, 0.04, 0.04), albedo, polish);
        float3 f = fresnel_schlick(max(dot(h, v), 0.0), f0);
        float k = (roughness + 1.0);
        k = (k * k) / 8.0;
        float g1v = ndv / (ndv * (1.0 - k) + k);
        float g1l = max(ndl, 0.001) / (max(ndl, 0.001) * (1.0 - k) + k);
        float d = distribution_ggx(ndh, alpha);
        // Oily film over a rougher base.
        if (skin) d = lerp(distribution_ggx(ndh, 0.30), d, 0.35);
        float3 spec = (d * g1v * g1l * f) / max(4.0 * ndv * max(ndl, 0.001), 0.001);

        const float3 key_col = float3(1.62, 1.50, 1.36);
        float cast = smoothstep(0.0, 1.0, shadow);
        float3 diff = skin ? skin_light(dot(n_geom, l) * 0.6 + ndl * 0.4, shadow)
                           : (saturate((ndl + 0.10) / 1.10) * cast).xxx;
        // The scattered part of the light has already travelled through skin.
        float3 base = skin ? pow(max(albedo, 1e-4), float3(0.90, 1.16, 1.20)) : albedo;
        float3 f_env = fresnel_schlick(ndv, f0);
        float3 diff_col = base * (1.0 - f_env) * (1.0 - 0.80 * polish);
        float3 fill = env_diff * fill_light(n) * (skin ? float3(0.60, 0.47, 0.44) : 0.40);
        shaded = diff_col * (fill + key_col * diff * 0.62)
               + spec * key_col * max(ndl, 0.0) * cast * (skin ? 0.55 : 0.65)
               + env_spec * f_env * (1.0 - roughness * 0.55) * lerp(skin ? 0.30 : 0.44, 1.0, polish);
        shaded += diff_col * (saturate(dot(n, fill_l) * 0.8 + 0.2) * 0.16 * float3(0.74, 0.86, 1.06)
                            + far_light(n, l) * 0.48 * float3(0.94, 0.95, 1.00));
        if (skin) {
            float nose_spec = pow(ndh, 42.0) * 0.16 * nose_tip_sheen * cast;
            shaded += float3(1.0, 0.90, 0.84) * nose_spec;
        } else if (inp.mat_id == 18u) {
            // Two shifted highlights across the strands instead of a glossy shell.
            float3 along = inp.fibre - n * dot(inp.fibre, n);
            along *= rsqrt(max(dot(along, along), 1e-8));
            float resolved = 1.0 - smoothstep(0.012, 0.056, fibre_width);
            float strand = sin(118.0 * inp.uv.x + 2.0 * sin(5.0 * inp.uv.y))
                         + 0.6 * sin(47.0 * inp.uv.x - 3.0 * inp.uv.y);
            float grain = 0.055 * strand * resolved;
            float t1 = dot(normalize(along + n * (grain + 0.06)), h);
            float t2 = dot(normalize(along + n * (grain - 0.16)), h);
            float s1 = pow(sqrt(saturate(1.0 - t1 * t1)), 190.0);
            float s2 = pow(sqrt(saturate(1.0 - t2 * t2)), 34.0);
            float facing = saturate(ndl + 0.35) * cast;
            float tone = 1.0 + 0.16 * strand * resolved;
            shaded = diff_col * (env_diff * 0.36 + key_col * 0.50 * diff) * tone
                   + (0.050 * s1 * float3(0.92, 0.98, 1.14) + (0.70 * albedo + 0.006) * s2) * key_col * facing
                   + env_spec * f_env * 0.16;
        }
        shaded += (diff_col * 0.55 + 0.035) * back_light(n_geom, v, l) * lerp(0.5, 1.0, shadow)
                * (is_painted && polish > 0.5 ? 1.6 : 1.0);
    }

    if (inp.mat_id == 19u && inp.face_mask > 0.22) {
        float lit = lerp(0.32,1.0,shadow);
        if (inp.face_mask > 0.52) {
            float3 reflection = reflect(-v,n);
            float stripe = 1.0-smoothstep(0.04,0.24,abs(reflection.y-0.29));
            float glint = smoothstep(0.9,0.995,ndh);
            float3 gold = albedo*(0.50+0.88*saturate(ndl)+stripe*0.9)
                        + float3(1.0,0.89,0.55)*(0.55*glint+0.21*fresnel);
            float3 stone = albedo*(0.38+0.62*saturate(ndl)+1.48*saturate(-n.y))
                         + float3(0.68,1.0,0.98)*(glint*glint+0.28*fresnel);
            if (inp.face_mask > 0.95) {
                float lacquer = pow(saturate(ndh), 78.0);
                stone = albedo*(0.52+0.69*saturate(ndl))+float3(0.90,0.70,0.82)*(0.30*lacquer+0.055*fresnel);
            }
            shaded = lerp(shaded,(inp.face_mask > 0.8 ? stone : gold)*lit,0.81);
        } else {
            shaded += float3(0.14,0.10,0.12)*pow(ndh,40.0)*lit;
        }
    }

    // Crisp glossy lip specular highlight works smoothly in both Anime NPR & Real PBR
    if (lip_mask > 0.02 && feature_shade.y > 0.01) {
        float lip_gl = lip_mask * saturate(feature_shade.y);
        float spec_l = pow(max(ndh, 0.0), 76.0) * 0.85 * max(ndl + 0.15, 0.0);
        shaded += (env_spec * 0.32 + float3(1.0, 0.94, 0.96) * spec_l) * lip_gl;
    }

    if (show_tension && (inp.mat_id == 3u || inp.mat_id == 6u ||
        inp.mat_id == 7u || inp.mat_id == 19u)) {
        float load = saturate(inp.tension);
        float3 ramp = lerp(float3(0.055,0.30,0.29), float3(1.0,0.43,0.10),smoothstep(0.04,0.54,load));
        ramp = lerp(ramp,float3(1.0,0.05,0.028),smoothstep(0.54,0.92,load));
        float veil = (1.0-smoothstep(0.0,0.76,inp.face_mask));
        float mix = lerp(0.36*veil,0.97,smoothstep(0.0,0.32,load));
        shaded = lerp(shaded,ramp*(0.56+0.44*saturate(ndl*0.6+0.4)*shadow),mix);
    }

    if (sweep_active > 0.01) {
        float band = exp(-pow((inp.world_pos.y - sweep_y) * 18.0, 2.0));
        shaded = lerp(shaded, accent_color.rgb * 1.65, clamp(band * (0.55 + fresnel * 0.65), 0.0, 0.95));
    }

    return make_out(shaded, n, roughness, albedo);
}
