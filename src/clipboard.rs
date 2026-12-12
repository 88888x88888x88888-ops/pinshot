//! Native Win32 clipboard reader & writer for RGBA images (CF_DIB, 24/32-bit BGR/BGRA).

use image::{Rgba, RgbaImage};

#[cfg(windows)]
mod ffi {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type Hglobal = *mut c_void;

    pub const CF_DIB: u32 = 8;
    pub const CF_UNICODETEXT: u32 = 13;
    pub const GMEM_MOVEABLE: u32 = 0x0002;
    pub const BI_RGB: u32 = 0;
    pub const BI_BITFIELDS: u32 = 3;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct BitmapInfoHeader {
        pub bi_size: u32,
        pub bi_width: i32,
        pub bi_height: i32,
        pub bi_planes: u16,
        pub bi_bit_count: u16,
        pub bi_compression: u32,
        pub bi_size_image: u32,
        pub bi_x_pels_per_meter: i32,
        pub bi_y_pels_per_meter: i32,
        pub bi_clr_used: u32,
        pub bi_clr_important: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn OpenClipboard(h_wnd_new_owner: Hwnd) -> i32;
        pub fn CloseClipboard() -> i32;
        pub fn EmptyClipboard() -> i32;
        pub fn SetClipboardData(u_format: u32, h_mem: Hglobal) -> Hglobal;
        pub fn GetClipboardData(u_format: u32) -> Hglobal;
        pub fn IsClipboardFormatAvailable(format: u32) -> i32;
        pub fn GetClipboardSequenceNumber() -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> Hglobal;
        pub fn GlobalLock(h_mem: Hglobal) -> *mut u8;
        pub fn GlobalUnlock(h_mem: Hglobal) -> i32;
        pub fn GlobalFree(h_mem: Hglobal) -> Hglobal;
        pub fn GlobalSize(h_mem: Hglobal) -> usize;
    }
}

#[cfg(windows)]
pub fn clipboard_sequence_number() -> u32 {
    unsafe { ffi::GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
pub fn clipboard_sequence_number() -> u32 {
    0
}

#[cfg(windows)]
pub fn clipboard_has_image() -> bool {
    unsafe { ffi::IsClipboardFormatAvailable(ffi::CF_DIB) != 0 }
}

#[cfg(not(windows))]
pub fn clipboard_has_image() -> bool {
    false
}

/// Reads a `CF_DIB` bitmap from the Windows clipboard into an `RgbaImage`.
/// Supports 32-bit and 24-bit DIBs (both bottom-up and top-down) created by Win+Shift+S / Snipping Tool.
#[cfg(windows)]
pub fn read_image_from_clipboard() -> Option<RgbaImage> {
    unsafe {
        if ffi::IsClipboardFormatAvailable(ffi::CF_DIB) == 0 {
            return None;
        }
        if ffi::OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h_mem = ffi::GetClipboardData(ffi::CF_DIB);
        if h_mem.is_null() {
            ffi::CloseClipboard();
            return None;
        }
        let total_size = ffi::GlobalSize(h_mem);
        let ptr = ffi::GlobalLock(h_mem);
        if ptr.is_null() || total_size < std::mem::size_of::<ffi::BitmapInfoHeader>() {
            if !ptr.is_null() {
                ffi::GlobalUnlock(h_mem);
            }
            ffi::CloseClipboard();
            return None;
        }

        let header = *(ptr as *const ffi::BitmapInfoHeader);
        let width = header.bi_width;
        let height_abs = header.bi_height.unsigned_abs();
        let top_down = header.bi_height < 0;
        let bpp = header.bi_bit_count;

        if width <= 0 || height_abs == 0 || width > 16384 || height_abs > 16384 {
            ffi::GlobalUnlock(h_mem);
            ffi::CloseClipboard();
            return None;
        }

        let w = width as u32;
        let h = height_abs;
        let mut offset = header.bi_size as usize;
        if header.bi_compression == ffi::BI_BITFIELDS && header.bi_size == 40 {
            offset += 12; // 3 DWORD color masks after BITMAPINFOHEADER
        } else if header.bi_clr_used > 0 {
            offset += (header.bi_clr_used as usize) * 4;
        }

        let result = if bpp == 32 && (header.bi_compression == ffi::BI_RGB || header.bi_compression == ffi::BI_BITFIELDS) {
            let row_stride = (w as usize) * 4;
            if offset + row_stride * (h as usize) <= total_size {
                let src = std::slice::from_raw_parts(ptr.add(offset), row_stride * (h as usize));
                let mut img = RgbaImage::new(w, h);
                for y in 0..h {
                    let src_y = if top_down { y } else { h - 1 - y } as usize;
                    let row = &src[src_y * row_stride..(src_y + 1) * row_stride];
                    for x in 0..w {
                        let i = (x as usize) * 4;
                        img.put_pixel(x, y, Rgba([row[i + 2], row[i + 1], row[i], 255]));
                    }
                }
                Some(img)
            } else {
                None
            }
        } else if bpp == 24 && header.bi_compression == ffi::BI_RGB {
            let row_stride = ((w as usize) * 3 + 3) & !3;
            if offset + row_stride * (h as usize) <= total_size {
                let src = std::slice::from_raw_parts(ptr.add(offset), row_stride * (h as usize));
                let mut img = RgbaImage::new(w, h);
                for y in 0..h {
                    let src_y = if top_down { y } else { h - 1 - y } as usize;
                    let row = &src[src_y * row_stride..(src_y + 1) * row_stride];
                    for x in 0..w {
                        let i = (x as usize) * 3;
                        img.put_pixel(x, y, Rgba([row[i + 2], row[i + 1], row[i], 255]));
                    }
                }
                Some(img)
            } else {
                None
            }
        } else {
            None
        };

        ffi::GlobalUnlock(h_mem);
        ffi::CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
pub fn read_image_from_clipboard() -> Option<RgbaImage> {
    None
}

/// Reads plain Unicode text from the Windows clipboard (used for Ctrl+V in Settings inputs).
#[cfg(windows)]
pub fn read_text_from_clipboard() -> Option<String> {
    unsafe {
        if ffi::IsClipboardFormatAvailable(ffi::CF_UNICODETEXT) == 0 {
            return None;
        }
        if ffi::OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h_mem = ffi::GetClipboardData(ffi::CF_UNICODETEXT);
        if h_mem.is_null() {
            ffi::CloseClipboard();
            return None;
        }
        let max_bytes = ffi::GlobalSize(h_mem);
        let ptr = ffi::GlobalLock(h_mem) as *const u16;
        let out = if !ptr.is_null() && max_bytes >= 2 {
            let max_u16 = (max_bytes / 2).min(2048);
            let slice = std::slice::from_raw_parts(ptr, max_u16);
            let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            let s = String::from_utf16_lossy(&slice[..len]);
            if s.is_empty() { None } else { Some(s) }
        } else {
            None
        };
        if !ptr.is_null() {
            ffi::GlobalUnlock(h_mem);
        }
        ffi::CloseClipboard();
        out
    }
}

#[cfg(not(windows))]
pub fn read_text_from_clipboard() -> Option<String> {
    None
}

/// Copies an `RgbaImage` directly to the Windows clipboard as a standard `CF_DIB` bitmap.
/// Returns the new clipboard sequence number so listeners can ignore self-initiated updates.
#[cfg(windows)]
pub fn copy_image_to_clipboard(img: &RgbaImage) -> Result<u32, String> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return Err("Empty image".to_string());
    }

    let header_size = std::mem::size_of::<ffi::BitmapInfoHeader>();
    let pixel_bytes = w * h * 4;
    let total_bytes = header_size + pixel_bytes;

    unsafe {
        let h_mem = ffi::GlobalAlloc(ffi::GMEM_MOVEABLE, total_bytes);
        if h_mem.is_null() {
            return Err("GlobalAlloc failed".to_string());
        }

        let ptr = ffi::GlobalLock(h_mem);
        if ptr.is_null() {
            ffi::GlobalFree(h_mem);
            return Err("GlobalLock failed".to_string());
        }

        let header = ffi::BitmapInfoHeader {
            bi_size: header_size as u32,
            bi_width: w as i32,
            bi_height: h as i32, // positive = bottom-up DIB
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: ffi::BI_RGB,
            bi_size_image: pixel_bytes as u32,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        std::ptr::copy_nonoverlapping(
            &header as *const ffi::BitmapInfoHeader as *const u8,
            ptr,
            header_size,
        );

        let dst_pixels = std::slice::from_raw_parts_mut(ptr.add(header_size), pixel_bytes);
        let raw = img.as_raw();
        for y in 0..h {
            let src_row = y * w * 4;
            let dst_row = (h - 1 - y) * w * 4;
            for x in 0..w {
                let si = src_row + x * 4;
                let di = dst_row + x * 4;
                dst_pixels[di] = raw[si + 2];
                dst_pixels[di + 1] = raw[si + 1];
                dst_pixels[di + 2] = raw[si];
                dst_pixels[di + 3] = 255;
            }
        }

        ffi::GlobalUnlock(h_mem);

        if ffi::OpenClipboard(std::ptr::null_mut()) == 0 {
            ffi::GlobalFree(h_mem);
            return Err("OpenClipboard failed".to_string());
        }
        ffi::EmptyClipboard();
        let res = ffi::SetClipboardData(ffi::CF_DIB, h_mem);
        ffi::CloseClipboard();
        if res.is_null() {
            ffi::GlobalFree(h_mem);
            return Err("SetClipboardData failed".to_string());
        }
        Ok(ffi::GetClipboardSequenceNumber())
    }
}

#[cfg(not(windows))]
pub fn copy_image_to_clipboard(_img: &RgbaImage) -> Result<u32, String> {
    Err("Clipboard only supported on Windows".to_string())
}
