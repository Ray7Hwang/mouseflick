//! Between the background program and the settings window, which are two
//! processes: "something changed" one way, "come to the front" the other.
//!
//! What changed is in the files beside the config; the message only says
//! that it is time to read them. Nobody ever looks on a timer.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, FindWindowExW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSGFLT_ALLOW, PostMessageW, RegisterClassW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_SETTINGCHANGE, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("MouseFlickSettingsLink");
const WM_NEWS: u32 = WM_APP;

/// What the settings window is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// The usage count, the mice, or whether gestures are on.
    Changed,
    /// It was asked for while open already: come to the front.
    Show,
    /// The program is to be replaced: save and close.
    Quit,
}

impl News {
    const ALL: [News; 3] = [News::Changed, News::Show, News::Quit];
}

fn find() -> Option<HWND> {
    // SAFETY: a plain lookup.
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASS, None) }.ok()
}

/// Whether a settings window is open.
pub fn is_open() -> bool {
    find().is_some()
}

/// Tell the settings window; `false` if none is open.
pub fn tell(news: News) -> bool {
    let Some(hwnd) = find() else { return false };
    // SAFETY: plain calls; on a window that is gone they fail.
    unsafe {
        if news == News::Show {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
        }
        PostMessageW(
            Some(hwnd),
            WM_NEWS,
            WPARAM(News::ALL.iter().position(|&n| n == news).unwrap_or(0)),
            LPARAM(0),
        )
        .is_ok()
    }
}

type Listener = Box<dyn FnMut(News)>;

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

/// Be told, on this thread, which must have a message loop.
pub fn listen(listener: impl FnMut(News) + 'static) -> windows::core::Result<()> {
    LISTENER.set(Some(Box::new(listener)));
    // SAFETY: registers a class and creates a message-only window of it,
    // which lives as long as the thread.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )?;
        // `--quit` has fewer rights.
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_NEWS, MSGFLT_ALLOW, None);
    }
    Ok(())
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NEWS {
        let news = News::ALL.get(wparam.0).copied().unwrap_or(News::Changed);
        // Taken out while it runs, in case it gets here again.
        if let Some(mut listener) = LISTENER.take() {
            listener(news);
            LISTENER.set(Some(listener));
        }
        return LRESULT(0);
    }
    debug_assert_ne!(msg, WM_SETTINGCHANGE, "broadcasts do not reach this window");
    // SAFETY: exactly what Windows passed us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
