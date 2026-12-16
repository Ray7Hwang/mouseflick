//! What the settings window needs of Windows beyond its toolkit: a title bar
//! in its own colour, its icon, coming to the front, file dialogs.

use std::path::PathBuf;

use mouseflick_core::command::Rgb;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog,
    IFileSaveDialog, SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetForegroundWindow, ICON_BIG, ICON_SMALL, IMAGE_ICON, IsIconic, IsWindowVisible,
    LR_SHARED, LoadImageW, SM_CXICON, SM_CXSMICON, SW_RESTORE, SW_SHOWNORMAL, SendMessageW,
    SetForegroundWindow, ShowWindow, WM_SETICON,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR};

use crate::desktop;

/// The visible window of this thread.
fn own() -> Option<HWND> {
    unsafe extern "system" fn look(hwnd: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the local of `own`, which waits for us.
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                *(found.0 as *mut HWND) = hwnd;
                return false.into();
            }
        }
        true.into()
    }
    let mut found = HWND::default();
    // SAFETY: the callback only runs during the call.
    let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(look), LPARAM((&raw mut found) as isize)) };
    (!found.is_invalid()).then_some(found)
}

/// Give this thread's window the program's icon, and a title bar that goes
/// on in the colour below it. Windows 10 knows only dark and light ones.
/// `false`: there is no window yet.
pub fn dress(background: Rgb, dark: bool) -> bool {
    let Some(hwnd) = own() else { return false };
    let color = u32::from_le_bytes([background.0, background.1, background.2, 0]);
    let dark = BOOL::from(dark);
    // SAFETY: each call reads a local of the size given; the icons are
    // shared, and so never to be freed.
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const color).cast(), 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const color).cast(), 4);
        let Ok(instance) = GetModuleHandleW(None) else { return true };
        let dpi = GetDpiForWindow(hwnd);
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let size = GetSystemMetricsForDpi(metric, dpi);
            // Resource 1 is the program's icon.
            let icon = LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_SHARED);
            if let Ok(icon) = icon {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }
    true
}

/// Give up the raw input the window library asks Windows for, and which
/// nothing here uses. While a process gets raw keys, Windows does not call
/// its keyboard hook for them, and [`crate::record`] would hear nothing.
pub fn without_raw_input() {
    let give_up = |usage| RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: usage,
        dwFlags: RIDEV_REMOVE,
        ..Default::default()
    };
    let devices = [give_up(2), give_up(6)];
    // SAFETY: the devices are read during the call, at the size given.
    let _ = unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) };
}

/// Bring this thread's window to the front.
pub fn come_forward() {
    let Some(hwnd) = own() else { return };
    // SAFETY: plain calls on our own window.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Whether this thread's window is the one in front.
pub fn is_in_front() -> bool {
    // SAFETY: no preconditions.
    own().is_some_and(|own| own == unsafe { GetForegroundWindow() })
}

/// The room on the screen the pointer is on, in units of 1/96 inch.
pub fn room() -> (f32, f32) {
    let (x, y) = desktop::pointer().unwrap_or_default();
    let monitor = desktop::monitor_at(x, y);
    let scale = monitor.dpi as f32 / 96.0;
    (monitor.work.width() as f32 / scale, monitor.work.height() as f32 / scale)
}

/// Open a web page or a folder.
pub fn open(target: &str) -> bool {
    // SAFETY: the strings outlive the call.
    let got = unsafe { ShellExecuteW(None, None, &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
    got.0 as isize > 32
}

/// Kinds of files a dialog shows: what they are called, and `*.a;*.b`.
pub type Filter<'a> = (&'a str, &'a str);

/// Let the user pick a file to open.
pub fn ask_open(filters: &[Filter]) -> Option<PathBuf> {
    // SAFETY: COM calls on this thread, which has a message loop.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        ask(&dialog.cast().ok()?, filters)
    }
}

/// Let the user say where to save a file.
pub fn ask_save(name: &str, extension: &str, filters: &[Filter]) -> Option<PathBuf> {
    // SAFETY: as in `ask_open`.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetFileName(&HSTRING::from(name)).ok()?;
        dialog.SetDefaultExtension(&HSTRING::from(extension)).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_OVERWRITEPROMPT).ok()?;
        ask(&dialog.cast().ok()?, filters)
    }
}

/// # Safety
/// COM is initialized on this thread.
unsafe fn ask(dialog: &IFileDialog, filters: &[Filter]) -> Option<PathBuf> {
    let texts: Vec<(HSTRING, HSTRING)> =
        filters.iter().map(|&(name, spec)| (name.into(), spec.into())).collect();
    let specs: Vec<COMDLG_FILTERSPEC> = texts
        .iter()
        .map(|(name, spec)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(spec.as_ptr()),
        })
        .collect();
    // SAFETY: the texts outlive the calls, and the path is freed once read.
    unsafe {
        dialog.SetFileTypes(&specs).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_FORCEFILESYSTEM).ok()?;
        dialog.Show(own()).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}
