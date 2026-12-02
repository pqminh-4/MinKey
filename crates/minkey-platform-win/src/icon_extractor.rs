use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
use windows::core::PCWSTR;

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

/// Extracts the real 32x32 ARGB icon of an executable path (`exe_path`) on Windows
/// and returns a cached `data:image/png;base64,...` data URI for display in the UI.
pub fn get_app_icon_data_url(exe_path: &str) -> Option<String> {
    if exe_path.is_empty() {
        return None;
    }
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(exe_path)
    {
        return cached.clone();
    }

    let extracted = unsafe { extract_exe_icon_png_data_url(exe_path) };

    if let Ok(mut guard) = cache.lock() {
        guard.insert(exe_path.to_string(), extracted.clone());
    }
    extracted
}

unsafe fn extract_exe_icon_png_data_url(exe_path: &str) -> Option<String> {
    let wide_path: Vec<u16> = format!("{exe_path}\0").encode_utf16().collect();
    let mut shfi = SHFILEINFOW::default();

    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide_path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || shfi.hIcon.is_invalid() {
        return None;
    }

    let mut icon_info = ICONINFO::default();
    if unsafe { GetIconInfo(shfi.hIcon, &mut icon_info) }.is_err() {
        unsafe {
            let _ = DestroyIcon(shfi.hIcon);
        }
        return None;
    }

    const W: usize = 32;
    const H: usize = 32;
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: W as i32,
            biHeight: -(H as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bgra = vec![0u8; W * H * 4];
    let mut mask_bgra = vec![0u8; W * H * 4];
    let hdc = unsafe { GetDC(None) };
    let scanlines = if !icon_info.hbmColor.is_invalid() {
        unsafe {
            GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                H as u32,
                Some(bgra.as_mut_ptr().cast()),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        }
    } else {
        0
    };
    let mask_scanlines = if scanlines > 0 && !icon_info.hbmMask.is_invalid() {
        let mut mask_bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W as i32,
                biHeight: -(H as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            GetDIBits(
                hdc,
                icon_info.hbmMask,
                0,
                H as u32,
                Some(mask_bgra.as_mut_ptr().cast()),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            )
        }
    } else {
        0
    };
    unsafe {
        let _ = ReleaseDC(None, hdc);
        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask);
        }
        let _ = DestroyIcon(shfi.hIcon);
    }

    if scanlines == 0 {
        return None;
    }

    // Convert BGRA -> RGBA (on legacy 24-bit icons without an alpha channel, honor the 1-bit AND mask!)
    let (px_chunks, _) = bgra.as_chunks::<4>();
    let (mask_chunks, _) = mask_bgra.as_chunks::<4>();
    let has_any_alpha = px_chunks.iter().any(|px| px[3] != 0);
    let mut rgba = Vec::with_capacity(W * H * 4);
    for (idx, &[b, g, r, a_raw]) in px_chunks.iter().enumerate() {
        let a = if has_any_alpha {
            a_raw
        } else if mask_scanlines > 0 && mask_chunks[idx][0] != 0 {
            // In Win32 AND mask bitmaps, white (`!= 0`) marks transparent background pixels
            0
        } else {
            255
        };
        rgba.extend_from_slice(&[r, g, b, a]);
    }

    let png_bytes = encode_uncompressed_png(W as u32, H as u32, &rgba);
    Some(format!("data:image/png;base64,{}", base64_encode(&png_bytes)))
}

/// Minimal zero-dependency valid PNG encoder (uncompressed store block + Adler32 + CRC32) for 32x32 RGBA icons (~4.1 KB).
fn encode_uncompressed_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0); // Filter type 0 (None)
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    // Wrap `raw` inside a valid zlib stream with uncompressed DEFLATE block (`raw.len() == 4128 <= 65535`)
    let len = raw.len() as u16;
    let nlen = !len;
    let mut zlib_data = Vec::with_capacity(raw.len() + 11);
    zlib_data.extend_from_slice(&[0x78, 0x01]); // zlib header (CM=8, CINFO=7, FCHECK)
    zlib_data.push(0x01); // BFINAL=1, BTYPE=00 (stored)
    zlib_data.extend_from_slice(&len.to_le_bytes());
    zlib_data.extend_from_slice(&nlen.to_le_bytes());
    zlib_data.extend_from_slice(&raw);
    zlib_data.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib_data.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib_data);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in tag.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}
