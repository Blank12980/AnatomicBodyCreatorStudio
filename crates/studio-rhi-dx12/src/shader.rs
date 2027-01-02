use windows::core::PCSTR;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;

use crate::Dx12Error;

/// Compiles HLSL source into DXBC bytecode (`vs_5_1`, `ps_5_1`, `cs_5_1`) via `d3dcompiler_47.dll`.
pub fn compile_hlsl(
    source: &str,
    entry_point: &str,
    target: &str,
    label: &str,
) -> Result<Vec<u8>, Dx12Error> {
    let mut entry_c = entry_point.as_bytes().to_vec();
    entry_c.push(0);
    let mut target_c = target.as_bytes().to_vec();
    target_c.push(0);
    let mut label_c = label.as_bytes().to_vec();
    label_c.push(0);

    let mut code: Option<ID3DBlob> = None;
    let mut err: Option<ID3DBlob> = None;
    let flags = (1 << 11) | (1 << 15); // D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3
    let hr = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR(label_c.as_ptr()),
            None,
            None,
            PCSTR(entry_c.as_ptr()),
            PCSTR(target_c.as_ptr()),
            flags,
            0,
            &mut code,
            Some(&mut err),
        )
    };
    if hr.is_err() {
        let msg = if let Some(blob) = err {
            let ptr = unsafe { blob.GetBufferPointer() } as *const u8;
            let len = unsafe { blob.GetBufferSize() };
            let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
            String::from_utf8_lossy(slice).trim().to_owned()
        } else {
            format!("HRESULT {:?}", hr)
        };
        return Err(Dx12Error::ShaderCompile {
            label: label.to_owned(),
            message: msg,
        });
    }
    let blob = code.ok_or_else(|| Dx12Error::ShaderCompile {
        label: label.to_owned(),
        message: "D3DCompile succeeded without bytecode".to_owned(),
    })?;
    let ptr = unsafe { blob.GetBufferPointer() } as *const u8;
    let len = unsafe { blob.GetBufferSize() };
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    Ok(slice.to_vec())
}
