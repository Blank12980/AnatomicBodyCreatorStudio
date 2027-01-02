// Screen-space 2D overlay shader (powers both the native Hourglass Loader & Testbench egui UI).
cbuffer OverlayCb : register(b0) {
    float4 screen_size; // x=width, y=height
};

Texture2D<float4> tex : register(t0);
SamplerState linear_samp : register(s0);

struct VsIn {
    float2 pos : POSITION;
    float2 uv : TEXCOORD0;
    float4 color : COLOR0;
};

struct VsOut {
    float4 clip_pos : SV_Position;
    float2 uv : TEXCOORD0;
    float4 color : COLOR0;
};

VsOut vs_main(VsIn inp) {
    float2 ndc = float2(
        (inp.pos.x / max(screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (inp.pos.y / max(screen_size.y, 1.0)) * 2.0
    );
    VsOut o;
    o.clip_pos = float4(ndc, 0.0, 1.0);
    o.uv = inp.uv;
    o.color = inp.color;
    return o;
}

float4 ps_main(VsOut inp) : SV_Target {
    return tex.Sample(linear_samp, inp.uv) * inp.color;
}
