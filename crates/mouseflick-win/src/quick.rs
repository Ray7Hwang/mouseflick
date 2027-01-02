//! Left clicks made when the button goes down.
//!
//! Programs act on a click when the button comes up, some 80 to 100 ms after
//! it went down. On what can only be clicked (a link, a button, an entry of
//! a menu) that wait is for nothing: there the hook keeps the press, and the
//! whole click is made at once. Anything else may be the start of a drag or
//! a selection, and is left alone.
//!
//! What is under the pointer is found out in two steps, as the hook must not
//! ask anything that waits for another program:
//!
//! - whenever the pointer comes to rest, [`watch`], on a thread of its own,
//!   asks: does the user want this here, and is this a button?
//! - when the button goes down, [`fits`] compares that with what Windows
//!   knows at that moment: the window, its title, the shape of the pointer.
//!
//! If the answer is not there yet, or the two do not go together, the click
//! is an ordinary one.

use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use mouseflick_core::engine::WindowInfo;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_HyperlinkControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_SplitButtonControlTypeId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_MENU, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GA_ROOT, GetAncestor, GetClassNameW, GetCursorInfo, HTCLOSE, HTHELP,
    HTMAXBUTTON, HTMINBUTTON, IDC_HAND, InternalGetWindowText, LoadCursorW, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_NCHITTEST, WindowFromPoint,
};

use crate::desktop;
use crate::signal::Signal;

/// Whether a window is one where such clicks are wanted.
pub type Rule = Box<dyn Fn(&WindowInfo) -> bool + Send>;

static RULE: Mutex<Option<Rule>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
/// The pointer Windows shows over a link.
static HAND: AtomicIsize = AtomicIsize::new(0);

/// The [`mark`] of the window the pointer last came to rest on, if such
/// clicks are wanted there; otherwise 0.
static WANTED: AtomicU64 = AtomicU64::new(0);
/// Where it rested, if on a button; otherwise [`NOWHERE`].
static SPOT: AtomicU64 = AtomicU64::new(NOWHERE);
const NOWHERE: u64 = pack(i32::MIN, i32::MIN);

/// The pointer moved, or what is under it may have changed.
static STIRRED: AtomicBool = AtomicBool::new(false);
static WAKE: LazyLock<Signal> = LazyLock::new(|| Signal::new().expect("Windows is out of handles"));

/// Make clicks at once where `rule` says so; `None` turns it off.
pub fn configure(rule: Option<Rule>) {
    let on = rule.is_some();
    *RULE.lock().unwrap_or_else(PoisonError::into_inner) = rule;
    // SAFETY: a shared cursor of Windows' own, which is never freed.
    let hand = unsafe { LoadCursorW(None, IDC_HAND) }.unwrap_or_default();
    HAND.store(hand.0 as isize, Relaxed);
    WANTED.store(0, Relaxed);
    SPOT.store(NOWHERE, Relaxed);
    // Made here if it was not yet: the hook only ever raises it.
    LazyLock::force(&WAKE);
    ON.store(on, Release);
    stir();
}

const fn pack(x: i32, y: i32) -> u64 {
    (x as u32 as u64) << 32 | y as u32 as u64
}

/// A hand that clicks is not perfectly still.
fn is_near(spot: u64, x: i32, y: i32) -> bool {
    let (at_x, at_y) = ((spot >> 32) as u32 as i32, spot as u32 as i32);
    at_x.abs_diff(x) <= 2 && at_y.abs_diff(y) <= 2
}

/// Stands for a window with the title it has now, never 0. A browser shows
/// another page in the same window, and the rule may not want it there.
fn mark(window: isize) -> u64 {
    let mut title = [0u16; 256];
    // SAFETY: writes at most `title.len()` units, and asks the window
    // manager, not the window's program.
    let len = unsafe { InternalGetWindowText(HWND(window as *mut _), &mut title) }.max(0) as usize;
    let units = title[..len.min(title.len())].iter().map(|&unit| u64::from(unit));
    // FNV-1a.
    let hash = [window as u64].into_iter().chain(units);
    hash.fold(0xCBF2_9CE4_8422_2325, |h: u64, n| (h ^ n).wrapping_mul(0x100_0000_01B3)) | 1
}

// ---------------------------------------------------------------------------
// For the hook
// ---------------------------------------------------------------------------

/// Have what is under the pointer looked at again once it rests.
pub(crate) fn stir() {
    if ON.load(Relaxed) && !STIRRED.swap(true, AcqRel) {
        WAKE.raise();
    }
}

/// Whether the left button, which just went down at this point, is to click
/// at once. Nothing in here waits for another program.
pub(crate) fn fits(x: i32, y: i32) -> bool {
    // With another button held, this is part of something else. Alt is for
    // the user to say: this one is to be dragged.
    const HELD: [u16; 4] = [VK_LBUTTON.0, VK_RBUTTON.0, VK_MBUTTON.0, VK_MENU.0];
    // SAFETY: a plain query; the high bit means "down".
    if !ON.load(Acquire) || HELD.iter().any(|&key| unsafe { GetAsyncKeyState(key.into()) } < 0) {
        return false;
    }
    let mut cursor = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: writes the one structure, whose size is set.
    let known = unsafe { GetCursorInfo(&mut cursor) }.is_ok();
    // Hidden, as in games, or not there, as with a finger on the screen.
    if !known || cursor.flags != CURSOR_SHOWING {
        return false;
    }
    let window = desktop::window_at(x, y);
    if is_menu(window) {
        return true;
    }
    let is_hand = cursor.hCursor.0 as isize == HAND.load(Relaxed);
    (is_hand || is_near(SPOT.load(Acquire), x, y)) && WANTED.load(Acquire) == mark(window)
}

/// Whether this is an open menu: a window of its own, all of it entries.
fn is_menu(window: isize) -> bool {
    let mut class = [0u16; 8];
    // SAFETY: writes at most `class.len()` units; classes are known to the
    // window manager.
    let len = unsafe { GetClassNameW(HWND(window as *mut _), &mut class) }.max(0) as usize;
    class[..len.min(class.len())].iter().copied().eq("#32768".encode_utf16())
}

// ---------------------------------------------------------------------------
// The thread that asks
// ---------------------------------------------------------------------------

/// The pointer has come to rest when it has not moved for this long.
const REST: Duration = Duration::from_millis(30);
/// How long a program may take to say what is at a point of its window.
const ANSWER_MS: u32 = 50;

/// Look at what the pointer comes to rest on, for good.
pub fn watch() {
    let mut automation = None;
    loop {
        if !STIRRED.load(Acquire) {
            WAKE.wait(None);
            continue;
        }
        while STIRRED.swap(false, AcqRel) {
            std::thread::sleep(REST);
        }
        if ON.load(Acquire) {
            look(&mut automation);
        }
    }
}

fn look(automation: &mut Option<IUIAutomation>) {
    let Some((x, y)) = desktop::pointer() else { return };
    let at = POINT { x, y };
    // SAFETY: plain queries. They may wait for the program, which is why
    // they are made here.
    let (control, root) = unsafe {
        let control = WindowFromPoint(at);
        (control, GetAncestor(control, GA_ROOT))
    };
    let window = desktop::window_at(x, y);
    // Before the title is read: should it change in between, the mark is
    // that of the old one and will not fit.
    let mark = mark(window);
    // The hook only has `window`. If that is not what gets the click (an
    // overlay with holes), there is no telling what does.
    let wanted = window != 0 && root.0 as isize == window && {
        let info = desktop::window_info(window);
        RULE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|rule| rule(&info))
    };
    WANTED.store(if wanted { mark } else { 0 }, Release);
    let is_button = wanted && {
        let class = class_of(control);
        is_button_class(&class)
            || is_caption_button(control, at)
            || (is_modern(&class) && is_modern_button(automation, at))
    };
    SPOT.store(if is_button { pack(x, y) } else { NOWHERE }, Release);
}

fn class_of(window: HWND) -> String {
    let mut class = [0u16; 256];
    // SAFETY: writes at most `class.len()` units.
    let len = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    String::from_utf16_lossy(&class[..len.min(class.len())])
}

/// Controls that are all buttons: those of Windows, toolbars, the parts of
/// the old taskbar, and those other toolkits call buttons.
fn is_button_class(class: &str) -> bool {
    ["ToolbarWindow32", "MSTaskListWClass", "TrayClockWClass"].contains(&class)
        || class.to_ascii_uppercase().contains("BUTTON")
}

/// Windows drawn by the modern interface of Windows itself, which have no
/// windows for their controls. Not browsers: asked about a control, they
/// would turn on their support for screen readers, and get slower.
fn is_modern(class: &str) -> bool {
    class == "Shell_TrayWnd"
        || ["Windows.UI.", "Microsoft.UI.", "ApplicationFrame", "Xaml"].iter().any(|c| class.starts_with(c))
}

/// Minimize, maximize, close or help, in the title bar.
fn is_caption_button(window: HWND, at: POINT) -> bool {
    let point = (at.y as u32 & 0xFFFF) << 16 | (at.x as u32 & 0xFFFF);
    let mut part = 0;
    // SAFETY: the message only asks, and carries no pointers; `part` outlives
    // the call. A window that hangs is given up.
    let answered = unsafe {
        let point = LPARAM(point as i32 as isize);
        SendMessageTimeoutW(
            window,
            WM_NCHITTEST,
            WPARAM(0),
            point,
            SMTO_ABORTIFHUNG,
            ANSWER_MS,
            Some(&mut part),
        )
    };
    answered.0 != 0 && [HTMINBUTTON, HTMAXBUTTON, HTCLOSE, HTHELP].contains(&(part as u32))
}

fn is_modern_button(automation: &mut Option<IUIAutomation>, at: POINT) -> bool {
    if automation.is_none() {
        // SAFETY: COM stays ready on this thread for good; the object is
        // used on it only.
        *automation = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
        };
    }
    let Some(automation) = automation else { return false };
    // SAFETY: calls on objects that live as long.
    let kind = unsafe { automation.ElementFromPoint(at).and_then(|element| element.CurrentControlType()) };
    kind.is_ok_and(|kind| {
        [
            UIA_ButtonControlTypeId,
            UIA_SplitButtonControlTypeId,
            UIA_HyperlinkControlTypeId,
            UIA_MenuItemControlTypeId,
            UIA_CheckBoxControlTypeId,
            UIA_RadioButtonControlTypeId,
        ]
        .contains(&kind)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_is_a_few_pixels_wide() {
        // Left of and above the main monitor, coordinates are negative.
        for (x, y) in [(100, 200), (-1, -1), (-1920, 40), (0, 0)] {
            let spot = pack(x, y);
            assert!(is_near(spot, x, y) && is_near(spot, x - 2, y + 2));
            assert!(!is_near(spot, x + 3, y) && !is_near(spot, x, y - 3));
            assert!(!is_near(NOWHERE, x, y));
        }
    }

    #[test]
    fn classes_of_buttons() {
        for class in ["Button", "ToolbarWindow32", "TMyBitButton", "TrayShowDesktopButtonWClass"] {
            assert!(is_button_class(class), "{class}");
        }
        for class in ["Edit", "SysListView32", "Chrome_RenderWidgetHostHWND", ""] {
            assert!(!is_button_class(class) && !is_modern(class), "{class}");
        }
        assert!(is_modern("Windows.UI.Core.CoreWindow"));
    }

    #[test]
    fn off_until_configured() {
        assert!(!fits(0, 0));
        assert!(!is_menu(0) && mark(0) != 0);
    }
}
