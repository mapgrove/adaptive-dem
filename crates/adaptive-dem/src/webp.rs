//! Lossless WebP encode/decode through libwebp.

use libwebp_sys as ffi;
use std::ffi::c_void;

/// Encodes RGB pixels as lossless WebP. `effort` is libwebp's lossless preset, 0 (fast) to 9 (smallest).
pub fn encode_lossless_rgb(rgb: &[u8], width: u32, height: u32, effort: u8) -> Result<Vec<u8>, String> {
    assert_eq!(rgb.len(), width as usize * height as usize * 3);
    unsafe {
        let mut config = ffi::WebPConfig::new().map_err(|_| "WebPConfigInit failed")?;
        if ffi::WebPConfigLosslessPreset(&mut config, effort.min(9) as i32) == 0 {
            return Err("WebPConfigLosslessPreset failed".into());
        }
        config.exact = 1;
        let mut pic = ffi::WebPPicture::new().map_err(|_| "WebPPictureInit failed")?;
        pic.use_argb = 1;
        pic.width = width as i32;
        pic.height = height as i32;
        if ffi::WebPPictureImportRGB(&mut pic, rgb.as_ptr(), (width * 3) as i32) == 0 {
            ffi::WebPPictureFree(&mut pic);
            return Err("WebPPictureImportRGB failed".into());
        }
        let mut writer = std::mem::zeroed::<ffi::WebPMemoryWriter>();
        ffi::WebPMemoryWriterInit(&mut writer);
        pic.writer = Some(ffi::WebPMemoryWrite);
        pic.custom_ptr = &mut writer as *mut _ as *mut c_void;
        let ok = ffi::WebPEncode(&config, &mut pic);
        let code = pic.error_code;
        ffi::WebPPictureFree(&mut pic);
        let out = if writer.size > 0 { std::slice::from_raw_parts(writer.mem, writer.size).to_vec() } else { Vec::new() };
        ffi::WebPMemoryWriterClear(&mut writer);
        if ok == 0 {
            return Err(format!("WebPEncode failed ({code:?})"));
        }
        Ok(out)
    }
}

/// Decodes a WebP file to RGB pixels: `(rgb, width, height)`.
pub fn decode_rgb(data: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    unsafe {
        let (mut w, mut h) = (0i32, 0i32);
        let ptr = ffi::WebPDecodeRGB(data.as_ptr(), data.len(), &mut w, &mut h);
        if ptr.is_null() {
            return Err("not a decodable WebP file".into());
        }
        let out = std::slice::from_raw_parts(ptr, (w * h * 3) as usize).to_vec();
        ffi::WebPFree(ptr as *mut c_void);
        Ok((out, w as u32, h as u32))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip_is_exact() {
        let (w, h) = (37u32, 19u32);
        let rgb: Vec<u8> = (0..w * h * 3).map(|i| (i * 7919 % 251) as u8).collect();
        let webp = super::encode_lossless_rgb(&rgb, w, h, 4).unwrap();
        let (back, bw, bh) = super::decode_rgb(&webp).unwrap();
        assert_eq!((bw, bh), (w, h));
        assert_eq!(back, rgb);
    }
}
