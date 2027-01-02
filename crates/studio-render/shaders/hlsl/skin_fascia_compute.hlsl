struct SkinVertexIn {
    float4 pos_face_mask;
    float4 normal_crease;
    float4 head_center_pad;
    float4 fascia_info;
};

struct SkinVertexOut {
    float4 pos_tension;
    float4 normal_valid;
    float4 tangent;
};

cbuffer SkinParams : register(b0) {
    float4 weights;
    float4 fx;
};

StructuredBuffer<SkinVertexIn> inputs : register(t0);
RWStructuredBuffer<SkinVertexOut> outputs : register(u0);

[numthreads(64, 1, 1)]
void main(uint3 dtid : SV_DispatchThreadID) {
    uint i = dtid.x;
    uint v_count = uint(round(max(weights.w, 0.0)));
    if (i >= v_count) {
        return;
    }

    SkinVertexIn inp = inputs[i];
    float3 pos = inp.pos_face_mask.xyz;
    float fm = inp.pos_face_mask.w;
    float3 n = normalize(inp.normal_crease.xyz + float3(1e-6, 0.0, 0.0));
    float3 head_c = inp.head_center_pad.xyz;

    float disp = inp.fascia_info.x * weights.x + inp.fascia_info.y * weights.y;
    float3 final_pos = pos + n * disp;

    float3 sphere_n = normalize(final_pos - head_c + float3(0.0, 1e-6, 0.0));
    float3 final_n = normalize(lerp(n, sphere_n, clamp(fm * weights.z, 0.0, 1.0)) + float3(1e-6, 0.0, 0.0));
    float3 ref_axis = (abs(final_n.y) < 0.9) ? float3(0.0, 1.0, 0.0) : float3(1.0, 0.0, 0.0);
    float3 tang = normalize(cross(final_n, ref_axis) + float3(1e-6, 0.0, 0.0));

    SkinVertexOut outv;
    outv.pos_tension = float4(final_pos, inp.fascia_info.z);
    outv.normal_valid = float4(final_n, 1.0);
    outv.tangent = float4(tang, 1.0);
    outputs[i] = outv;
}
