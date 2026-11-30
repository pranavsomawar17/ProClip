//! Cross-platform image, Windows DIB conversion, and GIF animation utilities.
//! Pure-Rust implementation built on `image` so it compiles and tests cleanly
//! on all platforms without extra runtime dependencies.

use image::codecs::gif::GifDecoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, ColorType, DynamicImage, ImageEncoder, RgbaImage};
use std::io::Cursor;

const MAX_DIB_DIM: u32 = 16_384;
const MAX_GIF_FRAMES: usize = 120;

// Preview panel background (#2A2A37) used to flatten alpha cleanly for Win32 StretchDIBits.
const PREVIEW_BG_R: u32 = 42;
const PREVIEW_BG_G: u32 = 42;
const PREVIEW_BG_B: u32 = 55;

/// A single decoded top-down BGRA frame ready for Win32 `StretchDIBits`.
#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub delay_ms: u32,
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let b: [u8; 2] = buf.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let b: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

fn read_i32_le(buf: &[u8], off: usize) -> Option<i32> {
    let b: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(b))
}

fn extract_masked(val: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let shifted = (val & mask) >> shift;
    let max_val = mask >> shift;
    if max_val == 0 {
        return 0;
    }
    ((shifted as u64 * 255) / max_val as u64) as u8
}

/// Converts a Windows `CF_DIB` / `CF_DIBV5` buffer into PNG bytes.
pub fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let bi_size = read_u32_le(dib, 0)? as usize;
    if bi_size < 40 || dib.len() < bi_size {
        return None;
    }
    let raw_w = read_i32_le(dib, 4)?;
    let raw_h = read_i32_le(dib, 8)?;
    if raw_w <= 0 || raw_h == 0 {
        return None;
    }
    let width = raw_w as u32;
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs();
    if width > MAX_DIB_DIM || height > MAX_DIB_DIM {
        return None;
    }

    let bpp = read_u16_le(dib, 14)? as usize;
    let compression = read_u32_le(dib, 16)?;
    let clr_used = read_u32_le(dib, 32)? as usize;

    // BI_RGB = 0, BI_BITFIELDS = 3
    if compression != 0 && compression != 3 {
        return None;
    }

    let (r_mask, g_mask, b_mask, a_mask, extra_masks_bytes) = if compression == 3 {
        // BITMAPINFOHEADER (40 bytes) places 3 DWORD masks after the header.
        // V4/V5 headers (bi_size >= 52/56/108/124) store masks inside the header at offset 40.
        let r = read_u32_le(dib, 40)?;
        let g = read_u32_le(dib, 44)?;
        let b = read_u32_le(dib, 48)?;
        let a = if bi_size >= 56 {
            read_u32_le(dib, 52).unwrap_or(0)
        } else {
            0
        };
        let extra = if bi_size == 40 { 12 } else { 0 };
        (r, g, b, a, extra)
    } else {
        (0x00FF_0000u32, 0x0000_FF00u32, 0x0000_00FFu32, 0xFF00_0000u32, 0)
    };

    let palette_entries = if bpp <= 8 {
        if clr_used > 0 {
            clr_used.min(1 << bpp)
        } else {
            1 << bpp
        }
    } else {
        0
    };
    let palette_offset = bi_size + extra_masks_bytes;
    let pixel_offset = palette_offset + palette_entries * 4;
    if pixel_offset > dib.len() {
        return None;
    }

    let row_stride = ((width as usize * bpp + 31) / 32) * 4;
    let needed = pixel_offset.checked_add(row_stride.checked_mul(height as usize)?)?;
    if dib.len() < needed {
        return None;
    }

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    let mut saw_nonzero_alpha = false;

    for y in 0..height as usize {
        let src_row = if top_down {
            y
        } else {
            (height as usize) - 1 - y
        };
        let row_start = pixel_offset + src_row * row_stride;
        let row = &dib[row_start..row_start + row_stride];
        let dst_row_start = y * (width as usize) * 4;

        match bpp {
            32 => {
                for x in 0..width as usize {
                    let off = x * 4;
                    let val = u32::from_le_bytes([row[off], row[off + 1], row[off + 2], row[off + 3]]);
                    let (r, g, b, a) = if compression == 3 {
                        let a = if a_mask != 0 {
                            extract_masked(val, a_mask)
                        } else {
                            255
                        };
                        (
                            extract_masked(val, r_mask),
                            extract_masked(val, g_mask),
                            extract_masked(val, b_mask),
                            a,
                        )
                    } else {
                        (row[off + 2], row[off + 1], row[off], row[off + 3])
                    };
                    if a != 0 {
                        saw_nonzero_alpha = true;
                    }
                    let d = dst_row_start + x * 4;
                    rgba[d] = r;
                    rgba[d + 1] = g;
                    rgba[d + 2] = b;
                    rgba[d + 3] = a;
                }
            }
            24 => {
                saw_nonzero_alpha = true;
                for x in 0..width as usize {
                    let off = x * 3;
                    let d = dst_row_start + x * 4;
                    rgba[d] = row[off + 2];
                    rgba[d + 1] = row[off + 1];
                    rgba[d + 2] = row[off];
                    rgba[d + 3] = 255;
                }
            }
            16 => {
                saw_nonzero_alpha = true;
                let (rm, gm, bm) = if compression == 3 {
                    (r_mask, g_mask, b_mask)
                } else {
                    // Default BI_RGB 16bpp is 5-5-5
                    (0x7C00u32, 0x03E0u32, 0x001Fu32)
                };
                for x in 0..width as usize {
                    let off = x * 2;
                    let val = u16::from_le_bytes([row[off], row[off + 1]]) as u32;
                    let d = dst_row_start + x * 4;
                    rgba[d] = extract_masked(val, rm);
                    rgba[d + 1] = extract_masked(val, gm);
                    rgba[d + 2] = extract_masked(val, bm);
                    rgba[d + 3] = 255;
                }
            }
            8 => {
                saw_nonzero_alpha = true;
                for x in 0..width as usize {
                    let idx = row[x] as usize;
                    let d = dst_row_start + x * 4;
                    if idx < palette_entries {
                        let p = palette_offset + idx * 4;
                        rgba[d] = dib[p + 2];
                        rgba[d + 1] = dib[p + 1];
                        rgba[d + 2] = dib[p];
                    }
                    rgba[d + 3] = 255;
                }
            }
            4 => {
                saw_nonzero_alpha = true;
                for x in 0..width as usize {
                    let byte = row[x / 2];
                    let idx = if x % 2 == 0 { byte >> 4 } else { byte & 0x0F } as usize;
                    let d = dst_row_start + x * 4;
                    if idx < palette_entries {
                        let p = palette_offset + idx * 4;
                        rgba[d] = dib[p + 2];
                        rgba[d + 1] = dib[p + 1];
                        rgba[d + 2] = dib[p];
                    }
                    rgba[d + 3] = 255;
                }
            }
            1 => {
                saw_nonzero_alpha = true;
                for x in 0..width as usize {
                    let bit = (row[x / 8] >> (7 - (x % 8))) & 1;
                    let idx = bit as usize;
                    let d = dst_row_start + x * 4;
                    if idx < palette_entries {
                        let p = palette_offset + idx * 4;
                        rgba[d] = dib[p + 2];
                        rgba[d + 1] = dib[p + 1];
                        rgba[d + 2] = dib[p];
                    }
                    rgba[d + 3] = 255;
                }
            }
            _ => return None,
        }
    }

    // Many Windows apps put 32bpp BI_RGB DIBs with byte 3 zeroed (XRGB instead of ARGB).
    if bpp == 32 && !saw_nonzero_alpha {
        for chunk in rgba.chunks_exact_mut(4) {
            chunk[3] = 255;
        }
    }

    let mut out = Vec::new();
    let encoder = PngEncoder::new(&mut out);
    encoder
        .write_image(&rgba, width, height, ColorType::Rgba8.into())
        .ok()?;
    Some(out)
}

/// Converts PNG, JPEG, or GIF bytes (first frame) into a bottom-up 32bpp `CF_DIB` buffer.
pub fn image_to_dib(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if width == 0 || height == 0 || width > MAX_DIB_DIM || height > MAX_DIB_DIM {
        return None;
    }

    let pixel_bytes = (width as usize) * (height as usize) * 4;
    let mut dib = Vec::with_capacity(40 + pixel_bytes);

    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(width as i32).to_le_bytes());
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // positive = bottom-up
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());

    let src = rgba.as_raw();
    let row_bytes = (width as usize) * 4;
    for y in (0..height as usize).rev() {
        let row = &src[y * row_bytes..(y + 1) * row_bytes];
        for px in row.chunks_exact(4) {
            dib.push(px[2]); // B
            dib.push(px[1]); // G
            dib.push(px[0]); // R
            dib.push(px[3]); // A
        }
    }

    Some(dib)
}

fn rgba_to_bgra_composited(img: &RgbaImage, max_w: u32, max_h: u32, delay_ms: u32) -> DecodedFrame {
    let resized = if img.width() > max_w || img.height() > max_h {
        DynamicImage::ImageRgba8(img.clone())
            .resize(max_w, max_h, FilterType::Triangle)
            .to_rgba8()
    } else {
        img.clone()
    };
    let w = resized.width();
    let h = resized.height();
    let raw = resized.as_raw();
    let mut bgra = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in raw.chunks_exact(4) {
        let a = px[3] as u32;
        if a == 255 {
            bgra.push(px[2]);
            bgra.push(px[1]);
            bgra.push(px[0]);
            bgra.push(255);
        } else if a == 0 {
            bgra.push(PREVIEW_BG_B as u8);
            bgra.push(PREVIEW_BG_G as u8);
            bgra.push(PREVIEW_BG_R as u8);
            bgra.push(255);
        } else {
            let inv = 255 - a;
            let b = ((px[2] as u32 * a + PREVIEW_BG_B * inv) / 255) as u8;
            let g = ((px[1] as u32 * a + PREVIEW_BG_G * inv) / 255) as u8;
            let r = ((px[0] as u32 * a + PREVIEW_BG_R * inv) / 255) as u8;
            bgra.push(b);
            bgra.push(g);
            bgra.push(r);
            bgra.push(255);
        }
    }
    DecodedFrame {
        width: w,
        height: h,
        bgra,
        delay_ms,
    }
}

/// Decodes an image or animated GIF into top-down BGRA frames fitted within `(max_w, max_h)`.
pub fn decode_preview_frames(
    bytes: &[u8],
    mime_type: &str,
    max_w: u32,
    max_h: u32,
) -> Option<Vec<DecodedFrame>> {
    let max_w = max_w.max(1);
    let max_h = max_h.max(1);

    if mime_type.to_ascii_lowercase().starts_with("image/gif") {
        if let Ok(decoder) = GifDecoder::new(Cursor::new(bytes)) {
            let mut frames_out = Vec::new();
            for frame_res in decoder.into_frames().take(MAX_GIF_FRAMES) {
                let Ok(frame) = frame_res else { break };
                let (num, den) = frame.delay().numer_denom_ms();
                let delay_ms = if den == 0 || num == 0 {
                    100
                } else {
                    (num / den).max(20)
                };
                frames_out.push(rgba_to_bgra_composited(frame.buffer(), max_w, max_h, delay_ms));
            }
            if !frames_out.is_empty() {
                return Some(frames_out);
            }
        }
    }

    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    Some(vec![rgba_to_bgra_composited(&rgba, max_w, max_h, 0)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, Rgba, RgbaImage};
    use image::codecs::gif::GifEncoder;
    use image::Delay;

    #[test]
    fn dib_roundtrip_32bpp_preserves_dimensions_and_rgb() {
        let mut img = RgbaImage::new(4, 3);
        img.put_pixel(0, 0, Rgba([200, 100, 50, 255]));
        img.put_pixel(3, 2, Rgba([10, 20, 30, 255]));
        let mut png_bytes = Vec::new();
        PngEncoder::new(&mut png_bytes)
            .write_image(img.as_raw(), 4, 3, ColorType::Rgba8.into())
            .unwrap();

        let dib = image_to_dib(&png_bytes).expect("to dib");
        let back_png = dib_to_png(&dib).expect("back to png");
        let decoded = image::load_from_memory(&back_png).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (4, 3));
        assert_eq!(*decoded.get_pixel(0, 0), Rgba([200, 100, 50, 255]));
        assert_eq!(*decoded.get_pixel(3, 2), Rgba([10, 20, 30, 255]));
    }

    #[test]
    fn xrgb_dib_with_zero_alpha_becomes_opaque() {
        // 2x1 32bpp BI_RGB DIB with alpha bytes set to 0
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&8u32.to_le_bytes());
        dib.extend_from_slice(&[0u8; 16]);
        // BGR0 pixels
        dib.extend_from_slice(&[10, 20, 30, 0, 40, 50, 60, 0]);

        let png = dib_to_png(&dib).expect("xrgb dib");
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0).0, [30, 20, 10, 255]);
        assert_eq!(decoded.get_pixel(1, 0).0, [60, 50, 40, 255]);
    }

    #[test]
    fn animated_gif_decodes_multiple_frames() {
        let mut gif_bytes = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut gif_bytes);
            let f1 = RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 255]));
            let f2 = RgbaImage::from_pixel(8, 8, Rgba([0, 255, 0, 255]));
            enc.encode_frame(Frame::from_parts(f1, 0, 0, Delay::from_numer_denom_ms(60, 1)))
                .unwrap();
            enc.encode_frame(Frame::from_parts(f2, 0, 0, Delay::from_numer_denom_ms(80, 1)))
                .unwrap();
        }
        let frames = decode_preview_frames(&gif_bytes, "image/gif", 100, 100).unwrap();
        assert_eq!(frames.len(), 2);
        assert!(frames[0].delay_ms >= 20);
        assert!(frames[1].delay_ms >= 20);
    }
}
