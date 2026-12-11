use std::ptr::{copy_nonoverlapping, null_mut};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

/// Capture the primary display into a top-down 32-bit DIB. All GDI handles stay on this thread.
pub fn capture(max_edge: i32) -> Result<Frame, String> {
    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN);
        let height = GetSystemMetrics(SM_CYSCREEN);
        if width <= 0 || height <= 0 || max_edge < 1 {
            return Err("无法读取主屏幕尺寸。".into());
        }
        let ratio = (max_edge as f64 / width.max(height) as f64).min(1.0);
        let w = ((width as f64 * ratio).round() as i32).max(1);
        let h = ((height as f64 * ratio).round() as i32).max(1);
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("无法访问当前桌面。".into());
        }
        let dc = CreateCompatibleDC(screen);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = Err("截屏失败，请回到桌面后重试。".into());
        if !bitmap.is_null() && !dc.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bitmap);
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            if StretchBlt(
                dc,
                0,
                0,
                w,
                h,
                screen,
                0,
                0,
                width,
                height,
                SRCCOPY | CAPTUREBLT,
            ) != 0
            {
                GdiFlush();
                let mut bgra = vec![0; (w * h * 4) as usize];
                copy_nonoverlapping(bits.cast::<u8>(), bgra.as_mut_ptr(), bgra.len());
                for pixel in bgra.chunks_exact_mut(4) {
                    pixel[3] = 255;
                }
                result = Ok(Frame {
                    width: w,
                    height: h,
                    bgra,
                });
            }
            SelectObject(dc, old);
        }
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        result
    }
}

impl Frame {
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut rgb = Vec::with_capacity(self.bgra.len() / 4 * 3);
        for px in self.bgra.chunks_exact(4) {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, self.width as u32, self.height as u32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            encoder
                .write_header()
                .map_err(|e| e.to_string())?
                .write_image_data(&rgb)
                .map_err(|e| e.to_string())?;
        }
        Ok(bytes)
    }
}
