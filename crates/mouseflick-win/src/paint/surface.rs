//! A window made of pixels: transparent, click-through, above everything.
//!
//! Its pixels are in a bitmap of ours, handed to the desktop with
//! `UpdateLayeredWindowIndirect`, which takes just the part that changed.
//! Hidden, a layer holds no bitmap at all.

use std::ffi::c_void;

use mouseflick_core::geometry::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, RegisterClassW, SW_HIDE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, ULW_ALPHA,
    UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Result, w};

/// A premultiplied pixel, `0xAARRGGBB`: `rgb` at opacity `alpha`.
pub fn pixel([r, g, b]: [u8; 3], alpha: u8) -> u32 {
    let part = |c: u8| (u32::from(c) * u32::from(alpha) + 127) / 255;
    u32::from(alpha) << 24 | part(r) << 16 | part(g) << 8 | part(b)
}

/// A 32-bit bitmap, rows top to bottom, in a drawing context of its own.
pub struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    /// What the context held before.
    old: HGDIOBJ,
    bits: *mut u32,
    width: usize,
    height: usize,
}

impl Bitmap {
    /// A transparent bitmap.
    pub fn new(width: i32, height: i32) -> Result<Bitmap> {
        let (width, height) = (width.max(1), height.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: `info` describes the bitmap; Windows allocates its pixels,
        // zeroed, and puts their address in `bits`. All of it is freed on
        // drop.
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            Ok(Bitmap { dc, bitmap, old, bits: bits.cast(), width: width as usize, height: height as usize })
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The pixels, row by row.
    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: `bits` points at that many pixels, which live as long as
        // the bitmap; `&mut self` makes this the only view of them.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.width * self.height) }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: our own objects, the bitmap deselected before it goes.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// The window. Belongs to the thread that made it.
pub struct Layer {
    hwnd: HWND,
    /// Where it is on the screen; empty while hidden.
    area: Rect,
    bitmap: Option<Bitmap>,
    /// See [`Layer::keep_out_of_pictures`].
    out_of_pictures: bool,
}

impl Layer {
    pub fn new() -> Result<Layer> {
        let class = w!("MouseFlickLayer");
        // SAFETY: registers a class (again, which just fails, for a second
        // layer) and creates a hidden window of it.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                None,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        Ok(Layer { hwnd, area: Rect::default(), bitmap: None, out_of_pictures: false })
    }

    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn bitmap(&mut self) -> Option<&mut Bitmap> {
        self.bitmap.as_mut()
    }

    /// Put a finished picture at a place on the screen.
    pub fn show(&mut self, bitmap: Bitmap, left: i32, top: i32) {
        self.area = Rect::sized(left, top, bitmap.width as i32, bitmap.height as i32);
        self.bitmap = Some(bitmap);
        self.update(None, 255);
        // SAFETY: our own window. Raised each time, above other windows that
        // want to be on top.
        let _ = unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags)
        };
    }

    /// Make room for a larger area, keeping what is drawn.
    pub fn grow(&mut self, area: Rect) -> Result<()> {
        let mut new = Bitmap::new(area.width(), area.height())?;
        if let Some(old) = &mut self.bitmap {
            let (dx, dy) = ((self.area.left - area.left) as usize, (self.area.top - area.top) as usize);
            let (from, to) = (old.width, new.width);
            let target = new.pixels();
            for (y, row) in old.pixels().chunks_exact(from).enumerate() {
                let start = (y + dy) * to + dx;
                target[start..start + from].copy_from_slice(row);
            }
        }
        self.show(new, area.left, area.top);
        Ok(())
    }

    /// Bring the pixels in `dirty` (relative to the layer; all if `None`) to
    /// the screen, at this opacity.
    pub fn update(&self, dirty: Option<Rect>, opacity: u8) {
        let Some(bitmap) = &self.bitmap else { return };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let at = POINT { x: self.area.left, y: self.area.top };
        let size = SIZE { cx: bitmap.width as i32, cy: bitmap.height as i32 };
        let origin = POINT::default();
        let dirty = dirty.map(|d| RECT { left: d.left, top: d.top, right: d.right, bottom: d.bottom });
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &at,
            psize: &size,
            hdcSrc: bitmap.dc,
            pptSrc: &origin,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
            ..Default::default()
        };
        // SAFETY: everything `info` points at outlives the call, and the
        // context holds a premultiplied bitmap of that size.
        let _ = unsafe { UpdateLayeredWindowIndirect(self.hwnd, &info) };
    }

    /// Keep the window out of screenshots and recordings, or let it in.
    /// Needs Windows 10 2004 or later.
    pub fn keep_out_of_pictures(&mut self, out: bool) -> Result<()> {
        if self.out_of_pictures == out {
            return Ok(());
        }
        let affinity = if out { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // SAFETY: our own window.
        unsafe { SetWindowDisplayAffinity(self.hwnd, affinity) }?;
        self.out_of_pictures = out;
        Ok(())
    }

    /// Hide the window and free its pixels.
    pub fn hide(&mut self) {
        if self.bitmap.take().is_some() {
            self.area = Rect::default();
            // SAFETY: our own window.
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: our own window, on the thread that made it.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: exactly what Windows passed us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_are_premultiplied() {
        assert_eq!(pixel([255, 128, 0], 255), 0xFFFF_8000);
        assert_eq!(pixel([255, 128, 0], 0), 0);
        assert_eq!(pixel([200, 100, 50], 128), 0x8064_3219);
    }
}
