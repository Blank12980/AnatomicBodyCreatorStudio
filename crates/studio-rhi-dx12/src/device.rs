use std::mem::ManuallyDrop;

use studio_rhi::{AdapterInfoSummary, BackendKind};
use tracing::info;
use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};

use crate::Dx12Error;

pub const FRAME_COUNT: usize = 2;

pub fn com_err(ctx: &'static str, source: windows::core::Error) -> Dx12Error {
    Dx12Error::Com { ctx, source }
}

pub fn transition_barrier(
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: ManuallyDrop::new(Some(resource.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

pub fn uav_barrier(resource: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                pResource: ManuallyDrop::new(Some(resource.clone())),
            }),
        },
    }
}

pub fn record_barriers(cmd: &ID3D12GraphicsCommandList, barriers: &mut [D3D12_RESOURCE_BARRIER]) {
    unsafe {
        cmd.ResourceBarrier(barriers);
        // Release the cloned COM pointers held inside each ManuallyDrop transition/uav barrier.
        for b in barriers {
            match b.Type {
                D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => {
                    let tr = &mut *b.Anonymous.Transition;
                    let _ = ManuallyDrop::take(&mut tr.pResource);
                }
                D3D12_RESOURCE_BARRIER_TYPE_UAV => {
                    let u = &mut *b.Anonymous.UAV;
                    let _ = ManuallyDrop::take(&mut u.pResource);
                }
                _ => {}
            }
        }
    }
}

/// Prints any accumulated DX12 Debug Layer `ID3D12InfoQueue` messages to stderr.
pub fn dump_debug_messages(device: &ID3D12Device) {
    if std::env::var("STUDIO_DX12_DEBUG").ok().as_deref() != Some("1") {
        return;
    }
    let Ok(queue) = device.cast::<ID3D12InfoQueue>() else {
        return;
    };
    let count = unsafe { queue.GetNumStoredMessages() };
    for i in 0..count {
        let mut len = 0usize;
        if unsafe { queue.GetMessage(i, None, &mut len) }.is_ok() && len > 0 {
            let mut buf = vec![0u8; len];
            let ptr = buf.as_mut_ptr().cast::<D3D12_MESSAGE>();
            if unsafe { queue.GetMessage(i, Some(ptr), &mut len) }.is_ok() {
                let msg = unsafe { &*ptr };
                if !msg.pDescription.is_null() {
                    let bytes = unsafe {
                        std::slice::from_raw_parts(
                            msg.pDescription,
                            msg.DescriptionByteLength.saturating_sub(1),
                        )
                    };
                    eprintln!(
                        "[DX12 DEBUG {:?}] {}",
                        msg.Severity,
                        String::from_utf8_lossy(bytes)
                    );
                }
            }
        }
    }
    unsafe { queue.ClearStoredMessages() };
}

/// Core DX12 device + direct queue + fence wrapper.
pub struct Dx12Device {
    pub factory: IDXGIFactory6,
    pub device: ID3D12Device,
    pub queue: ID3D12CommandQueue,
    pub fence: ID3D12Fence,
    pub fence_event: HANDLE,
    pub next_fence_value: u64,
    pub adapter_info: AdapterInfoSummary,
}

impl Dx12Device {
    pub fn new() -> Result<Self, Dx12Error> {
        // Optional DX12 Debug Layer when STUDIO_DX12_DEBUG=1.
        let mut factory_flags = DXGI_CREATE_FACTORY_FLAGS(0);
        if std::env::var("STUDIO_DX12_DEBUG").ok().as_deref() == Some("1") {
            let mut debug: Option<ID3D12Debug> = None;
            if unsafe { D3D12GetDebugInterface(&mut debug) }.is_ok() {
                if let Some(d) = debug {
                    unsafe { d.EnableDebugLayer() };
                    factory_flags = DXGI_CREATE_FACTORY_DEBUG;
                    info!("DX12 debug layer enabled");
                }
            }
        }

        let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(factory_flags) }
            .map_err(|e| com_err("CreateDXGIFactory2", e))?;

        let (adapter, desc) = pick_hardware_adapter(&factory)?;
        let mut dev_opt: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut dev_opt) }
            .map_err(|e| com_err("D3D12CreateDevice", e))?;
        let device = dev_opt.ok_or(Dx12Error::NoAdapter)?;

        let q_desc = D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            Priority: D3D12_COMMAND_QUEUE_PRIORITY_NORMAL.0,
            Flags: D3D12_COMMAND_QUEUE_FLAG_NONE,
            NodeMask: 0,
        };
        let queue: ID3D12CommandQueue = unsafe { device.CreateCommandQueue(&q_desc) }
            .map_err(|e| com_err("CreateCommandQueue", e))?;

        let fence: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }
            .map_err(|e| com_err("CreateFence", e))?;
        let fence_event = unsafe { CreateEventW(None, false, false, None) }
            .map_err(|e| com_err("CreateEventW", e))?;

        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end]);
        let adapter_info = AdapterInfoSummary {
            name,
            backend: BackendKind::Dx12Native,
            driver: format!(
                "LUID {:08x}:{:08x}",
                desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart
            ),
            device_type: if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                "Software".to_owned()
            } else {
                "DiscreteGpu".to_owned()
            },
        };
        info!(adapter = %adapter_info.name, "Initialized native DirectX 12 device");

        Ok(Self {
            factory,
            device,
            queue,
            fence,
            fence_event,
            next_fence_value: 1,
            adapter_info,
        })
    }

    pub fn signal(&mut self) -> Result<u64, Dx12Error> {
        let val = self.next_fence_value;
        self.next_fence_value += 1;
        unsafe { self.queue.Signal(&self.fence, val) }.map_err(|e| com_err("Signal", e))?;
        Ok(val)
    }

    pub fn wait_for(&self, val: u64) -> Result<(), Dx12Error> {
        if val == 0 {
            return Ok(());
        }
        let completed = unsafe { self.fence.GetCompletedValue() };
        if completed < val {
            unsafe { self.fence.SetEventOnCompletion(val, self.fence_event) }
                .map_err(|e| com_err("SetEventOnCompletion", e))?;
            unsafe { WaitForSingleObject(self.fence_event, INFINITE) };
        }
        Ok(())
    }

    pub fn flush_gpu(&mut self) -> Result<(), Dx12Error> {
        let val = self.signal()?;
        self.wait_for(val)
    }

    pub fn execute_one_shot<F>(&mut self, record: F) -> Result<(), Dx12Error>
    where
        F: FnOnce(&ID3D12GraphicsCommandList) -> Result<(), Dx12Error>,
    {
        let alloc: ID3D12CommandAllocator = unsafe {
            self.device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
        }
        .map_err(|e| com_err("CreateCommandAllocator", e))?;
        let cmd: ID3D12GraphicsCommandList = unsafe {
            self.device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
        }
        .map_err(|e| com_err("CreateCommandList", e))?;
        record(&cmd)?;
        unsafe { cmd.Close() }.map_err(|e| com_err("CommandList::Close", e))?;
        let list: ID3D12CommandList = cmd
            .cast()
            .map_err(|e| com_err("cast ID3D12CommandList", e))?;
        unsafe { self.queue.ExecuteCommandLists(&[Some(list)]) };
        let res = self.flush_gpu();
        dump_debug_messages(&self.device);
        res
    }
}

impl Drop for Dx12Device {
    fn drop(&mut self) {
        let _ = self.flush_gpu();
        dump_debug_messages(&self.device);
        unsafe {
            let _ = CloseHandle(self.fence_event);
        }
    }
}

fn pick_hardware_adapter(
    factory: &IDXGIFactory6,
) -> Result<(IDXGIAdapter1, DXGI_ADAPTER_DESC1), Dx12Error> {
    let mut i = 0u32;
    loop {
        let adapter: IDXGIAdapter1 = match unsafe {
            factory.EnumAdapterByGpuPreference(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)
        } {
            Ok(a) => a,
            Err(_) => break,
        };
        i += 1;
        let desc = unsafe { adapter.GetDesc1() }.map_err(|e| com_err("GetDesc1", e))?;
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
            continue;
        }
        if unsafe {
            D3D12CreateDevice::<&IDXGIAdapter1, ID3D12Device>(
                &adapter,
                D3D_FEATURE_LEVEL_11_0,
                std::ptr::null_mut(),
            )
        }
        .is_ok()
        {
            return Ok((adapter, desc));
        }
    }
    // Fallback: allow software adapter (e.g., WARP) if no hardware adapter exists.
    let warp: IDXGIAdapter1 =
        unsafe { factory.EnumWarpAdapter() }.map_err(|_| Dx12Error::NoAdapter)?;
    let desc = unsafe { warp.GetDesc1() }.map_err(|e| com_err("GetDesc1 WARP", e))?;
    Ok((warp, desc))
}
