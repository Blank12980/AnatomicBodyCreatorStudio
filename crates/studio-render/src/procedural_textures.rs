use studio_math::{fbm_tileable, generate_noise_volume_3d, hash2, Vec3};

/// One mip level of a 6-face RGBA32F cubemap (`+X, -X, +Y, -Y, +Z, -Z`).
#[derive(Clone, Debug)]
pub struct CubemapMipLevel {
    pub size: u32,
    pub faces_rgba32f: [Vec<[f32; 4]>; 6],
}

/// Complete set of CPU-synthesized procedural textures uploaded to native DX12 at startup.
#[derive(Clone, Debug)]
pub struct StudioProceduralAssets {
    pub normal_size: u32,
    pub skin_normal_rgba8: Vec<u8>,
    pub muscle_normal_rgba8: Vec<u8>,
    pub fabric_normal_rgba8: Vec<u8>,
    pub env_dark_mips: Vec<CubemapMipLevel>,
    pub env_light_mips: Vec<CubemapMipLevel>,
    pub noise_3d_size: u32,
    pub noise_3d_r8: Vec<u8>,
}

impl StudioProceduralAssets {
    /// Generates all procedural studio textures (256px normal maps, 64px×6-mip cubemaps, 32³ noise).
    #[must_use]
    pub fn generate() -> Self {
        let normal_size = 256;
        let noise_3d_size = 32;
        Self {
            normal_size,
            skin_normal_rgba8: generate_skin_pore_normal_map(normal_size),
            muscle_normal_rgba8: generate_muscle_fiber_normal_map(normal_size),
            fabric_normal_rgba8: generate_fabric_weave_normal_map(normal_size),
            env_dark_mips: generate_studio_softbox_cubemap(false, 64, 6),
            env_light_mips: generate_studio_softbox_cubemap(true, 64, 6),
            noise_3d_size,
            noise_3d_r8: generate_noise_volume_3d(noise_3d_size, 42),
        }
    }
}

/// Seamless tileable Sobel / finite-difference height-to-normal RGBA8 converter
/// (ported from `heightCanvasToNormalCanvas` in `planner-realism.js`).
#[must_use]
pub fn height_to_normal_rgba8(height: &[f32], w: u32, h: u32, strength: f32) -> Vec<u8> {
    let ww = w.max(1) as usize;
    let hh = h.max(1) as usize;
    let mut out = vec![0u8; ww * hh * 4];
    let sample = |x: isize, y: isize| -> f32 {
        let xx = x.rem_euclid(ww as isize) as usize;
        let yy = y.rem_euclid(hh as isize) as usize;
        height.get(yy * ww + xx).copied().unwrap_or(0.5)
    };
    for y in 0..hh {
        let yi = y as isize;
        for x in 0..ww {
            let xi = x as isize;
            let h_l = sample(xi - 1, yi);
            let h_r = sample(xi + 1, yi);
            let h_u = sample(xi, yi - 1);
            let h_d = sample(xi, yi + 1);
            let mut nx = (h_l - h_r) * strength;
            let mut ny = (h_u - h_d) * strength;
            let mut nz = 1.0_f32;
            let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            nx /= len;
            ny /= len;
            nz /= len;
            let idx = (y * ww + x) * 4;
            out[idx] = clamp_u8((nx * 0.5 + 0.5) * 255.0);
            out[idx + 1] = clamp_u8((ny * 0.5 + 0.5) * 255.0);
            out[idx + 2] = clamp_u8((nz * 0.5 + 0.5) * 255.0);
            out[idx + 3] = 255;
        }
    }
    out
}

/// Generates seamless fine skin micro-pore tangent-space normal map (`RGBA8`).
#[must_use]
pub fn generate_skin_pore_normal_map(size: u32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let inv = 1.0 / s as f32;
    let mut h = vec![0.0_f32; s * s];
    for y in 0..s {
        let v = y as f32 * inv;
        for x in 0..s {
            let u = x as f32 * inv;
            let broad = fbm_tileable(u, v, 8, 101, 3);
            let fine = fbm_tileable(u, v, 24, 211, 2);
            // Tiny cellular dimples approximating dermal pores
            let gx = (u * 32.0).fract() - 0.5;
            let gy = (v * 32.0).fract() - 0.5;
            let jitter = (hash2((u * 32.0) as i32, (v * 32.0) as i32, 313) - 0.5) * 0.25;
            let d = ((gx + jitter) * (gx + jitter) + (gy - jitter) * (gy - jitter)).sqrt();
            let pore = (1.0 - (d / 0.22).min(1.0)).powi(2) * 0.30;
            h[y * s + x] = (broad * 0.35 + fine * 0.65 - pore).clamp(0.0, 1.0);
        }
    }
    height_to_normal_rgba8(&h, size, size, 2.1)
}

/// Generates seamless anisotropic striated muscle fiber tangent-space normal map (`RGBA8`).
#[must_use]
pub fn generate_muscle_fiber_normal_map(size: u32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let inv = 1.0 / s as f32;
    let mut h = vec![0.0_f32; s * s];
    for y in 0..s {
        let v = y as f32 * inv;
        for x in 0..s {
            let u = x as f32 * inv;
            let warp = (fbm_tileable(u, v, 4, 401, 3) - 0.5) * 0.35;
            let bundle = ((u + warp * 0.14) * std::f32::consts::TAU * 12.0).sin() * 0.5 + 0.5;
            let fine_fiber = ((u + warp * 0.08) * std::f32::consts::TAU * 36.0).sin() * 0.5 + 0.5;
            let grain = fbm_tileable(u, v, 10, 419, 2);
            h[y * s + x] = (bundle * 0.50 + fine_fiber * 0.28 + grain * 0.22).clamp(0.0, 1.0);
        }
    }
    height_to_normal_rgba8(&h, size, size, 2.8)
}

/// Generates seamless warp/weft fabric weave tangent-space normal map (`RGBA8`),
/// ported from `createFabricWeaveTextures` in `planner-realism.js`.
#[must_use]
pub fn generate_fabric_weave_normal_map(size: u32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let inv = 1.0 / s as f32;
    let mut h = vec![0.0_f32; s * s];
    for y in 0..s {
        let v = y as f32 * inv;
        let weft = (y as f32 * std::f32::consts::FRAC_PI_2).sin() * 0.5 + 0.5;
        for x in 0..s {
            let u = x as f32 * inv;
            let warp = (x as f32 * std::f32::consts::FRAC_PI_2).sin() * 0.5 + 0.5;
            let slub = (fbm_tileable(u, v, 8, 509, 2) - 0.5) * 0.20;
            let check = (((x >> 1) + (y >> 1)) & 1) != 0;
            let weave = if check { warp } else { weft };
            let grain = (hash2(x as i32, y as i32, 521) - 0.5) * 0.14;
            h[y * s + x] = (weave * 0.68 + slub + grain + 0.16).clamp(0.0, 1.0);
        }
    }
    height_to_normal_rgba8(&h, size, size, 2.6)
}

/// Generates a superellipse soft radial contact shadow sprite (`RGBA8`),
/// ported from `createContactShadowTexture` in `planner-realism.js`.
#[must_use]
pub fn generate_contact_shadow_rgba8(size: u32) -> Vec<u8> {
    let s = size.max(1) as usize;
    let half = s as f32 * 0.5;
    let mut out = vec![0u8; s * s * 4];
    for y in 0..s {
        let ny = (y as f32 + 0.5 - half) / half;
        for x in 0..s {
            let nx = (x as f32 + 0.5 - half) / half;
            let d = nx.abs().powf(2.8) + ny.abs().powf(2.8);
            let r = d.powf(1.0 / 2.8);
            let a = if r < 1.0 {
                let k = 1.0 - r;
                (k * k * (0.95 - 0.1 * r)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let idx = (y * s + x) * 4;
            out[idx] = 16;
            out[idx + 1] = 14;
            out[idx + 2] = 12;
            out[idx + 3] = clamp_u8(a * 255.0);
        }
    }
    out
}

/// Generates a pre-filtered 6-face studio softbox environment cubemap (`base_size × base_size × mip_levels`),
/// modeled after `createArchitecturalEnvironment` in `planner-realism.js`.
#[must_use]
pub fn generate_studio_softbox_cubemap(
    is_light_theme: bool,
    base_size: u32,
    mip_levels: u32,
) -> Vec<CubemapMipLevel> {
    struct SoftboxCard {
        dir: Vec3,
        color: [f32; 3],
        intensity: f32,
        sharpness: f32,
    }
    let cards = if is_light_theme {
        [
            SoftboxCard {
                dir: Vec3::new(0.62, 0.42, 0.66).normalize(),
                color: [1.0, 0.98, 0.94],
                intensity: 2.30,
                sharpness: 10.0,
            },
            SoftboxCard {
                dir: Vec3::new(-0.72, 0.28, 0.58).normalize(),
                color: [0.88, 0.93, 1.0],
                intensity: 1.45,
                sharpness: 6.5,
            },
            SoftboxCard {
                dir: Vec3::new(0.0, 0.96, 0.12).normalize(),
                color: [1.0, 1.0, 1.0],
                intensity: 1.35,
                sharpness: 5.5,
            },
            SoftboxCard {
                dir: Vec3::new(0.08, 0.36, -0.92).normalize(),
                color: [0.82, 0.90, 1.0],
                intensity: 1.25,
                sharpness: 8.5,
            },
            SoftboxCard {
                dir: Vec3::new(0.0, -0.98, -0.08).normalize(),
                color: [0.76, 0.80, 0.82],
                intensity: 0.65,
                sharpness: 2.5,
            },
        ]
    } else {
        [
            SoftboxCard {
                dir: Vec3::new(0.62, 0.46, 0.62).normalize(),
                color: [1.0, 0.92, 0.82],
                intensity: 2.15,
                sharpness: 12.0,
            },
            SoftboxCard {
                dir: Vec3::new(-0.75, 0.32, 0.55).normalize(),
                color: [0.64, 0.78, 1.0],
                intensity: 1.20,
                sharpness: 7.0,
            },
            SoftboxCard {
                dir: Vec3::new(0.0, 0.97, 0.10).normalize(),
                color: [0.96, 0.97, 1.0],
                intensity: 1.05,
                sharpness: 6.0,
            },
            SoftboxCard {
                dir: Vec3::new(0.10, 0.42, -0.90).normalize(),
                color: [0.70, 0.84, 0.96],
                intensity: 1.35,
                sharpness: 9.5,
            },
            SoftboxCard {
                dir: Vec3::new(0.0, -0.98, -0.05).normalize(),
                color: [0.22, 0.25, 0.28],
                intensity: 0.35,
                sharpness: 2.0,
            },
        ]
    };

    let (sky_lo, sky_hi) = if is_light_theme {
        ([0.38_f32, 0.40, 0.42], [0.72, 0.76, 0.82])
    } else {
        ([0.07_f32, 0.08, 0.10], [0.22, 0.26, 0.32])
    };

    let mips = mip_levels.max(1);
    let mut out = Vec::with_capacity(mips as usize);
    for m in 0..mips {
        let size = (base_size >> m).max(1);
        let rough = if mips > 1 {
            m as f32 / (mips - 1) as f32
        } else {
            0.0
        };
        // Smooth angular lobe widening approximating GGX pre-convolution across mip levels.
        let exp_scale = (1.0 - rough * 0.86).max(0.12);
        let exp_pow_mul = exp_scale * exp_scale;
        let energy_norm = 1.0 / (1.0 + rough * 1.45);
        let inv_s = 1.0 / size as f32;

        let faces: [Vec<[f32; 4]>; 6] = std::array::from_fn(|face| {
            let mut pixels = vec![[0.0_f32; 4]; (size * size) as usize];
            for y in 0..size {
                let v = (y as f32 + 0.5) * inv_s * 2.0 - 1.0;
                for x in 0..size {
                    let u = (x as f32 + 0.5) * inv_s * 2.0 - 1.0;
                    let dir = cubemap_face_dir(face, u, v);
                    let up = (dir.y * 0.5 + 0.5).clamp(0.0, 1.0);
                    let mut rgb = [
                        sky_lo[0] + (sky_hi[0] - sky_lo[0]) * up,
                        sky_lo[1] + (sky_hi[1] - sky_lo[1]) * up,
                        sky_lo[2] + (sky_hi[2] - sky_lo[2]) * up,
                    ];
                    for c in &cards {
                        let ndl = dir.dot(c.dir).max(0.0);
                        let p = (c.sharpness * exp_pow_mul).max(1.0);
                        let w = ndl.powf(p) * c.intensity * energy_norm;
                        rgb[0] += c.color[0] * w;
                        rgb[1] += c.color[1] * w;
                        rgb[2] += c.color[2] * w;
                    }
                    pixels[(y * size + x) as usize] = [rgb[0], rgb[1], rgb[2], 1.0];
                }
            }
            pixels
        });
        out.push(CubemapMipLevel {
            size,
            faces_rgba32f: faces,
        });
    }
    out
}

/// DirectX / HLSL cubemap direction mapping for face index `0..6` (`+X, -X, +Y, -Y, +Z, -Z`).
#[inline]
fn cubemap_face_dir(face: usize, u: f32, v: f32) -> Vec3 {
    let raw = match face {
        0 => Vec3::new(1.0, -v, -u),  // +X
        1 => Vec3::new(-1.0, -v, u),  // -X
        2 => Vec3::new(u, 1.0, v),    // +Y
        3 => Vec3::new(u, -1.0, -v),  // -Y
        4 => Vec3::new(u, -v, 1.0),   // +Z
        _ => Vec3::new(-u, -v, -1.0), // -Z
    };
    raw.normalize()
}

#[inline]
fn clamp_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_height_produces_neutral_tangent_normal() {
        let h = vec![0.5_f32; 16 * 16];
        let n = height_to_normal_rgba8(&h, 16, 16, 2.2);
        assert_eq!(n.len(), 16 * 16 * 4);
        for px in n.chunks_exact(4) {
            assert_eq!(px, &[128, 128, 255, 255]);
        }
    }

    #[test]
    fn procedural_normal_maps_are_normalized_and_non_flat() {
        for map in [
            generate_skin_pore_normal_map(64),
            generate_muscle_fiber_normal_map(64),
            generate_fabric_weave_normal_map(64),
        ] {
            assert_eq!(map.len(), 64 * 64 * 4);
            let mut max_xy_dev = 0.0_f32;
            for px in map.chunks_exact(4) {
                let nx = px[0] as f32 / 127.5 - 1.0;
                let ny = px[1] as f32 / 127.5 - 1.0;
                let nz = px[2] as f32 / 127.5 - 1.0;
                let len = (nx * nx + ny * ny + nz * nz).sqrt();
                assert!((len - 1.0).abs() < 0.06, "unnormalized normal len={len}");
                assert!(nz > 0.0);
                max_xy_dev = max_xy_dev.max(nx.abs().max(ny.abs()));
            }
            assert!(max_xy_dev > 0.04, "normal map looks flat: {max_xy_dev}");
        }
    }

    #[test]
    fn studio_cubemap_is_finite_positive_and_prefiltered() {
        let mips = generate_studio_softbox_cubemap(false, 32, 5);
        assert_eq!(mips.len(), 5);
        assert_eq!(mips[0].size, 32);
        assert_eq!(mips[4].size, 2);
        let mut peak0 = 0.0_f32;
        for face in &mips[0].faces_rgba32f {
            for px in face {
                assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0));
                peak0 = peak0.max(px[0].max(px[1]).max(px[2]));
            }
        }
        let mut peak4 = 0.0_f32;
        for face in &mips[4].faces_rgba32f {
            for px in face {
                peak4 = peak4.max(px[0].max(px[1]).max(px[2]));
            }
        }
        assert!(
            peak0 > peak4,
            "expected rougher mip to attenuate sharp peak: {peak0} vs {peak4}"
        );
    }

    #[test]
    fn contact_shadow_center_is_darker_than_corners() {
        let tex = generate_contact_shadow_rgba8(64);
        let corner_a = tex[3];
        let center_a = tex[((32 * 64) + 32) * 4 + 3];
        assert!(center_a > 200);
        assert_eq!(corner_a, 0);
    }
}
