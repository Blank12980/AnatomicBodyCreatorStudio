use std::time::Instant;

use bytemuck::{bytes_of, cast_slice};
use studio_math::{
    GpuCameraUniform, GpuMuscleInput, GpuMuscleOutput, GpuSkinParams, GpuSkinVertexIn,
    GpuSkinVertexOut, GpuVertex, GpuXpbdCollider, GpuXpbdParams, GpuXpbdParticle,
};
use studio_rhi::AdapterInfoSummary;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::descriptor::DescriptorHeap;
use crate::device::{com_err, record_barriers, transition_barrier, Dx12Device};
use crate::resources::{
    align_up_256, create_committed_buffer, create_texture_2d, read_staging_vec, upload_buffer_sync,
};
use crate::shader::compile_hlsl;
use crate::Dx12Error;

const PROBE_ELEMENT_COUNT: usize = 256;

#[derive(Clone, Debug)]
pub struct HeadlessComputeProbe {
    pub adapter: AdapterInfoSummary,
    pub verified_elements: usize,
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug)]
pub struct ShaderValidationSummary {
    pub validated_shaders: usize,
    pub invalid_rejected_cleanly: bool,
    pub adapter: AdapterInfoSummary,
}

fn serialize_root_sig(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER],
) -> Result<ID3D12RootSignature, Dx12Error> {
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: 0,
        pStaticSamplers: std::ptr::null(),
        Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
    };
    let mut sig_blob = None;
    let mut err_blob = None;
    unsafe {
        D3D12SerializeRootSignature(
            &desc,
            D3D_ROOT_SIGNATURE_VERSION_1,
            &mut sig_blob,
            Some(&mut err_blob),
        )
    }
    .map_err(|e| com_err("D3D12SerializeRootSignature", e))?;
    let blob = sig_blob.ok_or_else(|| Dx12Error::Other("null root sig blob".to_owned()))?;
    let slice = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
    };
    unsafe { device.CreateRootSignature(0, slice) }.map_err(|e| com_err("CreateRootSignature", e))
}

fn root_srv_table_param(range: &D3D12_DESCRIPTOR_RANGE) -> D3D12_ROOT_PARAMETER {
    D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                NumDescriptorRanges: 1,
                pDescriptorRanges: range,
            },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }
}

fn buf_srv_range(register: u32) -> D3D12_DESCRIPTOR_RANGE {
    D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: register,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    }
}

fn buf_uav_range(register: u32) -> D3D12_DESCRIPTOR_RANGE {
    D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        NumDescriptors: 1,
        BaseShaderRegister: register,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    }
}

fn create_structured_srv<T>(
    device: &ID3D12Device,
    res: &ID3D12Resource,
    num_elements: u32,
    cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_SRV {
                FirstElement: 0,
                NumElements: num_elements,
                StructureByteStride: std::mem::size_of::<T>() as u32,
                Flags: D3D12_BUFFER_SRV_FLAG_NONE,
            },
        },
    };
    unsafe { device.CreateShaderResourceView(res, Some(&desc), cpu_handle) };
}

fn create_structured_uav<T>(
    device: &ID3D12Device,
    res: &ID3D12Resource,
    num_elements: u32,
    cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE,
) {
    let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_UNKNOWN,
        ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_UAV {
                FirstElement: 0,
                NumElements: num_elements,
                StructureByteStride: std::mem::size_of::<T>() as u32,
                CounterOffsetInBytes: 0,
                Flags: D3D12_BUFFER_UAV_FLAG_NONE,
            },
        },
    };
    unsafe { device.CreateUnorderedAccessView(res, None, Some(&desc), cpu_handle) };
}

fn root_cbv_param(register: u32) -> D3D12_ROOT_PARAMETER {
    D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR {
                ShaderRegister: register,
                RegisterSpace: 0,
            },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }
}

fn create_compute_pso(
    device: &ID3D12Device,
    root_sig: &ID3D12RootSignature,
    hlsl: &str,
    label: &str,
) -> Result<ID3D12PipelineState, Dx12Error> {
    let cs = compile_hlsl(hlsl, "main", "cs_5_1", label)?;
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::ManuallyDrop::new(Some(root_sig.clone())),
        CS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: cs.as_ptr().cast(),
            BytecodeLength: cs.len(),
        },
        NodeMask: 0,
        CachedPSO: D3D12_CACHED_PIPELINE_STATE::default(),
        Flags: D3D12_PIPELINE_STATE_FLAG_NONE,
    };
    let pso: ID3D12PipelineState = unsafe { device.CreateComputePipelineState(&desc) }
        .map_err(|e| com_err("CreateComputePipelineState", e))?;
    unsafe {
        let mut d = desc;
        let _ = std::mem::ManuallyDrop::take(&mut d.pRootSignature);
    }
    Ok(pso)
}

/// Runs a headless native DX12 `cs_5_1` compute round-trip (`out[i] = in[i] * 2 + i`).
pub fn probe_headless_compute(hlsl_source: &str) -> Result<HeadlessComputeProbe, Dx12Error> {
    let start = Instant::now();
    let mut dev = Dx12Device::new()?;
    let input_values: Vec<u32> = (0..PROBE_ELEMENT_COUNT as u32).map(|i| i * 3 + 7).collect();
    let byte_size = (PROBE_ELEMENT_COUNT * std::mem::size_of::<u32>()) as u64;

    let in_buf = upload_buffer_sync(
        &mut dev,
        &input_values,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    )?;
    let out_buf = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_DEFAULT,
        byte_size,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    let stage = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_READBACK,
        byte_size,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )?;

    let heap = DescriptorHeap::new(&dev.device, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 2, true)?;
    create_structured_srv::<u32>(
        &dev.device,
        &in_buf,
        PROBE_ELEMENT_COUNT as u32,
        heap.cpu_handle(0),
    );
    create_structured_uav::<u32>(
        &dev.device,
        &out_buf,
        PROBE_ELEMENT_COUNT as u32,
        heap.cpu_handle(1),
    );

    let srv_r = buf_srv_range(0);
    let uav_r = buf_uav_range(0);
    let rs = serialize_root_sig(
        &dev.device,
        &[root_srv_table_param(&srv_r), root_srv_table_param(&uav_r)],
    )?;
    let pso = create_compute_pso(&dev.device, &rs, hlsl_source, "probe_compute.hlsl")?;

    dev.execute_one_shot(|cmd| {
        let heaps = [Some(heap.heap.clone())];
        unsafe {
            cmd.SetDescriptorHeaps(&heaps);
            cmd.SetComputeRootSignature(&rs);
            cmd.SetPipelineState(&pso);
            cmd.SetComputeRootDescriptorTable(0, heap.gpu_handle(0));
            cmd.SetComputeRootDescriptorTable(1, heap.gpu_handle(1));
            cmd.Dispatch((PROBE_ELEMENT_COUNT as u32).div_ceil(64), 1, 1);
        }
        record_barriers(
            cmd,
            &mut [transition_barrier(
                &out_buf,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )],
        );
        unsafe { cmd.CopyBufferRegion(&stage, 0, &out_buf, 0, byte_size) };
        Ok(())
    })?;

    let out_u32: Vec<u32> = read_staging_vec(&stage, PROBE_ELEMENT_COUNT)?;
    for (i, &actual) in out_u32.iter().enumerate() {
        let expected = input_values[i] * 2 + i as u32;
        if actual != expected {
            return Err(Dx12Error::ComputeMismatch {
                index: i,
                expected,
                actual,
            });
        }
    }
    Ok(HeadlessComputeProbe {
        adapter: dev.adapter_info.clone(),
        verified_elements: PROBE_ELEMENT_COUNT,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Runs native DX12 `muscle_compute.hlsl` + `xpbd_compute.hlsl` and reads back results for parity check.
pub fn run_muscle_and_xpbd_compute(
    muscle_hlsl: &str,
    xpbd_hlsl: &str,
    muscle_inputs: &[GpuMuscleInput],
    xpbd_params: &GpuXpbdParams,
    colliders: &[GpuXpbdCollider],
    particles: &[GpuXpbdParticle],
) -> Result<
    (
        Vec<GpuMuscleOutput>,
        Vec<GpuXpbdParticle>,
        AdapterInfoSummary,
    ),
    Dx12Error,
> {
    let mut dev = Dx12Device::new()?;

    // 1. Muscle Compute
    let m_count = muscle_inputs.len().max(1);
    let m_fallback = [GpuMuscleInput::default()];
    let m_slice = if muscle_inputs.is_empty() {
        &m_fallback[..]
    } else {
        muscle_inputs
    };
    let m_out_bytes = (m_count * std::mem::size_of::<GpuMuscleOutput>()) as u64;
    let m_in_buf = upload_buffer_sync(
        &mut dev,
        m_slice,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    )?;
    let m_out_buf = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_DEFAULT,
        m_out_bytes,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    let m_stage = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_READBACK,
        m_out_bytes,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )?;
    // 2. XPBD Compute
    let p_count = particles.len().max(1);
    let p_fallback = [GpuXpbdParticle::default()];
    let p_slice = if particles.is_empty() {
        &p_fallback[..]
    } else {
        particles
    };
    let c_fallback = [GpuXpbdCollider::default()];
    let c_slice = if colliders.is_empty() {
        &c_fallback[..]
    } else {
        colliders
    };
    let p_bytes = (p_count * std::mem::size_of::<GpuXpbdParticle>()) as u64;
    let x_col_buf = upload_buffer_sync(
        &mut dev,
        c_slice,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    )?;
    let x_part_buf = upload_buffer_sync(
        &mut dev,
        p_slice,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
    )?;
    let x_stage = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_READBACK,
        p_bytes,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )?;
    let cb_size = align_up_256(std::mem::size_of::<GpuXpbdParams>()) as u64;
    let x_cb_buf = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_UPLOAD,
        cb_size,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { x_cb_buf.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("xpbd cb Map", e))?;
    unsafe {
        std::ptr::write_bytes(ptr.cast::<u8>(), 0, cb_size as usize);
        std::ptr::copy_nonoverlapping(
            bytes_of(xpbd_params).as_ptr(),
            ptr.cast::<u8>(),
            std::mem::size_of::<GpuXpbdParams>(),
        );
        x_cb_buf.Unmap(0, None);
    }

    let heap = DescriptorHeap::new(&dev.device, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 4, true)?;
    create_structured_srv::<GpuMuscleInput>(
        &dev.device,
        &m_in_buf,
        m_count as u32,
        heap.cpu_handle(0),
    );
    create_structured_uav::<GpuMuscleOutput>(
        &dev.device,
        &m_out_buf,
        m_count as u32,
        heap.cpu_handle(1),
    );
    create_structured_srv::<GpuXpbdCollider>(
        &dev.device,
        &x_col_buf,
        c_slice.len() as u32,
        heap.cpu_handle(2),
    );
    create_structured_uav::<GpuXpbdParticle>(
        &dev.device,
        &x_part_buf,
        p_count as u32,
        heap.cpu_handle(3),
    );

    let m_srv_r = buf_srv_range(0);
    let m_uav_r = buf_uav_range(0);
    let m_rs = serialize_root_sig(
        &dev.device,
        &[
            root_srv_table_param(&m_srv_r),
            root_srv_table_param(&m_uav_r),
        ],
    )?;
    let m_pso = create_compute_pso(&dev.device, &m_rs, muscle_hlsl, "muscle_compute.hlsl")?;

    let x_srv_r = buf_srv_range(0);
    let x_uav_r = buf_uav_range(0);
    let x_rs = serialize_root_sig(
        &dev.device,
        &[
            root_cbv_param(0),
            root_srv_table_param(&x_srv_r),
            root_srv_table_param(&x_uav_r),
        ],
    )?;
    let x_pso = create_compute_pso(&dev.device, &x_rs, xpbd_hlsl, "xpbd_compute.hlsl")?;

    let x_cb_va = unsafe { x_cb_buf.GetGPUVirtualAddress() };

    dev.execute_one_shot(|cmd| {
        let heaps = [Some(heap.heap.clone())];
        unsafe {
            cmd.SetDescriptorHeaps(&heaps);
            cmd.SetComputeRootSignature(&m_rs);
            cmd.SetPipelineState(&m_pso);
            cmd.SetComputeRootDescriptorTable(0, heap.gpu_handle(0));
            cmd.SetComputeRootDescriptorTable(1, heap.gpu_handle(1));
            cmd.Dispatch((m_count as u32).div_ceil(32), 1, 1);

            cmd.SetComputeRootSignature(&x_rs);
            cmd.SetPipelineState(&x_pso);
            cmd.SetComputeRootConstantBufferView(0, x_cb_va);
            cmd.SetComputeRootDescriptorTable(1, heap.gpu_handle(2));
            cmd.SetComputeRootDescriptorTable(2, heap.gpu_handle(3));
            cmd.Dispatch((p_count as u32).div_ceil(64), 1, 1);
        }
        record_barriers(
            cmd,
            &mut [
                transition_barrier(
                    &m_out_buf,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                ),
                transition_barrier(
                    &x_part_buf,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                ),
            ],
        );
        unsafe {
            cmd.CopyBufferRegion(&m_stage, 0, &m_out_buf, 0, m_out_bytes);
            cmd.CopyBufferRegion(&x_stage, 0, &x_part_buf, 0, p_bytes);
        }
        Ok(())
    })?;

    let m_out = if muscle_inputs.is_empty() {
        Vec::new()
    } else {
        read_staging_vec(&m_stage, muscle_inputs.len())?
    };
    let p_out = if particles.is_empty() {
        Vec::new()
    } else {
        read_staging_vec(&x_stage, particles.len())?
    };
    Ok((m_out, p_out, dev.adapter_info.clone()))
}

/// Runs native DX12 `skin_fascia_compute.hlsl` and reads back results for CPU/GPU parity check.
pub fn run_skin_fascia_compute(
    hlsl: &str,
    params: &GpuSkinParams,
    inputs: &[GpuSkinVertexIn],
) -> Result<(Vec<GpuSkinVertexOut>, AdapterInfoSummary), Dx12Error> {
    let mut dev = Dx12Device::new()?;
    let count = inputs.len().max(1);
    let out_bytes = (count * std::mem::size_of::<GpuSkinVertexOut>()) as u64;
    let in_buf = upload_buffer_sync(
        &mut dev,
        inputs,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    )?;
    let out_buf = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_DEFAULT,
        out_bytes,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        D3D12_RESOURCE_STATE_COMMON,
    )?;
    let stage = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_READBACK,
        out_bytes,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )?;
    let cb_size = align_up_256(std::mem::size_of::<GpuSkinParams>()) as u64;
    let cb_buf = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_UPLOAD,
        cb_size,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { cb_buf.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("skin cb Map", e))?;
    unsafe {
        std::ptr::write_bytes(ptr.cast::<u8>(), 0, cb_size as usize);
        std::ptr::copy_nonoverlapping(
            bytes_of(params).as_ptr(),
            ptr.cast::<u8>(),
            std::mem::size_of::<GpuSkinParams>(),
        );
        cb_buf.Unmap(0, None);
    }

    let heap = DescriptorHeap::new(&dev.device, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 2, true)?;
    create_structured_srv::<GpuSkinVertexIn>(
        &dev.device,
        &in_buf,
        count as u32,
        heap.cpu_handle(0),
    );
    create_structured_uav::<GpuSkinVertexOut>(
        &dev.device,
        &out_buf,
        count as u32,
        heap.cpu_handle(1),
    );

    let s_srv_r = buf_srv_range(0);
    let s_uav_r = buf_uav_range(0);
    let rs = serialize_root_sig(
        &dev.device,
        &[
            root_cbv_param(0),
            root_srv_table_param(&s_srv_r),
            root_srv_table_param(&s_uav_r),
        ],
    )?;
    let pso = create_compute_pso(&dev.device, &rs, hlsl, "skin_fascia_compute.hlsl")?;

    let cb_va = unsafe { cb_buf.GetGPUVirtualAddress() };
    dev.execute_one_shot(|cmd| {
        let heaps = [Some(heap.heap.clone())];
        unsafe {
            cmd.SetDescriptorHeaps(&heaps);
            cmd.SetComputeRootSignature(&rs);
            cmd.SetPipelineState(&pso);
            cmd.SetComputeRootConstantBufferView(0, cb_va);
            cmd.SetComputeRootDescriptorTable(1, heap.gpu_handle(0));
            cmd.SetComputeRootDescriptorTable(2, heap.gpu_handle(1));
            cmd.Dispatch((count as u32).div_ceil(64), 1, 1);
        }
        record_barriers(
            cmd,
            &mut [transition_barrier(
                &out_buf,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )],
        );
        unsafe { cmd.CopyBufferRegion(&stage, 0, &out_buf, 0, out_bytes) };
        Ok(())
    })?;
    let out = read_staging_vec(&stage, inputs.len())?;
    Ok((out, dev.adapter_info.clone()))
}

/// Validates every HLSL SM 5.1 shader via `D3DCompile` + confirms broken HLSL fails cleanly (`M5-A1`/`M5-A3`).
pub fn validate_all_hlsl_shaders(
    shaders: &[(&str, &str, &str, &str)], // (label, src, entry, target)
) -> Result<ShaderValidationSummary, Dx12Error> {
    let dev = Dx12Device::new()?;
    for &(label, src, entry, target) in shaders {
        let _ = compile_hlsl(src, entry, target, label)?;
    }
    let invalid_rejected =
        compile_hlsl("cbuffer X { float broken( ;", "main", "ps_5_1", "broken").is_err();
    Ok(ShaderValidationSummary {
        validated_shaders: shaders.len(),
        invalid_rejected_cleanly: invalid_rejected,
        adapter: dev.adapter_info.clone(),
    })
}

/// Runs headless native DX12 `R32_UINT` GPU picking on `(qx, qy)` (`M5-A2`).
pub fn run_headless_gpu_picking(
    pick_hlsl: &str,
    vertices: &[GpuVertex],
    indices: &[u32],
    camera: &GpuCameraUniform,
    width: u32,
    height: u32,
    query_xy: [u32; 2],
) -> Result<(u32, AdapterInfoSummary), Dx12Error> {
    let mut dev = Dx12Device::new()?;
    let vs = compile_hlsl(pick_hlsl, "vs_main", "vs_5_1", "picking_vs")?;
    let ps = compile_hlsl(pick_hlsl, "ps_main", "ps_5_1", "picking_ps")?;
    let rs = serialize_root_sig(&dev.device, &[root_cbv_param(0)])?;

    let input_elems = [
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::s!("POSITION"),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::s!("NORMAL"),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 16,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::s!("TEXCOORD"),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 32,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::s!("COLOR"),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 48,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
    ];

    let mut blend = D3D12_BLEND_DESC::default();
    blend.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
    let rast = D3D12_RASTERIZER_DESC {
        FillMode: D3D12_FILL_MODE_SOLID,
        CullMode: D3D12_CULL_MODE_NONE,
        DepthClipEnable: true.into(),
        ..Default::default()
    };
    let depth_st = D3D12_DEPTH_STENCIL_DESC {
        DepthEnable: true.into(),
        DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
        DepthFunc: D3D12_COMPARISON_FUNC_LESS_EQUAL,
        ..Default::default()
    };
    let mut pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::ManuallyDrop::new(Some(rs.clone())),
        VS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: vs.as_ptr().cast(),
            BytecodeLength: vs.len(),
        },
        PS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: ps.as_ptr().cast(),
            BytecodeLength: ps.len(),
        },
        BlendState: blend,
        SampleMask: u32::MAX,
        RasterizerState: rast,
        DepthStencilState: depth_st,
        InputLayout: D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: input_elems.as_ptr(),
            NumElements: input_elems.len() as u32,
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: 1,
        DSVFormat: DXGI_FORMAT_D32_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    pso_desc.RTVFormats[0] = DXGI_FORMAT_R32_UINT;
    let pso: ID3D12PipelineState = unsafe { dev.device.CreateGraphicsPipelineState(&pso_desc) }
        .map_err(|e| com_err("CreateGraphicsPipelineState(pick)", e))?;
    unsafe {
        let _ = std::mem::ManuallyDrop::take(&mut pso_desc.pRootSignature);
    }

    let rtv_heap = DescriptorHeap::new(&dev.device, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1, false)?;
    let dsv_heap = DescriptorHeap::new(&dev.device, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 1, false)?;
    let rt_clear = D3D12_CLEAR_VALUE {
        Format: DXGI_FORMAT_R32_UINT,
        Anonymous: D3D12_CLEAR_VALUE_0 { Color: [0.0; 4] },
    };
    let ds_clear = D3D12_CLEAR_VALUE {
        Format: DXGI_FORMAT_D32_FLOAT,
        Anonymous: D3D12_CLEAR_VALUE_0 {
            DepthStencil: D3D12_DEPTH_STENCIL_VALUE {
                Depth: 1.0,
                Stencil: 0,
            },
        },
    };
    let rt_tex = create_texture_2d(
        &dev.device,
        width,
        height,
        DXGI_FORMAT_R32_UINT,
        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
        Some(&rt_clear),
    )?;
    let ds_tex = create_texture_2d(
        &dev.device,
        width,
        height,
        DXGI_FORMAT_D32_FLOAT,
        D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
        D3D12_RESOURCE_STATE_DEPTH_WRITE,
        Some(&ds_clear),
    )?;
    let rtv = rtv_heap.cpu_handle(0);
    let dsv = dsv_heap.cpu_handle(0);
    unsafe {
        dev.device.CreateRenderTargetView(&rt_tex, None, rtv);
        dev.device.CreateDepthStencilView(&ds_tex, None, dsv);
    }

    let vbuf = upload_buffer_sync(
        &mut dev,
        vertices,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER,
    )?;
    let ibuf = upload_buffer_sync(
        &mut dev,
        indices,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_INDEX_BUFFER,
    )?;
    let cb_size = align_up_256(std::mem::size_of::<GpuCameraUniform>()) as u64;
    let cb_buf = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_UPLOAD,
        cb_size,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { cb_buf.Map(0, None, Some(&mut ptr)) }.map_err(|e| com_err("pick cb Map", e))?;
    unsafe {
        std::ptr::write_bytes(ptr.cast::<u8>(), 0, cb_size as usize);
        std::ptr::copy_nonoverlapping(
            bytes_of(camera).as_ptr(),
            ptr.cast::<u8>(),
            std::mem::size_of::<GpuCameraUniform>(),
        );
        cb_buf.Unmap(0, None);
    }
    let stage = create_committed_buffer(
        &dev.device,
        D3D12_HEAP_TYPE_READBACK,
        256,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )?;

    let vbv = D3D12_VERTEX_BUFFER_VIEW {
        BufferLocation: unsafe { vbuf.GetGPUVirtualAddress() },
        SizeInBytes: std::mem::size_of_val(vertices) as u32,
        StrideInBytes: std::mem::size_of::<GpuVertex>() as u32,
    };
    let ibv = D3D12_INDEX_BUFFER_VIEW {
        BufferLocation: unsafe { ibuf.GetGPUVirtualAddress() },
        SizeInBytes: std::mem::size_of_val(indices) as u32,
        Format: DXGI_FORMAT_R32_UINT,
    };
    let cb_va = unsafe { cb_buf.GetGPUVirtualAddress() };
    let vp = D3D12_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: width as f32,
        Height: height as f32,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    };
    let sc = windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    let qx = query_xy[0].min(width.saturating_sub(1));
    let qy = query_xy[1].min(height.saturating_sub(1));

    dev.execute_one_shot(|cmd| {
        unsafe {
            cmd.RSSetViewports(&[vp]);
            cmd.RSSetScissorRects(&[sc]);
            cmd.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            cmd.ClearRenderTargetView(rtv, &[0.0; 4], None);
            cmd.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, None);
            cmd.SetGraphicsRootSignature(&rs);
            cmd.SetPipelineState(&pso);
            cmd.SetGraphicsRootConstantBufferView(0, cb_va);
            cmd.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            cmd.IASetVertexBuffers(0, Some(&[vbv]));
            cmd.IASetIndexBuffer(Some(&ibv));
            cmd.DrawIndexedInstanced(indices.len() as u32, 1, 0, 0, 0);
        }
        record_barriers(
            cmd,
            &mut [transition_barrier(
                &rt_tex,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )],
        );
        let src_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(rt_tex.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(stage.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R32_UINT,
                        Width: 1,
                        Height: 1,
                        Depth: 1,
                        RowPitch: 256,
                    },
                },
            },
        };
        let bx = D3D12_BOX {
            left: qx,
            top: qy,
            front: 0,
            right: qx + 1,
            bottom: qy + 1,
            back: 1,
        };
        unsafe {
            cmd.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, Some(&bx));
            let mut s = src_loc;
            let mut d = dst_loc;
            let _ = std::mem::ManuallyDrop::take(&mut s.pResource);
            let _ = std::mem::ManuallyDrop::take(&mut d.pResource);
        }
        Ok(())
    })?;

    let vals: Vec<u32> = read_staging_vec(&stage, 1)?;
    let _ = cast_slice::<u32, u8>(&vals);
    Ok((vals[0], dev.adapter_info.clone()))
}
