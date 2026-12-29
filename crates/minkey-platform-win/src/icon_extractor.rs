use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{DI_MASK, DI_NORMAL, DestroyIcon, DrawIconEx};
use windows::core::PCWSTR;

const MAX_ICON_CACHE_ENTRIES: usize = 128;

type CachedRgbaIcon = (u32, u32, Vec<u8>);
static ICON_RGBA_CACHE: OnceLock<Mutex<HashMap<String, CachedRgbaIcon>>> = OnceLock::new();

/// Extracts the real 32x32 RGBA icon of an executable path (`exe_path`) on Windows
/// (properly scaled on 125%–200% High-DPI displays via `DrawIconEx` and COM-safe)
/// and caches raw `(width, height, rgba_bytes)` directly for native Iced rendering (`P3-03`).
pub fn get_app_icon_rgba(exe_path: &str) -> Option<(u32, u32, Vec<u8>)> {
    if exe_path.is_empty() {
        return None;
    }
    let cache = ICON_RGBA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(exe_path)
    {
        return Some(cached.clone());
    }

    let extracted = unsafe { extract_exe_icon_rgba(exe_path) };

    // Only cache successful extractions so transient I/O / AV lock failures can recover cleanly!
    if let Some(ref icon) = extracted
        && let Ok(mut guard) = cache.lock()
    {
        if guard.len() >= MAX_ICON_CACHE_ENTRIES {
            guard.clear();
        }
        guard.insert(exe_path.to_string(), icon.clone());
    }
    extracted
}

/// Compatibility wrapper returning `data:image/png;base64,...` encoded from [`get_app_icon_rgba`].
pub fn get_app_icon_data_url(exe_path: &str) -> Option<String> {
    let (w, h, rgba) = get_app_icon_rgba(exe_path)?;
    let png_bytes = encode_uncompressed_png(w, h, &rgba);
    Some(format!("data:image/png;base64,{}", base64_encode(&png_bytes)))
}

struct ScopedComInit(bool);

impl ScopedComInit {
    fn enter() -> Self {
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        Self(initialized)
    }
}

impl Drop for ScopedComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

unsafe fn extract_exe_icon_rgba(exe_path: &str) -> Option<(u32, u32, Vec<u8>)> {
    // MSDN requires COM initialization before calling `SHGetFileInfoW`
    let _com = ScopedComInit::enter();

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

    const W: i32 = 32;
    const H: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: W,
            biHeight: -H, // top-down 32bpp BGRA
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let screen_dc = unsafe { GetDC(None) };
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();

    // Render `HICON` through `DrawIconEx` into a 32x32 top-down DIBSection so 40/48/64px High-DPI
    // icons are downscaled cleanly (never cropped!) AND legacy monochrome/24-bit masks are honored.
    let rgba_opt = match unsafe {
        CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    } {
        Ok(dib) if !bits_ptr.is_null() => {
            let px_count = (W * H) as usize;
            let raw_bytes = unsafe { std::slice::from_raw_parts_mut(bits_ptr as *mut u8, px_count * 4) };
            raw_bytes.fill(0);

            let old_obj = unsafe { SelectObject(mem_dc, dib) };
            let drew = unsafe { DrawIconEx(mem_dc, 0, 0, shfi.hIcon, W, H, 0, None, DI_NORMAL) }
                .is_ok();

            let out = if drew {
                let (chunks, _) = raw_bytes.as_chunks::<4>();
                let has_alpha = chunks.iter().any(|px| px[3] != 0);

                // For legacy non-alpha icons, render `DI_MASK` into a second 32x32 DIB so pure black
                // interior pixels stay opaque (0x00 in mask = opaque, 0xFF in mask = transparent)!
                let mask_alpha: Option<Vec<u8>> = if !has_alpha {
                    let mut mask_bits: *mut core::ffi::c_void = core::ptr::null_mut();
                    match unsafe {
                        CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut mask_bits, None, 0)
                    } {
                        Ok(mask_dib) if !mask_bits.is_null() => {
                            let mask_slice = unsafe {
                                std::slice::from_raw_parts_mut(mask_bits as *mut u8, px_count * 4)
                            };
                            mask_slice.fill(0xFF);
                            let prev_m = unsafe { SelectObject(mem_dc, mask_dib) };
                            let m_ok = unsafe {
                                DrawIconEx(mem_dc, 0, 0, shfi.hIcon, W, H, 0, None, DI_MASK)
                            }
                            .is_ok();
                            let alphas = if m_ok {
                                let (m_chunks, _) = mask_slice.as_chunks::<4>();
                                Some(
                                    m_chunks
                                        .iter()
                                        .map(|px| if px[0] < 128 { 255u8 } else { 0u8 })
                                        .collect::<Vec<u8>>(),
                                )
                            } else {
                                None
                            };
                            unsafe {
                                let _ = SelectObject(mem_dc, prev_m);
                                let _ = DeleteObject(mask_dib);
                            }
                            alphas
                        }
                        Ok(mask_dib) => {
                            unsafe {
                                let _ = DeleteObject(mask_dib);
                            }
                            None
                        }
                        Err(_) => None,
                    }
                } else {
                    None
                };

                let mut rgba = Vec::with_capacity(px_count * 4);
                for (idx, &[b, g, r, a_raw]) in chunks.iter().enumerate() {
                    if has_alpha {
                        // `DrawIconEx` writes premultiplied alpha into 32bpp DIBs; unpremultiply
                        // to straight RGBA for PNG so Light Mode never shows dark edge halos!
                        if a_raw == 0 {
                            rgba.extend_from_slice(&[0, 0, 0, 0]);
                        } else if a_raw == 255 {
                            rgba.extend_from_slice(&[r, g, b, 255]);
                        } else {
                            let a16 = u16::from(a_raw);
                            let ur = ((u16::from(r) * 255 + a16 / 2) / a16).min(255) as u8;
                            let ug = ((u16::from(g) * 255 + a16 / 2) / a16).min(255) as u8;
                            let ub = ((u16::from(b) * 255 + a16 / 2) / a16).min(255) as u8;
                            rgba.extend_from_slice(&[ur, ug, ub, a_raw]);
                        }
                    } else {
                        let a = mask_alpha
                            .as_ref()
                            .map(|m| m[idx])
                            .unwrap_or_else(|| if r != 0 || g != 0 || b != 0 { 255 } else { 0 });
                        rgba.extend_from_slice(&[r, g, b, a]);
                    }
                }
                Some(rgba)
            } else {
                None
            };

            unsafe {
                let _ = SelectObject(mem_dc, old_obj);
                let _ = DeleteObject(dib);
            }
            out
        }
        Ok(dib) => {
            unsafe {
                let _ = DeleteObject(dib);
            }
            None
        }
        Err(_) => None,
    };

    unsafe {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        let _ = DestroyIcon(shfi.hIcon);
    }

    let rgba = rgba_opt?;
    Some((W as u32, H as u32, rgba))
}

/// Minimal zero-dependency valid PNG encoder (uncompressed store block + Adler32 + CRC32) for 32x32 RGBA icons (~4.1 KB).
fn encode_uncompressed_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0); // Filter type 0 (None)
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    let len = raw.len() as u16;
    let nlen = !len;
    let mut zlib_data = Vec::with_capacity(raw.len() + 11);
    zlib_data.extend_from_slice(&[0x78, 0x01]);
    zlib_data.push(0x01);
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
