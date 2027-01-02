use bytemuck::{cast_slice, Pod};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32_FLOAT,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R8_UNORM,
    DXGI_SAMPLE_DESC,
};

use crate::device::{com_err, record_barriers, transition_barrier};
use crate::Dx12Error;

pub const fn align_up_256(n: usize) -> usize {
    (n + 255) & !255
}

pub const fn align_up_512(n: usize) -> usize {
    (n + 511) & !511
}

/// Converts IEEE-754 `f32` to `f16` bit pattern, safely clamping non-finite values.
#[must_use]
pub fn f32_to_f16_bits(val: f32) -> u16 {
    if !val.is_finite() {
        return if val.is_nan() {
            0
        } else if val.is_sign_positive() {
            0x7BFF // max finite half
        } else {
            0xFBFF
        };
    }
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;

    if exp == 0 {
        return sign;
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7BFF;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (1 - new_exp);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    sign | ((new_exp as u16) << 10) | ((mant + 0x1000) >> 13) as u16
}

pub fn default_heap_props(ty: D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: ty,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
        CreationNodeMask: 1,
        VisibleNodeMask: 1,
    }
}

pub fn buffer_desc(size: u64, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Alignment: 0,
        Width: size.max(256),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT(0),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
    }
}

pub fn create_committed_buffer(
    device: &ID3D12Device,
    heap_ty: D3D12_HEAP_TYPE,
    size: u64,
    flags: D3D12_RESOURCE_FLAGS,
    initial_state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, Dx12Error> {
    let mut res: Option<ID3D12Resource> = None;
    let desc = buffer_desc(size, flags);
    let hp = default_heap_props(heap_ty);
    unsafe {
        device.CreateCommittedResource(
            &hp,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            initial_state,
            None,
            &mut res,
        )
    }
    .map_err(|e| com_err("CreateCommittedResource(buffer)", e))?;
    res.ok_or_else(|| Dx12Error::Other("null buffer resource".to_owned()))
}

pub fn query_msaa_sample_count(device: &ID3D12Device) -> u32 {
    let required = [
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_D32_FLOAT,
        DXGI_FORMAT_R32_FLOAT,
    ];
    for fmt in required {
        let mut info = D3D12_FEATURE_DATA_MULTISAMPLE_QUALITY_LEVELS {
            Format: fmt,
            SampleCount: 4,
            Flags: D3D12_MULTISAMPLE_QUALITY_LEVELS_FLAG_NONE,
            NumQualityLevels: 0,
        };
        let hr = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_MULTISAMPLE_QUALITY_LEVELS,
                std::ptr::from_mut(&mut info).cast(),
                std::mem::size_of::<D3D12_FEATURE_DATA_MULTISAMPLE_QUALITY_LEVELS>() as u32,
            )
        };
        if hr.is_err() || info.NumQualityLevels == 0 {
            return 1;
        }
    }
    4
}

#[allow(clippy::too_many_arguments)]
pub fn create_texture_2d_msaa(
    device: &ID3D12Device,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    sample_count: u32,
    flags: D3D12_RESOURCE_FLAGS,
    initial_state: D3D12_RESOURCE_STATES,
    clear_value: Option<&D3D12_CLEAR_VALUE>,
) -> Result<ID3D12Resource, Dx12Error> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: u64::from(width.max(1)),
        Height: height.max(1),
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: sample_count.max(1),
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: flags,
    };
    let hp = default_heap_props(D3D12_HEAP_TYPE_DEFAULT);
    let mut res: Option<ID3D12Resource> = None;
    unsafe {
        device.CreateCommittedResource(
            &hp,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            initial_state,
            clear_value.map(|v| v as *const _),
            &mut res,
        )
    }
    .map_err(|e| com_err("CreateCommittedResource(tex2d_msaa)", e))?;
    res.ok_or_else(|| Dx12Error::Other("null texture2d msaa resource".to_owned()))
}

pub fn create_texture_2d(
    device: &ID3D12Device,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    flags: D3D12_RESOURCE_FLAGS,
    initial_state: D3D12_RESOURCE_STATES,
    clear_value: Option<&D3D12_CLEAR_VALUE>,
) -> Result<ID3D12Resource, Dx12Error> {
    create_texture_2d_msaa(
        device,
        width,
        height,
        format,
        1,
        flags,
        initial_state,
        clear_value,
    )
}

/// Persistently mapped linear upload ring used for per-frame constant buffers & transient buffers.
pub struct UploadArena {
    pub resource: ID3D12Resource,
    pub gpu_base: u64,
    pub ptr: *mut u8,
    pub capacity: usize,
    pub cursor: usize,
}

unsafe impl Send for UploadArena {}

impl UploadArena {
    pub fn new(device: &ID3D12Device, capacity: usize) -> Result<Self, Dx12Error> {
        let cap = align_up_256(capacity.max(4096));
        let resource = create_committed_buffer(
            device,
            D3D12_HEAP_TYPE_UPLOAD,
            cap as u64,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_GENERIC_READ,
        )?;
        let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        unsafe { resource.Map(0, None, Some(&mut ptr)) }
            .map_err(|e| com_err("UploadArena::Map", e))?;
        let gpu_base = unsafe { resource.GetGPUVirtualAddress() };
        Ok(Self {
            resource,
            gpu_base,
            ptr: ptr.cast(),
            capacity: cap,
            cursor: 0,
        })
    }

    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    pub fn alloc_bytes(&mut self, bytes: &[u8], align: usize) -> Result<(u64, u64), Dx12Error> {
        let mask = align.max(1) - 1;
        let aligned = (self.cursor + mask) & !mask;
        let end = aligned + bytes.len();
        if end > self.capacity {
            return Err(Dx12Error::Other(format!(
                "UploadArena overflow: need {end} > {}",
                self.capacity
            )));
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.ptr.add(aligned), bytes.len());
        }
        self.cursor = end;
        Ok((aligned as u64, self.gpu_base + aligned as u64))
    }

    pub fn alloc_cbv<T: Pod>(&mut self, val: &T) -> Result<u64, Dx12Error> {
        let bytes = bytemuck::bytes_of(val);
        let size = align_up_256(bytes.len());
        let mask = 255usize;
        let aligned = (self.cursor + mask) & !mask;
        let end = aligned + size;
        if end > self.capacity {
            return Err(Dx12Error::Other("UploadArena CBV overflow".to_owned()));
        }
        unsafe {
            std::ptr::write_bytes(self.ptr.add(aligned), 0, size);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.ptr.add(aligned), bytes.len());
        }
        self.cursor = end;
        Ok(self.gpu_base + aligned as u64)
    }
}

impl Drop for UploadArena {
    fn drop(&mut self) {
        unsafe {
            self.resource.Unmap(0, None);
        }
    }
}

/// Uploads two buffers (e.g. VB + IB) inside a single GPU command list & fence flush.
#[allow(clippy::too_many_arguments)]
pub fn upload_two_buffers_sync<A: Pod, B: Pod>(
    dev: &mut crate::device::Dx12Device,
    data_a: &[A],
    flags_a: D3D12_RESOURCE_FLAGS,
    state_a: D3D12_RESOURCE_STATES,
    data_b: &[B],
    flags_b: D3D12_RESOURCE_FLAGS,
    state_b: D3D12_RESOURCE_STATES,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let bytes_a: &[u8] = cast_slice(data_a);
    let bytes_b: &[u8] = cast_slice(data_b);
    let size_a = (bytes_a.len().max(256)) as u64;
    let size_b = (bytes_b.len().max(256)) as u64;
    let dst_a = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_DEFAULT,
        size_a,
        flags_a,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    let dst_b = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_DEFAULT,
        size_b,
        flags_b,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    let stage_a = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_UPLOAD,
        size_a,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let stage_b = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_UPLOAD,
        size_b,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage_a.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("stage_a Map", e))?;
    unsafe { std::ptr::copy_nonoverlapping(bytes_a.as_ptr(), ptr.cast(), bytes_a.len()) };
    unsafe { stage_a.Unmap(0, None) };
    let mut ptr_b: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage_b.Map(0, None, Some(&mut ptr_b)) }.map_err(|e| com_err("stage_b Map", e))?;
    unsafe { std::ptr::copy_nonoverlapping(bytes_b.as_ptr(), ptr_b.cast(), bytes_b.len()) };
    unsafe { stage_b.Unmap(0, None) };

    let da_c = dst_a.clone();
    let db_c = dst_b.clone();
    dev.execute_one_shot(|cmd| {
        record_barriers(
            cmd,
            &mut [
                transition_barrier(
                    &da_c,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                ),
                transition_barrier(
                    &db_c,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                ),
            ],
        );
        unsafe {
            cmd.CopyBufferRegion(&da_c, 0, &stage_a, 0, bytes_a.len() as u64);
            cmd.CopyBufferRegion(&db_c, 0, &stage_b, 0, bytes_b.len() as u64);
        }
        record_barriers(
            cmd,
            &mut [
                transition_barrier(&da_c, D3D12_RESOURCE_STATE_COPY_DEST, state_a),
                transition_barrier(&db_c, D3D12_RESOURCE_STATE_COPY_DEST, state_b),
            ],
        );
        Ok(())
    })?;
    Ok((dst_a, dst_b))
}

pub fn upload_buffer_sync<T: Pod>(
    dev: &mut crate::device::Dx12Device,
    data: &[T],
    flags: D3D12_RESOURCE_FLAGS,
    final_state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, Dx12Error> {
    let bytes: &[u8] = cast_slice(data);
    let size = (bytes.len().max(256)) as u64;
    let dst = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_DEFAULT,
        size,
        flags,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    let stage = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_UPLOAD,
        size,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("stage Map", e))?;
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len()) };
    unsafe { stage.Unmap(0, None) };

    let dst_c = dst.clone();
    dev.execute_one_shot(|cmd| {
        record_barriers(
            cmd,
            &mut [transition_barrier(
                &dst_c,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )],
        );
        unsafe { cmd.CopyBufferRegion(&dst_c, 0, &stage, 0, bytes.len() as u64) };
        record_barriers(
            cmd,
            &mut [transition_barrier(
                &dst_c,
                D3D12_RESOURCE_STATE_COPY_DEST,
                final_state,
            )],
        );
        Ok(())
    })?;
    Ok(dst)
}

pub fn read_staging_vec<T: Pod>(buf: &ID3D12Resource, count: usize) -> Result<Vec<T>, Dx12Error> {
    let byte_len = count * std::mem::size_of::<T>();
    let range = D3D12_RANGE {
        Begin: 0,
        End: byte_len,
    };
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { buf.Map(0, Some(&range), Some(&mut ptr)) }
        .map_err(|e| com_err("read_staging_vec Map", e))?;
    let slice = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), byte_len) };
    let out = cast_slice::<u8, T>(slice).to_vec();
    let empty = D3D12_RANGE { Begin: 0, End: 0 };
    unsafe { buf.Unmap(0, Some(&empty)) };
    Ok(out)
}

/// Generates a premultiplied-alpha 2×2 box-downsampled mip chain (up to `max_mips` levels)
/// and uploads it in a single 512B-aligned DX12 staging buffer (`DXGI_FORMAT_R8G8B8A8_UNORM`).
/// Eliminates aliasing & dark rounded-corner fringes when 3D diegetic UI panels are angled.
pub fn upload_rgba8_mipmapped_on_cmd(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    width: u32,
    height: u32,
    rgba8: &[u8],
    srv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
    max_mips: u32,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let mips = build_mips(width, height, rgba8, max_mips, true);
    upload_mips_on_cmd(device, cmd, &mips, DXGI_FORMAT_R8G8B8A8_UNORM, srv_cpu)
}

/// Uploads a painted sRGB atlas. Its alpha is a finish mask, not coverage,
/// so colour is averaged without weighting. The chain stops while the tiles
/// are still wider than the filter footprint.
pub fn upload_painted_atlas_on_cmd(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    size: u32,
    rgba8: &[u8],
    srv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let mips = build_mips(size, size, rgba8, 6, false);
    upload_mips_on_cmd(device, cmd, &mips, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, srv_cpu)
}

type MipLevel = (u32, u32, Vec<u8>);

fn build_mips(
    width: u32,
    height: u32,
    rgba8: &[u8],
    max_mips: u32,
    alpha_is_coverage: bool,
) -> Vec<MipLevel> {
    let w0 = width.max(1);
    let h0 = height.max(1);
    let mut mips: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(max_mips.max(1) as usize);
    mips.push((w0, h0, rgba8.to_vec()));
    while (mips.len() as u32) < max_mips.max(1) {
        let (pw, ph, ref prev) = *mips.last().expect("mip 0 exists");
        if pw <= 2 && ph <= 2 {
            break;
        }
        let nw = (pw / 2).max(1);
        let nh = (ph / 2).max(1);
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            let sy0 = (y * 2).min(ph - 1);
            let sy1 = (y * 2 + 1).min(ph - 1);
            for x in 0..nw {
                let sx0 = (x * 2).min(pw - 1);
                let sx1 = (x * 2 + 1).min(pw - 1);
                let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
                let mut pr = 0u32;
                let mut pg = 0u32;
                let mut pb = 0u32;
                let mut pa = 0u32;
                let mut weight = 0u32;
                for (sx, sy) in coords {
                    let i = ((sy * pw + sx) * 4) as usize;
                    if i + 3 < prev.len() {
                        let a = u32::from(prev[i + 3]);
                        let k = if alpha_is_coverage { a } else { 1 };
                        pr += u32::from(prev[i]) * k;
                        pg += u32::from(prev[i + 1]) * k;
                        pb += u32::from(prev[i + 2]) * k;
                        pa += a;
                        weight += k;
                    }
                }
                let oi = ((y * nw + x) * 4) as usize;
                let avg_a = (pa + 2) / 4;
                if let Some(nz) = std::num::NonZeroU32::new(weight) {
                    let denom = nz.get();
                    next[oi] = ((pr + denom / 2) / denom).min(255) as u8;
                    next[oi + 1] = ((pg + denom / 2) / denom).min(255) as u8;
                    next[oi + 2] = ((pb + denom / 2) / denom).min(255) as u8;
                }
                next[oi + 3] = avg_a.min(255) as u8;
            }
        }
        mips.push((nw, nh, next));
    }
    mips
}

fn upload_mips_on_cmd(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    mips: &[MipLevel],
    format: DXGI_FORMAT,
    srv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let &(w0, h0, _) = mips
        .first()
        .ok_or_else(|| Dx12Error::Other("empty mip chain".to_owned()))?;
    let mip_count = mips.len() as u16;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: u64::from(w0),
        Height: h0,
        DepthOrArraySize: 1,
        MipLevels: mip_count,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let hp = default_heap_props(D3D12_HEAP_TYPE_DEFAULT);
    let mut tex_opt: Option<ID3D12Resource> = None;
    unsafe {
        device.CreateCommittedResource(
            &hp,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut tex_opt,
        )
    }
    .map_err(|e| com_err("CreateCommittedResource(tex2d_mip)", e))?;
    let tex = tex_opt.ok_or_else(|| Dx12Error::Other("null mip tex2d resource".to_owned()))?;

    struct MipLayout {
        sub_idx: u32,
        offset: u64,
        w: u32,
        h: u32,
        pitch: u32,
    }
    let mut layouts = Vec::with_capacity(mips.len());
    let mut cursor = 0usize;
    for (mi, (mw, mh, _)) in mips.iter().enumerate() {
        let pitch = align_up_256((*mw * 4) as usize);
        cursor = align_up_512(cursor);
        layouts.push(MipLayout {
            sub_idx: mi as u32,
            offset: cursor as u64,
            w: *mw,
            h: *mh,
            pitch: pitch as u32,
        });
        cursor += pitch * (*mh as usize);
    }

    let stage = create_committed_buffer(
        device,
        D3D12_HEAP_TYPE_UPLOAD,
        cursor.max(512) as u64,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("mip stage Map", e))?;
    let base_ptr = ptr.cast::<u8>();
    for (lay, (_, _, data)) in layouts.iter().zip(mips.iter()) {
        let row_bytes = (lay.w * 4) as usize;
        for y in 0..(lay.h as usize) {
            let src_start = y * row_bytes;
            let src_end = (src_start + row_bytes).min(data.len());
            if src_start < src_end {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        data[src_start..src_end].as_ptr(),
                        base_ptr.add(lay.offset as usize + y * lay.pitch as usize),
                        src_end - src_start,
                    );
                }
            }
        }
    }
    unsafe { stage.Unmap(0, None) };

    for lay in &layouts {
        let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(tex.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: lay.sub_idx,
            },
        };
        let src_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(stage.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: lay.offset,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: format,
                        Width: lay.w,
                        Height: lay.h,
                        Depth: 1,
                        RowPitch: lay.pitch,
                    },
                },
            },
        };
        unsafe {
            cmd.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
            let mut d = dst_loc;
            let mut s = src_loc;
            let _ = std::mem::ManuallyDrop::take(&mut d.pResource);
            let _ = std::mem::ManuallyDrop::take(&mut s.pResource);
        }
    }
    record_barriers(
        cmd,
        &mut [transition_barrier(
            &tex,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )],
    );

    let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: u32::from(mip_count),
                PlaneSlice: 0,
                ResourceMinLODClamp: 0.0,
            },
        },
    };
    unsafe { device.CreateShaderResourceView(&tex, Some(&srv_desc), srv_cpu) };
    Ok((tex, stage))
}

/// Uploads an RGBA8 texture into a default-heap DX12 texture with 256B row-pitch alignment.
pub fn upload_rgba8_texture_on_cmd(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    width: u32,
    height: u32,
    rgba8: &[u8],
    format: DXGI_FORMAT,
    srv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let w = width.max(1);
    let h = height.max(1);
    let row_bytes = (w * 4) as usize;
    let pitch = align_up_256(row_bytes);
    let stage_size = (pitch * h as usize) as u64;

    let tex = create_texture_2d(
        device,
        w,
        h,
        format,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
        None,
    )?;
    let stage = create_committed_buffer(
        device,
        D3D12_HEAP_TYPE_UPLOAD,
        stage_size,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("tex stage Map", e))?;
    for y in 0..(h as usize) {
        let src_start = y * row_bytes;
        let src_end = (src_start + row_bytes).min(rgba8.len());
        if src_start < src_end {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    rgba8[src_start..src_end].as_ptr(),
                    ptr.cast::<u8>().add(y * pitch),
                    src_end - src_start,
                );
            }
        }
    }
    unsafe { stage.Unmap(0, None) };

    let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(tex.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: 0,
        },
    };
    let src_loc = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(stage.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: w,
                    Height: h,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            },
        },
    };
    unsafe {
        cmd.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
        let mut d = dst_loc;
        let mut s = src_loc;
        let _ = std::mem::ManuallyDrop::take(&mut d.pResource);
        let _ = std::mem::ManuallyDrop::take(&mut s.pResource);
    }
    record_barriers(
        cmd,
        &mut [transition_barrier(
            &tex,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )],
    );

    let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                PlaneSlice: 0,
                ResourceMinLODClamp: 0.0,
            },
        },
    };
    unsafe { device.CreateShaderResourceView(&tex, Some(&srv_desc), srv_cpu) };
    Ok((tex, stage))
}

/// Uploads a 6-face RGBA32F cubemap mip chain into a default-heap `DXGI_FORMAT_R16G16B16A16_FLOAT` `TextureCube`.
/// Each mip entry holds `(size, &[face0..face5])`. Subresource offsets are 512B-aligned per DX12 rules.
pub fn upload_cubemap_rgba16f_on_cmd(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    mips: &[(u32, &[Vec<[f32; 4]>; 6])],
    srv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let mip_count = mips.len().max(1);
    let base_size = mips.first().map_or(1, |m| m.0.max(1));

    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: u64::from(base_size),
        Height: base_size,
        DepthOrArraySize: 6,
        MipLevels: mip_count as u16,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let hp = default_heap_props(D3D12_HEAP_TYPE_DEFAULT);
    let mut tex_opt: Option<ID3D12Resource> = None;
    unsafe {
        device.CreateCommittedResource(
            &hp,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut tex_opt,
        )
    }
    .map_err(|e| com_err("CreateCommittedResource(cubemap)", e))?;
    let tex = tex_opt.ok_or_else(|| Dx12Error::Other("null cubemap resource".to_owned()))?;

    struct SubLayout {
        sub_idx: u32,
        offset: u64,
        size: u32,
        pitch: u32,
        face: usize,
        mip: usize,
    }
    let mut layouts = Vec::with_capacity(6 * mip_count);
    let mut cursor = 0usize;
    for face in 0..6usize {
        for (mip, (sz, _)) in mips.iter().enumerate() {
            let s = (*sz).max(1);
            let row_bytes = (s as usize) * 8; // 4 × f16
            let pitch = align_up_256(row_bytes);
            cursor = align_up_512(cursor);
            layouts.push(SubLayout {
                sub_idx: (mip + face * mip_count) as u32,
                offset: cursor as u64,
                size: s,
                pitch: pitch as u32,
                face,
                mip,
            });
            cursor += pitch * (s as usize);
        }
    }

    let stage = create_committed_buffer(
        device,
        D3D12_HEAP_TYPE_UPLOAD,
        cursor.max(512) as u64,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("cube stage Map", e))?;
    let base_ptr = ptr.cast::<u8>();
    for lay in &layouts {
        let pixels = &mips[lay.mip].1[lay.face];
        let s = lay.size as usize;
        for y in 0..s {
            let row_ptr = unsafe { base_ptr.add(lay.offset as usize + y * lay.pitch as usize) };
            let out_u16 = unsafe { std::slice::from_raw_parts_mut(row_ptr.cast::<u16>(), s * 4) };
            for x in 0..s {
                let p = pixels
                    .get(y * s + x)
                    .copied()
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                out_u16[x * 4] = f32_to_f16_bits(p[0]);
                out_u16[x * 4 + 1] = f32_to_f16_bits(p[1]);
                out_u16[x * 4 + 2] = f32_to_f16_bits(p[2]);
                out_u16[x * 4 + 3] = f32_to_f16_bits(p[3]);
            }
        }
    }
    unsafe { stage.Unmap(0, None) };

    for lay in &layouts {
        let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(tex.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: lay.sub_idx,
            },
        };
        let src_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(stage.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: lay.offset,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                        Width: lay.size,
                        Height: lay.size,
                        Depth: 1,
                        RowPitch: lay.pitch,
                    },
                },
            },
        };
        unsafe {
            cmd.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
            let mut d = dst_loc;
            let mut s = src_loc;
            let _ = std::mem::ManuallyDrop::take(&mut d.pResource);
            let _ = std::mem::ManuallyDrop::take(&mut s.pResource);
        }
    }
    record_barriers(
        cmd,
        &mut [transition_barrier(
            &tex,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )],
    );

    let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURECUBE,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            TextureCube: D3D12_TEXCUBE_SRV {
                MostDetailedMip: 0,
                MipLevels: mip_count as u32,
                ResourceMinLODClamp: 0.0,
            },
        },
    };
    unsafe { device.CreateShaderResourceView(&tex, Some(&srv_desc), srv_cpu) };
    Ok((tex, stage))
}

/// Uploads a `size × size × size` `R8_UNORM` 3D volume texture (`Texture3D<float>`).
pub fn upload_volume_r8_on_cmd(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    size: u32,
    data: &[u8],
    srv_cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> Result<(ID3D12Resource, ID3D12Resource), Dx12Error> {
    let s = size.max(1);
    let pitch = align_up_256(s as usize);
    let stage_size = (pitch * s as usize * s as usize) as u64;

    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D,
        Alignment: 0,
        Width: u64::from(s),
        Height: s,
        DepthOrArraySize: s as u16,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let hp = default_heap_props(D3D12_HEAP_TYPE_DEFAULT);
    let mut tex_opt: Option<ID3D12Resource> = None;
    unsafe {
        device.CreateCommittedResource(
            &hp,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut tex_opt,
        )
    }
    .map_err(|e| com_err("CreateCommittedResource(tex3d)", e))?;
    let tex = tex_opt.ok_or_else(|| Dx12Error::Other("null tex3d resource".to_owned()))?;

    let stage = create_committed_buffer(
        device,
        D3D12_HEAP_TYPE_UPLOAD,
        stage_size.max(256),
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { stage.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("tex3d stage Map", e))?;
    let base_ptr = ptr.cast::<u8>();
    let su = s as usize;
    for z in 0..su {
        for y in 0..su {
            let src_off = (z * su + y) * su;
            let src_end = (src_off + su).min(data.len());
            if src_off < src_end {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        data[src_off..src_end].as_ptr(),
                        base_ptr.add((z * su + y) * pitch),
                        src_end - src_off,
                    );
                }
            }
        }
    }
    unsafe { stage.Unmap(0, None) };

    let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(tex.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: 0,
        },
    };
    let src_loc = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(stage.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: DXGI_FORMAT_R8_UNORM,
                    Width: s,
                    Height: s,
                    Depth: s,
                    RowPitch: pitch as u32,
                },
            },
        },
    };
    unsafe {
        cmd.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
        let mut d = dst_loc;
        let mut s_loc = src_loc;
        let _ = std::mem::ManuallyDrop::take(&mut d.pResource);
        let _ = std::mem::ManuallyDrop::take(&mut s_loc.pResource);
    }
    record_barriers(
        cmd,
        &mut [transition_barrier(
            &tex,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )],
    );

    let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R8_UNORM,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE3D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture3D: D3D12_TEX3D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                ResourceMinLODClamp: 0.0,
            },
        },
    };
    unsafe { device.CreateShaderResourceView(&tex, Some(&srv_desc), srv_cpu) };
    Ok((tex, stage))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_to_f16_bits_encodes_common_values_and_clamps_non_finite() {
        assert_eq!(f32_to_f16_bits(0.0), 0x0000);
        assert_eq!(f32_to_f16_bits(1.0), 0x3C00);
        assert_eq!(f32_to_f16_bits(2.0), 0x4000);
        assert_eq!(f32_to_f16_bits(-1.0), 0xBC00);
        assert_eq!(f32_to_f16_bits(0.5), 0x3800);
        assert_eq!(f32_to_f16_bits(f32::NAN), 0);
        assert_eq!(f32_to_f16_bits(f32::INFINITY), 0x7BFF);
    }
}
