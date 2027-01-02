StructuredBuffer<uint> input_buf : register(t0);
RWStructuredBuffer<uint> output_buf : register(u0);

[numthreads(64, 1, 1)]
void main(uint3 dtid : SV_DispatchThreadID) {
    uint i = dtid.x;
    uint len = 0;
    uint stride = 0;
    output_buf.GetDimensions(len, stride);
    if (i >= len) {
        return;
    }
    output_buf[i] = input_buf[i] * 2u + i;
}
