use windows::Win32::Graphics::Direct3D12::*;

use crate::device::com_err;
use crate::Dx12Error;

/// Managed DX12 descriptor heap wrapper with CPU/GPU handle arithmetic.
pub struct DescriptorHeap {
    pub heap: ID3D12DescriptorHeap,
    pub cpu_start: D3D12_CPU_DESCRIPTOR_HANDLE,
    pub gpu_start: Option<D3D12_GPU_DESCRIPTOR_HANDLE>,
    pub inc_size: usize,
    pub capacity: u32,
}

impl DescriptorHeap {
    pub fn new(
        device: &ID3D12Device,
        ty: D3D12_DESCRIPTOR_HEAP_TYPE,
        capacity: u32,
        shader_visible: bool,
    ) -> Result<Self, Dx12Error> {
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: ty,
            NumDescriptors: capacity,
            Flags: if shader_visible {
                D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE
            } else {
                D3D12_DESCRIPTOR_HEAP_FLAG_NONE
            },
            NodeMask: 0,
        };
        let heap: ID3D12DescriptorHeap = unsafe { device.CreateDescriptorHeap(&desc) }
            .map_err(|e| com_err("CreateDescriptorHeap", e))?;
        let cpu_start = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
        let gpu_start = if shader_visible {
            Some(unsafe { heap.GetGPUDescriptorHandleForHeapStart() })
        } else {
            None
        };
        let inc_size = unsafe { device.GetDescriptorHandleIncrementSize(ty) } as usize;
        Ok(Self {
            heap,
            cpu_start,
            gpu_start,
            inc_size,
            capacity,
        })
    }

    #[must_use]
    pub fn cpu_handle(&self, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        debug_assert!(slot < self.capacity);
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.cpu_start.ptr + (slot as usize) * self.inc_size,
        }
    }

    #[must_use]
    pub fn gpu_handle(&self, slot: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let start = self.gpu_start.expect("heap is not shader-visible");
        debug_assert!(slot < self.capacity);
        D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: start.ptr + (slot as u64) * (self.inc_size as u64),
        }
    }
}
