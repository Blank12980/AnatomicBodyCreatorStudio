struct XpbdParticle {
    float4 pos_inv_mass;
    float4 prev_rest_len;
    float4 vel_damping;
    float4 constraint;
};

struct XpbdCollider {
    float4 a_radius;
    float4 b_pad;
};

cbuffer XpbdParams : register(b0) {
    float4 gravity_dt;
    float4 counts;
};

StructuredBuffer<XpbdCollider> colliders : register(t0);
RWStructuredBuffer<XpbdParticle> particles : register(u0);

float3 push_out_capsule(float3 p, float margin, float3 a, float3 b, float radius) {
    float3 ab = b - a;
    float len2 = dot(ab, ab);
    float t = (len2 > 1e-6) ? clamp(dot(p - a, ab) / len2, 0.0, 1.0) : 0.0;
    float3 closest = a + ab * t;
    float3 d = p - closest;
    float dist = length(d);
    float min_d = radius + margin;
    if (dist < min_d) {
        float3 n = (dist > 1e-5) ? (d / dist) : float3(0.0, 1.0, 0.0);
        return closest + n * min_d;
    }
    return p;
}

[numthreads(64, 1, 1)]
void main(uint3 dtid : SV_DispatchThreadID) {
    uint i = dtid.x;
    uint p_count = uint(round(max(counts.x, 0.0)));
    if (i >= p_count) {
        return;
    }

    XpbdParticle pt = particles[i];
    float inv_m = pt.pos_inv_mass.w;
    if (inv_m <= 1e-6) {
        return;
    }

    float dt = clamp(gravity_dt.w, 0.0005, 0.02);
    float3 grav = gravity_dt.xyz;
    float damp = clamp(pt.vel_damping.w, 0.0, 0.99);
    float max_spd = max(counts.z, 1.0);

    float3 pos = pt.pos_inv_mass.xyz;
    float3 prev = pt.prev_rest_len.xyz;
    float3 vel = clamp((pos - prev) / dt * (1.0 - damp) + grav * dt, -max_spd, max_spd);
    float3 next_pos = pos + vel * dt;

    int parent_idx = int(round(pt.constraint.x));
    float rest_len = pt.prev_rest_len.w;
    if (parent_idx >= 0 && uint(parent_idx) < p_count && rest_len > 1e-4) {
        float3 p_par = particles[uint(parent_idx)].pos_inv_mass.xyz;
        float3 diff = next_pos - p_par;
        float dist = max(length(diff), 1e-5);
        float c = dist - rest_len;
        float comp = max(pt.constraint.y, 0.0) / (dt * dt);
        float lambda = -c / (inv_m + comp);
        next_pos += (diff / dist) * (lambda * inv_m);
    }

    uint col_count = uint(round(max(counts.y, 0.0)));
    float margin = max(pt.constraint.z, 0.002);
    for (uint ci = 0; ci < col_count; ++ci) {
        XpbdCollider col = colliders[ci];
        next_pos = push_out_capsule(next_pos, margin, col.a_radius.xyz, col.b_pad.xyz, col.a_radius.w);
    }

    pt.prev_rest_len.xyz = pos;
    pt.pos_inv_mass.xyz = next_pos;
    pt.vel_damping.xyz = (next_pos - pos) / dt;
    particles[i] = pt;
}
