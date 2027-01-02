use std::fs;
use std::path::Path;

use crate::IoError;

const MAX_IMAGE_DIM: u32 = 8192;

/// Validated RGBA8 image decoded from PNG/JPEG/WebP for 2D drafting references or viewport backdrops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

/// Decodes PNG/JPEG/WebP bytes safely, rejecting empty, oversized, or corrupt images.
pub fn decode_image_bytes(bytes: &[u8]) -> Result<DecodedImage, IoError> {
    if bytes.is_empty() {
        return Err(IoError::ImageDecode("empty image buffer".to_owned()));
    }
    let dyn_img = image::load_from_memory(bytes)
        .map_err(|e| IoError::ImageDecode(format!("failed to decode image: {e}")))?;
    let w = dyn_img.width();
    let h = dyn_img.height();
    if w == 0 || h == 0 || w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        return Err(IoError::ImageDecode(format!(
            "unsupported image dimensions {w}x{h} (allowed 1..={MAX_IMAGE_DIM})"
        )));
    }
    let rgba = dyn_img.to_rgba8();
    Ok(DecodedImage {
        width: w,
        height: h,
        rgba8: rgba.into_raw(),
    })
}

/// Loads and validates a PNG/JPEG/WebP image file from disk.
pub fn load_image_rgba8(path: &Path) -> Result<DecodedImage, IoError> {
    let bytes = fs::read(path).map_err(|source| IoError::Fs {
        path: path.to_path_buf(),
        source,
    })?;
    decode_image_bytes(&bytes)
}

/// Computes aspect-preserving draw rectangle `(width, height)` inside a target box.
#[must_use]
pub fn compute_aspect_fit(img_w: u32, img_h: u32, box_w: f32, box_h: f32) -> (f32, f32) {
    if img_w == 0 || img_h == 0 || box_w <= 0.0 || box_h <= 0.0 {
        return (0.0, 0.0);
    }
    let img_ar = img_w as f32 / img_h as f32;
    let box_ar = box_w / box_h;
    if img_ar > box_ar {
        (box_w, box_w / img_ar)
    } else {
        (box_h * img_ar, box_h)
    }
}
