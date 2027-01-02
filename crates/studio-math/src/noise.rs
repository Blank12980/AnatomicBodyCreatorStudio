/// Deterministic PRNG ported from `mulberry32` in the studio prototype.
#[derive(Clone, Debug)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// Returns a deterministic float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = (self.state ^ (self.state >> 15)).wrapping_mul(1 | self.state);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        let bits = t ^ (t >> 14);
        (bits as f64 / 4_294_967_296.0) as f32
    }
}

/// Deterministic 2D integer hash returning `[0.0, 1.0)`.
#[must_use]
pub fn hash2(ix: i32, iy: i32, seed: i32) -> f32 {
    let mut h = (ix.wrapping_mul(374_761_393))
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041)) as u32;
    h ^= h >> 13;
    h = h.wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as f64 / 4_294_967_296.0) as f32
}

/// Smoothstepped 2D value noise in `[0.0, 1.0)`.
#[must_use]
pub fn value_noise_2d(x: f32, y: f32, seed: i32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let ixi = ix as i32;
    let iyi = iy as i32;
    let a = hash2(ixi, iyi, seed);
    let b = hash2(ixi + 1, iyi, seed);
    let c = hash2(ixi, iyi + 1, seed);
    let d = hash2(ixi + 1, iyi + 1, seed);
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

/// Tileable 2D value noise with integer period `period >= 1`.
#[must_use]
pub fn value_noise_tileable(u: f32, v: f32, period: i32, seed: i32) -> f32 {
    let p = period.max(1);
    let x = u * p as f32;
    let y = v * p as f32;
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let x0 = (ix as i32).rem_euclid(p);
    let x1 = (x0 + 1) % p;
    let y0 = (iy as i32).rem_euclid(p);
    let y1 = (y0 + 1) % p;
    let a = hash2(x0, y0, seed);
    let b = hash2(x1, y0, seed);
    let c = hash2(x0, y1, seed);
    let d = hash2(x1, y1, seed);
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

/// Multi-octave tileable fractional Brownian motion in `[0.0, 1.0)`.
#[must_use]
pub fn fbm_tileable(u: f32, v: f32, base_period: i32, seed: i32, octaves: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut period = base_period.max(1);
    let mut norm = 0.0f32;
    for i in 0..octaves {
        sum += amp * value_noise_tileable(u, v, period, seed.wrapping_add(i as i32 * 53));
        norm += amp;
        amp *= 0.5;
        period = period.saturating_mul(2);
    }
    if norm > 0.0 {
        sum / norm
    } else {
        0.0
    }
}

/// Low-discrepancy Halton radical-inverse sequence returning values in `[0.0, 1.0)`.
#[must_use]
pub fn halton(index: u32, base: u32) -> f32 {
    let b = base.max(2);
    let mut f = 1.0_f32;
    let mut r = 0.0_f32;
    let mut i = index;
    while i > 0 {
        f /= b as f32;
        r += f * (i % b) as f32;
        i /= b;
    }
    r
}

/// Deterministic 3D integer hash returning `[0.0, 1.0)`.
#[must_use]
pub fn hash3(ix: i32, iy: i32, iz: i32, seed: i32) -> f32 {
    let mut h = (ix.wrapping_mul(73_856_093)
        ^ iy.wrapping_mul(19_349_663)
        ^ iz.wrapping_mul(83_492_791)
        ^ seed.wrapping_mul(2_654_435_761_u32 as i32)) as u32;
    h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(3_266_489_917);
    h ^= h >> 16;
    (h as f64 / 4_294_967_296.0) as f32
}

/// Seamless tileable 3D value noise with integer period `period >= 1` returning `[0.0, 1.0)`.
#[must_use]
pub fn value_noise_3d_tileable(x: f32, y: f32, z: f32, period: i32, seed: i32) -> f32 {
    let p = period.max(1);
    let ix = x.floor();
    let iy = y.floor();
    let iz = z.floor();
    let fx = x - ix;
    let fy = y - iy;
    let fz = z - iz;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let x0 = (ix as i32).rem_euclid(p);
    let y0 = (iy as i32).rem_euclid(p);
    let z0 = (iz as i32).rem_euclid(p);
    let x1 = (x0 + 1) % p;
    let y1 = (y0 + 1) % p;
    let z1 = (z0 + 1) % p;

    let c000 = hash3(x0, y0, z0, seed);
    let c100 = hash3(x1, y0, z0, seed);
    let c010 = hash3(x0, y1, z0, seed);
    let c110 = hash3(x1, y1, z0, seed);
    let c001 = hash3(x0, y0, z1, seed);
    let c101 = hash3(x1, y0, z1, seed);
    let c011 = hash3(x0, y1, z1, seed);
    let c111 = hash3(x1, y1, z1, seed);

    let x00 = c000 + (c100 - c000) * ux;
    let x10 = c010 + (c110 - c010) * ux;
    let x01 = c001 + (c101 - c001) * ux;
    let x11 = c011 + (c111 - c011) * ux;
    let y0v = x00 + (x10 - x00) * uy;
    let y1v = x01 + (x11 - x01) * uy;
    y0v + (y1v - y0v) * uz
}

/// Generates a seamless `size × size × size` `R8_UNORM` 2-octave 3D tileable fBm volume.
#[must_use]
pub fn generate_noise_volume_3d(size: u32, seed: i32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let inv = 1.0 / s as f32;
    let mut out = vec![0u8; s * s * s];
    for z in 0..s {
        let fz = z as f32 * inv;
        for y in 0..s {
            let fy = y as f32 * inv;
            for x in 0..s {
                let fx = x as f32 * inv;
                let n0 = value_noise_3d_tileable(fx * 4.0, fy * 4.0, fz * 4.0, 4, seed);
                let n1 =
                    value_noise_3d_tileable(fx * 8.0, fy * 8.0, fz * 8.0, 8, seed.wrapping_add(73));
                let v = (n0 * 0.65 + n1 * 0.35).clamp(0.0, 1.0);
                out[(z * s + y) * s + x] = (v * 255.0).round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mulberry32_is_deterministic_and_bounded() {
        let mut a = Mulberry32::new(42);
        let mut b = Mulberry32::new(42);
        let mut c = Mulberry32::new(43);

        let mut differs_from_c = false;
        for _ in 0..64 {
            let va = a.next_f32();
            let vb = b.next_f32();
            let vc = c.next_f32();
            assert!((0.0..1.0).contains(&va));
            assert_eq!(va.to_bits(), vb.to_bits());
            if va.to_bits() != vc.to_bits() {
                differs_from_c = true;
            }
        }
        assert!(differs_from_c);
    }

    #[test]
    fn fbm_tileable_wraps_seamlessly() {
        for sample in 0..8 {
            let t = sample as f32 / 8.0;
            let u0 = fbm_tileable(0.0, t, 4, 17, 4);
            let u1 = fbm_tileable(1.0, t, 4, 17, 4);
            assert!((u0 - u1).abs() < 1e-6, "u seam mismatch: {u0} vs {u1}");

            let v0 = fbm_tileable(t, 0.0, 4, 17, 4);
            let v1 = fbm_tileable(t, 1.0, 4, 17, 4);
            assert!((v0 - v1).abs() < 1e-6, "v seam mismatch: {v0} vs {v1}");
            assert!((0.0..=1.0).contains(&u0));
        }
    }

    #[test]
    fn value_noise_2d_is_bounded_and_repeatable() {
        let a = value_noise_2d(3.25, -1.75, 101);
        let b = value_noise_2d(3.25, -1.75, 101);
        assert_eq!(a.to_bits(), b.to_bits());
        assert!((0.0..=1.0).contains(&a));
    }

    #[test]
    fn halton_sequence_is_in_unit_interval_and_well_distributed() {
        let mut sum2 = 0.0_f32;
        let mut sum3 = 0.0_f32;
        for i in 1..=32 {
            let h2 = halton(i, 2);
            let h3 = halton(i, 3);
            assert!(h2 > 0.0 && h2 < 1.0, "h2 out of (0,1): {h2}");
            assert!(h3 > 0.0 && h3 < 1.0, "h3 out of (0,1): {h3}");
            sum2 += h2;
            sum3 += h3;
        }
        assert!((sum2 / 32.0 - 0.5).abs() < 0.12);
        assert!((sum3 / 32.0 - 0.5).abs() < 0.12);
        assert_eq!(halton(1, 2), 0.5);
    }

    #[test]
    fn value_noise_3d_tileable_wraps_on_all_axes() {
        let p = 4;
        for i in 0..4 {
            let a = i as f32 * 0.73;
            let b = (i + 1) as f32 * 0.61;
            let dx = (value_noise_3d_tileable(0.0, a, b, p, 9)
                - value_noise_3d_tileable(p as f32, a, b, p, 9))
            .abs();
            let dy = (value_noise_3d_tileable(a, 0.0, b, p, 9)
                - value_noise_3d_tileable(a, p as f32, b, p, 9))
            .abs();
            let dz = (value_noise_3d_tileable(a, b, 0.0, p, 9)
                - value_noise_3d_tileable(a, b, p as f32, p, 9))
            .abs();
            assert!(dx < 1e-6, "x seam mismatch: {dx}");
            assert!(dy < 1e-6, "y seam mismatch: {dy}");
            assert!(dz < 1e-6, "z seam mismatch: {dz}");
        }
    }

    #[test]
    fn noise_volume_3d_has_expected_size_and_variance() {
        let vol = generate_noise_volume_3d(16, 42);
        assert_eq!(vol.len(), 16 * 16 * 16);
        let min = *vol.iter().min().unwrap();
        let max = *vol.iter().max().unwrap();
        assert!(
            max.saturating_sub(min) > 40,
            "volume contrast too low: {min}..{max}"
        );
    }
}
