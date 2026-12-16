//! Windows, monitors and the pointer.
//!
//! Nothing here sends a message to another program: `WindowFromPoint` and
//! `GetWindowText` do, and block while that program hangs. [`window_at`]
//! walks the z-order instead, and [`window_info`] reads titles with
//! `InternalGetWindowText`.

use std::sync::{Mutex, PoisonError};

use mouseflick_core::engine::WindowInfo;
use mouseflick_core::geometry::Rect;
use windows::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDNEXT, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetSystemMetrics, GetTopWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, InternalGetWindowText, IsIconic,
    IsWindowVisible, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_REMOTESESSION, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SYSTEM_METRICS_INDEX, WS_EX_TRANSPARENT,
};
use windows::core::PWSTR;

fn rect_of(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// Where the pointer is; `None` while another desktop has the input (the
/// lock screen, a UAC prompt).
pub fn pointer() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: writes one POINT.
    unsafe { GetCursorPos(&mut at) }.is_ok().then_some((at.x, at.y))
}

/// The top-level window at a screen point, 0 if none: the topmost one that
/// is visible, not cloaked, not click-through, and holds the point.
pub fn window_at(x: i32, y: i32) -> isize {
    let holds = |hwnd: HWND| {
        let mut rect = RECT::default();
        // SAFETY: read-only queries; a window that is gone makes them fail.
        unsafe {
            IsWindowVisible(hwnd).as_bool()
                && GetWindowRect(hwnd, &mut rect).is_ok()
                && rect_of(rect).contains(x, y)
                && !IsIconic(hwnd).as_bool()
                && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 as isize == 0
                && !is_cloaked(hwnd)
        }
    };
    // SAFETY: as above. The walk ends at the bottom window, or early if a
    // window goes away under it.
    let mut hwnd = unsafe { GetTopWindow(None) }.unwrap_or_default();
    while !hwnd.is_invalid() {
        if holds(hwnd) {
            return hwnd.0 as isize;
        }
        // SAFETY: as above.
        hwnd = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }.unwrap_or_default();
    }
    0
}

/// Whether the desktop hides a window that calls itself visible (a suspended
/// app, a window on another virtual desktop).
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: writes one u32.
    let got = unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32)
    };
    got.is_ok() && cloaked != 0
}

/// The process a window belongs to, 0 if it is gone.
pub fn process_of(window: isize) -> u32 {
    let mut pid = 0;
    // SAFETY: a plain query; a stale handle leaves `pid` at 0.
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
    pid
}

/// Class, title and executable of a top-level window.
pub fn window_info(window: isize) -> WindowInfo {
    let hwnd = HWND(window as *mut _);
    let mut buf = [0u16; 512];
    // SAFETY: each call writes at most `buf.len()` units.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
    // SAFETY: as above.
    let len = unsafe { InternalGetWindowText(hwnd, &mut buf) }.max(0) as usize;
    let title = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
    WindowInfo { exe: window_exe(window).unwrap_or_default(), class, title }
}

/// Executables of the windows asked about last, by window and process: a
/// handle may be given to another program's window later.
static EXES: Mutex<Vec<(isize, u32, String)>> = Mutex::new(Vec::new());
const EXES_KEPT: usize = 32;

/// The lowercase file name of a window's executable, e.g. `firefox.exe`.
pub fn window_exe(window: isize) -> Option<String> {
    let pid = process_of(window);
    if pid == 0 {
        return None;
    }
    let lock = || EXES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((.., exe)) = lock().iter().find(|(w, p, _)| (*w, *p) == (window, pid)) {
        return Some(exe.clone());
    }
    let exe = process_exe(pid)?;
    let mut exes = lock();
    if exes.len() >= EXES_KEPT {
        exes.remove(0);
    }
    exes.push((window, pid, exe.clone()));
    Some(exe)
}

fn process_exe(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: a query handle, closed at once; writes at most `len` units.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let got = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        got.ok()?;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    Some(path.rsplit('\\').next().unwrap_or(&path).to_lowercase())
}

/// A monitor, as far as anything here needs it.
#[derive(Debug, Clone, Copy)]
pub struct Monitor {
    /// Without the taskbar.
    pub work: Rect,
    /// 96 at 100 % scaling.
    pub dpi: u32,
}

/// The monitor at or nearest to a point.
pub fn monitor_at(x: i32, y: i32) -> Monitor {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: out-pointers to locals, which keep their values on failure.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
    }
    Monitor { work: rect_of(info.rcWork), dpi: dpi.max(96) }
}

fn metric(index: SYSTEM_METRICS_INDEX) -> i32 {
    // SAFETY: no preconditions.
    unsafe { GetSystemMetrics(index) }
}

/// The rectangle around all monitors.
pub fn all_monitors() -> Rect {
    Rect::sized(
        metric(SM_XVIRTUALSCREEN),
        metric(SM_YVIRTUALSCREEN),
        metric(SM_CXVIRTUALSCREEN),
        metric(SM_CYVIRTUALSCREEN),
    )
}

/// Whether this session is used over a remote desktop connection.
pub fn is_remote() -> bool {
    metric(SM_REMOTESESSION) != 0
}
