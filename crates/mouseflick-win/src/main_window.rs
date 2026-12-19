//! The window that is never seen: where Windows, the tray icon, the settings
//! window and a second copy of the program reach the background program.
//!
//! It is an ordinary top-level window, only hidden. A message-only window
//! would miss what Windows broadcasts: that it is shutting down, that the
//! mouse settings changed, that the taskbar started anew.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE,
    DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetWindowThreadProcessId, KillTimer, MSG,
    MSGFLT_ALLOW, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SMTO_ABORTIFHUNG, SPI_SETMOUSESPEED,
    SendMessageTimeoutW, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_ENDSESSION, WM_INPUT,
    WM_INPUT_DEVICE_CHANGE, WM_LBUTTONDBLCLK, WM_POWERBROADCAST, WM_QUERYENDSESSION, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_POPUP, WTS_CONSOLE_CONNECT,
    WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_LOGOFF,
    WTS_SESSION_LOGON, WTS_SESSION_UNLOCK,
};
use windows::core::{GUID, PCWSTR, w};

use crate::hook;
use crate::journal;
use crate::pointer::{Finder, Found};

/// `GUID_CONSOLE_DISPLAY_STATE`: the screen of the session at the console
/// went off (0), on (1) or dim (2).
const CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
use crate::tray::{self, Item, Tray};

const CLASS: PCWSTR = w!("MouseFlickMain");

/// From one of our threads: look at what it left for this one.
const WM_WAKE: u32 = WM_APP;
/// From the tray icon.
const WM_TRAY: u32 = WM_APP + 1;
/// From another copy: a [`Request`].
const WM_REQUEST: u32 = WM_APP + 2;
/// From the settings window: are gestures on? Answered with one of these.
const WM_STATE: u32 = WM_APP + 3;
const STATE_ON: isize = 1;
const STATE_PAUSED: isize = 2;

/// What another copy of the program can ask of the running one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// It was started again.
    Open,
    Quit,
    Pause,
    Resume,
}

impl Request {
    const ALL: [Request; 4] = [Request::Open, Request::Quit, Request::Pause, Request::Resume];
}

/// Something the background program should know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// [`wake`] was called, or the window was just made.
    Wake,
    Request(Request),
    /// The tray icon was double-clicked.
    TrayOpen,
    /// The tray icon was right-clicked.
    TrayMenu,
    /// The session was locked, taken over by a remote desktop, or the
    /// computer woke: what happened, for the journal.
    Unsettled(&'static str),
    /// The mouse in use is this one.
    Mouse(Found),
    /// The pointer speed was changed, here or in Windows' settings.
    SpeedChanged,
    /// The taskbar started anew, without our icon.
    TaskbarCreated,
    /// The taskbar did not take our icon a while ago: try again.
    TrayMissing,
    /// Windows is ending the session: save everything before returning.
    EndSession,
}

type Handler = Box<dyn FnMut(&Window, Notice)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    static FINDER: RefCell<Option<Finder>> = const { RefCell::new(None) };
    static WAITING: RefCell<VecDeque<Notice>> = const { RefCell::new(VecDeque::new()) };
}

/// The window, as a raw handle, for [`wake`].
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// What [`WM_STATE`] is answered with.
static ANSWER: AtomicIsize = AtomicIsize::new(STATE_ON);
/// The number Windows gave the message "the taskbar was created".
static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);

/// The running window, as the handler sees it.
pub struct Window(HWND);

impl Window {
    /// Put the icon in the notification area.
    pub fn tray(&self, tip: &str, paused: bool) -> Tray {
        Tray::new(self.0, WM_TRAY, tip, paused)
    }

    /// Show the tray menu and wait for a choice.
    pub fn menu<T: Copy>(&self, items: &[Item<'_, T>]) -> Option<T> {
        tray::menu(self.0, items)
    }

    /// Find out which mouse is in use; a [`Notice::Mouse`] follows. Or stop.
    pub fn watch_mice(&self, on: bool) {
        let found = FINDER.with_borrow_mut(|finder| {
            let finder = finder.as_mut()?;
            if on {
                return finder.look();
            }
            finder.stop();
            None
        });
        if let Some(found) = found {
            later(Notice::Mouse(found));
        }
    }

    /// End [`run`].
    pub fn close(&self) {
        // SAFETY: no preconditions.
        unsafe { PostQuitMessage(0) };
    }
}

/// Have the handler called with [`Notice::Wake`], from any thread.
pub fn wake() {
    let window = HWND(WINDOW.load(Ordering::Acquire) as *mut _);
    if !window.is_invalid() {
        // SAFETY: a plain message to our own window.
        let _ = unsafe { PostMessageW(Some(window), WM_WAKE, WPARAM(0), LPARAM(0)) };
    }
}

/// Set what [`state`] answers.
pub fn set_paused(paused: bool) {
    ANSWER.store(if paused { STATE_PAUSED } else { STATE_ON }, Ordering::Release);
}

/// Create the window and see to its messages until [`Window::close`]. The
/// handler is called on this thread, one notice at a time.
pub fn run(
    start: impl FnOnce(&Window),
    handler: impl FnMut(&Window, Notice) + 'static,
) -> windows::core::Result<()> {
    tray::allow_dark_menus();
    // SAFETY: registers a class and creates one hidden window of it on this
    // thread. The registrations and filters are for that window.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")) as isize, Ordering::Release);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("MouseFlick"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        // A copy started by a double-click and the taskbar have fewer rights
        // than we; Windows would keep their messages from us.
        for msg in [WM_REQUEST, WM_TRAY, TASKBAR_CREATED.load(Ordering::Acquire) as u32] {
            let _ = ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, None);
        }
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterSuspendResumeNotification(HANDLE(hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        hwnd
    };
    FINDER.set(Some(Finder::new(hwnd)));
    WINDOW.store(hwnd.0 as isize, Ordering::Release);
    start(&Window(hwnd));
    HANDLER.set(Some(Box::new(handler)));
    // Nobody could wake it before.
    later(Notice::Wake);
    deliver(hwnd);
    let mut msg = MSG::default();
    // SAFETY: a plain message loop.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: a message just received.
        unsafe { DispatchMessageW(&msg) };
    }
    WINDOW.store(0, Ordering::Release);
    HANDLER.set(None);
    Ok(())
}

fn later(notice: Notice) {
    WAITING.with_borrow_mut(|w| w.push_back(notice));
}

/// Call the handler with what is waiting. It may run a message loop of its
/// own (the tray menu does), and so get here again: then it is out of its
/// place, and what arrived meanwhile waits for its return.
fn deliver(hwnd: HWND) {
    let Some(mut handler) = HANDLER.take() else { return };
    while let Some(notice) = WAITING.with_borrow_mut(VecDeque::pop_front) {
        handler(&Window(hwnd), notice);
    }
    HANDLER.set(Some(handler));
}

fn session_event(code: u32) -> Option<&'static str> {
    Some(match code {
        WTS_CONSOLE_CONNECT => "back at the console",
        WTS_CONSOLE_DISCONNECT => "left the console",
        WTS_REMOTE_CONNECT => "remote desktop connected",
        WTS_REMOTE_DISCONNECT => "remote desktop disconnected",
        WTS_SESSION_LOGON => "signed in",
        WTS_SESSION_LOCK => "locked",
        WTS_SESSION_UNLOCK => "unlocked",
        WTS_SESSION_LOGOFF => return None,
        _ => "session changed",
    })
}

/// The screen went off or came back on. Windows also tells once, right after
/// registering, how it is: that changes nothing.
///
/// # Safety
/// `lparam` is what came with `PBT_POWERSETTINGCHANGE`.
unsafe fn screen_changed(lparam: LPARAM) -> Option<Notice> {
    // SAFETY: as the caller promises, a setting with at least its first byte.
    let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
    if setting.PowerSetting != CONSOLE_DISPLAY_STATE || setting.DataLength < 1 {
        return None;
    }
    let off = setting.Data[0] == 0;
    let was_off = hook::set_screen_off(off);
    match (was_off, off) {
        (false, true) => {
            journal::note("screen off");
            None
        }
        (true, false) => Some(Notice::Unsettled("screen on")),
        _ => None,
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let finder = |f: &dyn Fn(&mut Finder) -> Option<Found>| {
        FINDER.with_borrow_mut(|finder| f(finder.as_mut()?)).map(Notice::Mouse)
    };
    let notice = match msg {
        WM_WAKE => Some(Notice::Wake),
        WM_STATE => return LRESULT(ANSWER.load(Ordering::Acquire)),
        WM_REQUEST => Request::ALL.get(wparam.0).map(|&r| Notice::Request(r)),
        WM_TRAY => match lparam.0 as u32 {
            WM_LBUTTONDBLCLK => Some(Notice::TrayOpen),
            WM_RBUTTONUP | WM_CONTEXTMENU => Some(Notice::TrayMenu),
            _ => None,
        },
        WM_TIMER if wparam.0 == tray::RETRY => {
            // SAFETY: a timer of this window.
            let _ = unsafe { KillTimer(Some(hwnd), tray::RETRY) };
            Some(Notice::TrayMissing)
        }
        WM_WTSSESSION_CHANGE => session_event(wparam.0 as u32).map(Notice::Unsettled),
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC => Some(Notice::Unsettled("woke up")),
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMSUSPEND => {
            hook::set_screen_off(true);
            None
        }
        // SAFETY: for this message Windows passes a setting that it owns
        // until we return.
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE => unsafe { screen_changed(lparam) },
        WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETMOUSESPEED.0 => Some(Notice::SpeedChanged),
        WM_INPUT => finder(&|f| f.input(lparam)),
        WM_INPUT_DEVICE_CHANGE => finder(&|f| f.changed()),
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION if wparam.0 != 0 => Some(Notice::EndSession),
        _ if msg as isize == TASKBAR_CREATED.load(Ordering::Acquire) => Some(Notice::TaskbarCreated),
        _ => None,
    };
    if let Some(notice) = notice {
        later(notice);
        deliver(hwnd);
    }
    // SAFETY: exactly what Windows passed us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ---------------------------------------------------------------------------
// From outside
// ---------------------------------------------------------------------------

fn find() -> Option<HWND> {
    // SAFETY: a plain lookup.
    unsafe { FindWindowW(CLASS, None) }.ok()
}

/// Whether a background program runs.
pub fn is_there() -> bool {
    find().is_some()
}

/// Ask the running background program for something; `false` if there is
/// none.
pub fn request(request: Request) -> bool {
    let Some(hwnd) = find() else { return false };
    let code = Request::ALL.iter().position(|&r| r == request).unwrap_or(0);
    let mut pid = 0;
    // SAFETY: plain calls on a window that may be gone, which then fail. The
    // user just started this copy, so it may pass the foreground on.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        PostMessageW(Some(hwnd), WM_REQUEST, WPARAM(code), LPARAM(0)).is_ok()
    }
}

/// What the background program is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Running {
    On,
    Paused,
    /// Its window is there but does not answer.
    Hung,
    No,
}

/// Ask the background program whether gestures are on.
pub fn state() -> Running {
    let Some(hwnd) = find() else { return Running::No };
    let mut answer = 0usize;
    // SAFETY: writes the answer into a local; gives up after a while.
    let sent = unsafe {
        SendMessageTimeoutW(hwnd, WM_STATE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, Some(&mut answer))
    };
    match answer as isize {
        _ if sent.0 == 0 => Running::Hung,
        STATE_PAUSED => Running::Paused,
        _ => Running::On,
    }
}
