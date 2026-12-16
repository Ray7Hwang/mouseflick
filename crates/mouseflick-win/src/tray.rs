//! The icon in the notification area and its menu.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics, HICON,
    IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_CHECKED, MF_SEPARATOR, MF_STRING, PostMessageW, SM_CXSMICON,
    SetForegroundWindow, SetTimer, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};
use windows::core::{HSTRING, PCSTR, PCWSTR, w};

/// Icon resources of the executable.
const ICON: u16 = 1;
const ICON_PAUSED: u16 = 2;
/// Our only icon's number.
const ID: u32 = 1;

/// The timer that has it added again, and how often that is tried.
pub(crate) const RETRY: usize = 1;
const TRIES: u32 = 60;

/// The icon. Its messages go to the window `owner` as `message`.
pub struct Tray {
    owner: HWND,
    message: u32,
    icon: HICON,
    tip: String,
    /// How often the taskbar did not take it.
    refused: Cell<u32>,
}

impl Tray {
    pub(crate) fn new(owner: HWND, message: u32, tip: &str, paused: bool) -> Tray {
        let tray =
            Tray { owner, message, icon: load_icon(paused), tip: tip.to_string(), refused: Cell::new(0) };
        tray.add();
        tray
    }

    /// Put it there. While Windows starts, the taskbar may be too busy to
    /// answer: then a timer is set, see
    /// [`Notice::TrayMissing`](crate::main_window::Notice::TrayMissing).
    pub fn add(&self) {
        // It may have taken it all the same, and then refuses another.
        if self.tell(NIM_ADD) || self.tell(NIM_MODIFY) || self.refused.get() >= TRIES {
            return;
        }
        self.refused.set(self.refused.get() + 1);
        // SAFETY: a timer of our window.
        unsafe { SetTimer(Some(self.owner), RETRY, 2000, None) };
    }

    pub fn change(&mut self, tip: &str, paused: bool) {
        let old = std::mem::replace(&mut self.icon, load_icon(paused));
        self.tip = tip.to_string();
        let _ = self.tell(NIM_MODIFY);
        destroy(old);
    }

    fn tell(&self, what: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.owner,
            uID: ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: self.message,
            hIcon: self.icon,
            ..Default::default()
        };
        // Always leaves a zero at the end.
        for (slot, unit) in data.szTip[..127].iter_mut().zip(self.tip.encode_utf16()) {
            *slot = unit;
        }
        // SAFETY: a complete structure.
        unsafe { Shell_NotifyIconW(what, &data) }.as_bool()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.tell(NIM_DELETE);
        destroy(self.icon);
    }
}

fn load_icon(paused: bool) -> HICON {
    let resource = if paused { ICON_PAUSED } else { ICON };
    // SAFETY: loads a resource of this executable, at the size Windows draws
    // tray icons; without it the icon is empty.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let module = GetModuleHandleW(None).unwrap_or_default();
        let name = PCWSTR(usize::from(resource) as *const u16);
        LoadImageW(Some(module.into()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
    }
    .map_or(HICON::default(), |h| HICON(h.0))
}

fn destroy(icon: HICON) {
    // SAFETY: an icon we loaded, unshared, and no longer use.
    let _ = unsafe { DestroyIcon(icon) };
}

/// An entry of the menu: what to return when it is chosen, and its text.
pub enum Item<'a, T> {
    Plain(T, &'a str),
    Check(T, &'a str, bool),
    Line,
}

/// Show a menu at the pointer and wait for a choice.
pub(crate) fn menu<T: Copy>(owner: HWND, items: &[Item<'_, T>]) -> Option<T> {
    // SAFETY: a menu made, shown and destroyed here. The window must be in
    // front, or the menu would not close when something else is clicked; the
    // empty message afterwards is part of the same recipe.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, item) in items.iter().enumerate() {
            let (text, flags) = match item {
                Item::Plain(_, text) => (*text, MF_STRING),
                Item::Check(_, text, on) => (*text, if *on { MF_STRING | MF_CHECKED } else { MF_STRING }),
                Item::Line => ("", MF_SEPARATOR),
            };
            let _ = AppendMenuW(menu, flags, i + 1, &HSTRING::from(text));
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(owner);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, owner, None).0;
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match items.get(usize::try_from(chosen).ok()?.checked_sub(1)?)? {
            Item::Plain(value, _) | Item::Check(value, ..) => Some(*value),
            Item::Line => None,
        }
    }
}

/// Have the menu follow the dark mode of Windows' apps. There is no
/// documented way, so this asks for the function every program uses (number
/// 135 of `uxtheme.dll`, since Windows 10 1903), and leaves the menu light if
/// it is not there.
pub(crate) fn allow_dark_menus() {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const ALLOW_DARK: i32 = 1;
    if windows_build() < 18362 {
        return;
    }
    // SAFETY: from this build on, the function has this signature; a missing
    // one is not called.
    unsafe {
        let Ok(module) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else {
            return;
        };
        if let Some(f) = GetProcAddress(module, PCSTR(SET_PREFERRED_APP_MODE as *const u8)) {
            let set: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            set(ALLOW_DARK);
        }
    }
}

fn windows_build() -> u32 {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info =
        OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    // SAFETY: writes one structure, whose size it carries.
    let _ = unsafe { RtlGetVersion(&mut info) };
    info.dwBuildNumber
}
