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
    float4 render_params; // x=peeler, y=sweep_y, z=outline_px, w=is_anime
    float4 flags_fx;
    float4 bg_params;
};

struct VsIn {
    float4 position : POSITION;
    float4 normal : NORMAL;
    float4 uv_layer : TEXCOORD0;
    float4 color : COLOR0;
};

struct VsOut {
    float4 clip_pos : SV_Position;
    nointerpolation uint layer_id : TEXCOORD0;
    nointerpolation uint mat_id : TEXCOORD1;
    nointerpolation float drawn : TEXCOORD2;
};

struct PsOut {
    float4 hdr : SV_Target0;
    float4 gbuf_normal : SV_Target1;
    float4 gbuf_albedo : SV_Target2;
};

VsOut vs_main(VsIn inp) {
    float lf = floor(inp.uv_layer.z + 1e-4);
    uint layer = uint(clamp(lf, 0.0, 5.0));
    uint mat_id = uint(round(max(inp.uv_layer.z - lf, 0.0) * 100.0));
    // Differentiate the perspective divide along the world normal. The
    // silhouette stays at the requested pixel width, even in a close-up.
    float4 clip = mul(view_proj,float4(inp.position.xyz,1.0));
    float4 slope = mul(view_proj,float4(inp.normal.xyz,0.0));
    float2 vp = max(viewport_params.xy,1.0);
    float2 dir = (slope.xy*clip.w-clip.xy*slope.w)*vp;
    dir *= rsqrt(max(dot(dir,dir),1e-8));
    float width = mat_id == 18u ? 0.88 : (mat_id == 19u ? 0.78 : 1.0);
    if (mat_id == 18u) {
        float fine = saturate(length(float3(inp.normal.w,inp.uv_layer.w,inp.color.a))-1.0);
        width *= 1.0 - 0.94*fine;
    }
    if (mat_id == 7u) width *= lerp(1.0,0.65,saturate(inp.uv_layer.w));
    if (mat_id == 20u || mat_id == 21u) width = 0.86;
    if ((mat_id >= 9u && mat_id <= 17u) || mat_id >= 22u) width = 0.0;
    clip.xy += dir*clip.w*(2.0*render_params.z*width/vp);
    // Lips, nostrils and ears fold within a line width of the skin. Set the
    // shell back so that only real silhouettes and overlaps are drawn.
    if (mat_id == 7u) {
        float pixel = 2.0*clip.w/(vp.y*length(view_proj[1].xyz));
        float3 away = normalize(inp.position.xyz-camera_pos_time.xyz);
        float4 back = mul(view_proj,float4(inp.position.xyz+away*pixel*render_params.z*3.5,1.0));
        clip.z = back.z/back.w*clip.w;
    }
    VsOut o;
    o.clip_pos = clip;
    o.layer_id = layer;
    o.mat_id = mat_id;
    o.drawn = (uint(round(max(flags_fx.x, 0.0))) & 64u) != 0u ? 1.0 : 0.0;
    return o;
}

PsOut ps_main(VsOut inp) {
    // Only outlined skin/hair/outfit buckets are submitted by CPU (no discard -> preserves Early-Z).
    PsOut o;
    float3 ink = inp.mat_id == 7u ? float3(0.105,0.033,0.039) : float3(0.009,0.008,0.021);
    if (inp.mat_id == 7u) ink = lerp(ink, float3(0.235,0.062,0.052), inp.drawn);
    if (inp.mat_id == 21u) ink = float3(0.036,0.014,0.020);
    if (inp.mat_id == 20u) ink = float3(0.016,0.009,0.013);
    o.hdr = float4(ink,1.0);
    o.gbuf_normal = float4(0.5, 0.5, 1.0, 0.96);
    o.gbuf_albedo = o.hdr;
    return o;
}
