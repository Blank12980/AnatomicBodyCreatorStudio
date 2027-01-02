struct MuscleInput {
    float4 origin_rest_len;
    float4 insertion_rest_rx;
    float4 rest_rz_vol_scale;
    float4 meta;
};

struct MuscleOutput {
    float4 center_len;
    float4 radii_vol_err;
    float4 axis_tension;
    float4 meta;
};

StructuredBuffer<MuscleInput> inputs : register(t0);
RWStructuredBuffer<MuscleOutput> outputs : register(u0);

static const float PI = 3.14159265359;

[numthreads(32, 1, 1)]
void main(uint3 dtid : SV_DispatchThreadID) {
    uint i = dtid.x;
    uint len = 0;
    uint stride = 0;
    outputs.GetDimensions(len, stride);
    if (i >= len) {
        return;
    }

    MuscleInput inp = inputs[i];
    float3 o = inp.origin_rest_len.xyz;
    float l0 = max(inp.origin_rest_len.w, 0.02);
    float3 ins = inp.insertion_rest_rx.xyz;
    float scale = clamp(inp.rest_rz_vol_scale.z, 0.6, 1.5);
    float rx0 = inp.insertion_rest_rx.w * scale;
    float rz0 = inp.rest_rz_vol_scale.x * scale;
    float v0 = (4.0 / 3.0) * PI * rx0 * rz0 * (l0 * 0.5);

    float3 delta = ins - o;
    float raw_l = max(length(delta), 0.005);
    float3 axis = delta / raw_l;
    float l = clamp(raw_l, l0 * 0.45, l0 * 1.65);

    float k = sqrt(l0 / l);
    float rx = rx0 * k;
    float rz = rz0 * k;
    float v = (4.0 / 3.0) * PI * rx * rz * (l * 0.5);
    float vol_err = abs(v - v0) / max(v0, 1e-8);
    float tension = clamp(abs((l0 - l) / l0) * 2.8, 0.0, 1.0);

    MuscleOutput outv;
    outv.center_len = float4((o + ins) * 0.5, l);
    outv.radii_vol_err = float4(rx, rz, v, vol_err);
    outv.axis_tension = float4(axis, tension);
    outv.meta = float4(inp.rest_rz_vol_scale.w, 0.0, 0.0, 0.0);
    outputs[i] = outv;
}
