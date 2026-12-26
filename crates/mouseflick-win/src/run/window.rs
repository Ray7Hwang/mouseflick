//! Operations on the target window.

use std::ffi::c_void;

use mouseflick_core::command::WindowOp;
use mouseflick_core::geometry::Rect;
use mouseflick_core::tile::{self, Part};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
    GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsZoomed, PostMessageW,
    SC_CLOSE, SET_WINDOW_POS_FLAGS, SHOW_WINDOW_CMD, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SMTO_ABORTIFHUNG, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
    SetForegroundWindow, SetWindowPlacement, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOWPLACEMENT,
    WINDOWPLACEMENT_FLAGS, WM_NULL, WM_SYSCOMMAND, WS_EX_TOPMOST,
};

use super::monitor::{self, Monitor, Step};
use super::{Target, find, keyboard, reason};

/// The classes of the desktop and the taskbars.
const SHELL_CLASSES: [&str; 4] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

pub(super) fn operate(op: WindowOp, target: &Target, to_edge: bool) -> Result<(), String> {
    let hwnd = of(target)?;
    // A gesture over the desktop or the taskbar must not move or close that.
    if SHELL_CLASSES.contains(&find::class_of(hwnd).as_str()) {
        return Ok(());
    }
    if op != WindowOp::Close && !answers(hwnd) {
        // Sizing it would wait until it does, and every action after with it.
        return Err(NO_ANSWER.into());
    }
    match op {
        WindowOp::Maximize => show(hwnd, SW_MAXIMIZE),
        WindowOp::Minimize => show(hwnd, SW_MINIMIZE),
        WindowOp::Restore => show(hwnd, SW_RESTORE),
        WindowOp::ToggleMaximize => show(hwnd, if is_maximized(hwnd) { SW_RESTORE } else { SW_MAXIMIZE }),
        WindowOp::ToggleTopmost => {
            let after = if has_style(hwnd, WS_EX_TOPMOST) { HWND_NOTOPMOST } else { HWND_TOPMOST };
            set_pos(hwnd, Some(after), Rect::default(), SWP_NOMOVE | SWP_NOSIZE)?;
        }
        WindowOp::Close => {
            // SAFETY: posts plain values, as the close button does.
            unsafe { PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) }
                .map_err(reason)?;
        }
        WindowOp::Tile { part } => tile(hwnd, part, to_edge)?,
        WindowOp::Move { x, y } => {
            if is_maximized(hwnd) {
                unmaximize_to(hwnd, |normal| Rect::sized(x, y, normal.width(), normal.height()))?;
            }
            move_to(hwnd, x, y)?;
        }
        WindowOp::Resize { w, h } => {
            if w <= 0 || h <= 0 {
                return Err("size must be positive".into());
            }
            // A maximized window is sized where it stands: restoring it first
            // would send it back to where it was before.
            let dpi = Monitor::showing(hwnd)?.dpi();
            set_pos(hwnd, None, Rect::sized(0, 0, scale(w, dpi), scale(h, dpi)), SWP_NOMOVE | SWP_NOZORDER)?;
        }
        WindowOp::NextMonitor { mouse } => monitor::move_window(hwnd, Step::Next, mouse)?,
        WindowOp::PrevMonitor { mouse } => monitor::move_window(hwnd, Step::Previous, mouse)?,
        WindowOp::PrimaryMonitor { mouse } => monitor::move_window(hwnd, Step::Primary, mouse)?,
        WindowOp::SpanMonitors => {
            if is_maximized(hwnd) {
                let borders = Bounds::usual(Monitor::showing(hwnd)?.dpi());
                unmaximize_to(hwnd, |_| borders.window_for(all_monitors()))?;
            }
            set_rect(hwnd, Bounds::of(hwnd)?.window_for(all_monitors()))?;
        }
    }
    Ok(())
}

pub(super) const NO_ANSWER: &str = "the window is not responding";

/// Whether the program behind the window sees to its messages.
pub(super) fn answers(hwnd: HWND) -> bool {
    const PATIENCE_MS: u32 = 1000;
    // SAFETY: a message that means nothing; gives up after a while.
    let sent = unsafe {
        SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, PATIENCE_MS, None)
    };
    sent.0 != 0
}

/// Give the window `part` of its screen: from where its left side or top is,
/// or against the side it is nearer to.
fn tile(hwnd: HWND, part: Part, to_edge: bool) -> Result<(), String> {
    let monitor = Monitor::showing(hwnd)?;
    let work = monitor.work;
    // Maximized, it is in the middle: the same as filling the work area.
    let maximized = is_maximized(hwnd);
    unminimize(hwnd);
    let from = if maximized { work } else { Bounds::of(hwnd)?.frame };
    let goal = tile::place(from, work, part, to_edge);
    // Minimized windows can come back maximized.
    if is_maximized(hwnd) {
        unmaximize_to(hwnd, |_| Bounds::usual(monitor.dpi()).window_for(goal))?;
    }
    // Twice: on a screen with another scaling, the window resizes itself and
    // its borders change.
    for _ in 0..2 {
        let bounds = Bounds::of(hwnd)?;
        if bounds.frame == goal {
            return Ok(());
        }
        set_rect(hwnd, bounds.window_for(goal))?;
    }
    // It may not go that small: then keep it on the screen at least.
    let bounds = Bounds::of(hwnd)?;
    let kept = against_side(goal, bounds.frame, work);
    if kept == bounds.frame { Ok(()) } else { set_rect(hwnd, bounds.window_for(kept)) }
}

/// `frame` moved to the side of `work` that `goal` is against, or where
/// `goal` starts, but all on the screen if it fits.
fn against_side(goal: Rect, frame: Rect, work: Rect) -> Rect {
    let (width, height) = (frame.width(), frame.height());
    let left = if goal.left > work.left && goal.right == work.right {
        goal.right - width
    } else {
        goal.left.min(work.right - width).max(work.left)
    };
    let top = if goal.top > work.top && goal.bottom == work.bottom {
        goal.bottom - height
    } else {
        goal.top.min(work.bottom - height).max(work.top)
    };
    Rect::sized(left, top, width, height)
}

/// The window commands act on.
pub(super) fn of(target: &Target) -> Result<HWND, String> {
    let hwnd = match target.window {
        // SAFETY: no preconditions.
        0 => unsafe { GetForegroundWindow() },
        window => HWND(window as *mut c_void),
    };
    if hwnd.0.is_null() {
        return Err("there is no target window".into());
    }
    // SAFETY: takes any value.
    if unsafe { IsWindow(Some(hwnd)) }.as_bool() { Ok(hwnd) } else { Err("the target window is gone".into()) }
}

/// Put a window in front, so that it gets the keys. `false` if Windows keeps
/// another one there.
pub(super) fn bring_to_front(hwnd: HWND) -> bool {
    // SAFETY: plain calls, which just fail for a window that is gone. The
    // thread attached is detached again.
    unsafe {
        if GetForegroundWindow() == hwnd {
            return true;
        }
        keyboard::claim_foreground();
        if SetForegroundWindow(hwnd).as_bool() {
            return true;
        }
        // Windows may still allow it to the thread that has the keyboard.
        let ours = GetCurrentThreadId();
        let theirs = GetWindowThreadProcessId(GetForegroundWindow(), None);
        if theirs == 0 || theirs == ours || !AttachThreadInput(ours, theirs, true).as_bool() {
            return false;
        }
        let done = SetForegroundWindow(hwnd).as_bool();
        let _ = AttachThreadInput(ours, theirs, false);
        done
    }
}

/// Where a window is.
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    /// Its rectangle, as far as Windows is concerned.
    pub window: Rect,
    /// What can be seen of it: without the invisible borders for resizing.
    pub frame: Rect,
}

impl Bounds {
    pub fn of(hwnd: HWND) -> Result<Bounds, String> {
        let (mut window, mut frame) = (RECT::default(), RECT::default());
        // SAFETY: writes one RECT.
        unsafe { GetWindowRect(hwnd, &mut window) }.map_err(reason)?;
        let out = (&raw mut frame).cast::<c_void>();
        // SAFETY: writes one RECT; if it fails, that stays empty.
        let _ = unsafe {
            DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, out, size_of::<RECT>() as u32)
        };
        let (window, frame) = (rect(window), rect(frame));
        Ok(Bounds { window, frame: if frame.is_empty() { window } else { frame } })
    }

    /// The borders that windows usually have at `dpi`. Those of a maximized
    /// window are different, so they don't tell what it will have.
    fn usual(dpi: u32) -> Bounds {
        // SAFETY: no preconditions.
        let metric = |index| unsafe { GetSystemMetricsForDpi(index, dpi) };
        // The line around the window is part of the border, and can be seen.
        let line = (dpi.cast_signed() + 48) / 96;
        let unseen = (metric(SM_CXSIZEFRAME) + metric(SM_CXPADDEDBORDER) - line).max(0);
        Bounds { window: Rect::new(-unseen, 0, unseen, unseen), frame: Rect::default() }
    }

    /// The window rectangle that puts the visible frame at `goal`.
    pub fn window_for(self, goal: Rect) -> Rect {
        Rect {
            left: goal.left + self.window.left - self.frame.left,
            top: goal.top + self.window.top - self.frame.top,
            right: goal.right + self.window.right - self.frame.right,
            bottom: goal.bottom + self.window.bottom - self.frame.bottom,
        }
    }
}

pub(super) fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// The rectangle around every monitor.
fn all_monitors() -> Rect {
    // SAFETY: no preconditions.
    let metric = |index| unsafe { GetSystemMetrics(index) };
    Rect::sized(
        metric(SM_XVIRTUALSCREEN),
        metric(SM_YVIRTUALSCREEN),
        metric(SM_CXVIRTUALSCREEN),
        metric(SM_CYVIRTUALSCREEN),
    )
}

/// `size` at 100 % scaling, in pixels at `dpi`.
fn scale(size: i32, dpi: u32) -> i32 {
    let scaled = i64::from(size) * i64::from(dpi) / 96;
    i32::try_from(scaled).unwrap_or(i32::MAX).max(1)
}

pub(super) fn set_rect(hwnd: HWND, rect: Rect) -> Result<(), String> {
    set_pos(hwnd, None, rect, SWP_NOZORDER)
}

pub(super) fn move_to(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    set_pos(hwnd, None, Rect::sized(x, y, 0, 0), SWP_NOSIZE | SWP_NOZORDER)
}

fn set_pos(hwnd: HWND, after: Option<HWND>, rect: Rect, flags: SET_WINDOW_POS_FLAGS) -> Result<(), String> {
    let flags = flags | SWP_NOACTIVATE;
    // SAFETY: a plain call, which just fails for a window that is gone.
    unsafe { SetWindowPos(hwnd, after, rect.left, rect.top, rect.width(), rect.height(), flags) }
        .map_err(reason)
}

pub(super) fn show(hwnd: HWND, how: SHOW_WINDOW_CMD) {
    // SAFETY: a plain call. Its result only says what the window was before.
    let _ = unsafe { ShowWindow(hwnd, how) };
}

/// Show a minimized window as it was before.
pub(super) fn unminimize(hwnd: HWND) {
    if is_minimized(hwnd) {
        show(hwnd, SW_RESTORE);
    }
}

/// Take a maximized window to where `to` says, given where it was before it
/// was maximized. In one step: restored first and sized after that, it would
/// show up at that place for a moment, and draw its contents twice. It may
/// end up a little off, for the caller to put right.
fn unmaximize_to(hwnd: HWND, to: impl FnOnce(Rect) -> Rect) -> Result<(), String> {
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    // SAFETY: `placement` has its size set.
    if unsafe { GetWindowPlacement(hwnd, &mut placement) }.is_ok() {
        let to = Monitor::showing(hwnd)?.in_workspace(to(rect(placement.rcNormalPosition)));
        placement.rcNormalPosition = RECT { left: to.left, top: to.top, right: to.right, bottom: to.bottom };
        placement.flags = WINDOWPLACEMENT_FLAGS::default();
        placement.showCmd = SW_RESTORE.0.cast_unsigned();
        // SAFETY: a plain call, which just fails for a window that is gone.
        let _ = unsafe { SetWindowPlacement(hwnd, &placement) };
    }
    // Should it not have worked.
    if is_maximized(hwnd) {
        show(hwnd, SW_RESTORE);
    }
    Ok(())
}

pub(super) fn is_minimized(hwnd: HWND) -> bool {
    // SAFETY: a plain query.
    unsafe { IsIconic(hwnd) }.as_bool()
}

pub(super) fn is_maximized(hwnd: HWND) -> bool {
    // SAFETY: a plain query.
    unsafe { IsZoomed(hwnd) }.as_bool()
}

pub(super) fn has_style(hwnd: HWND, style: WINDOW_EX_STYLE) -> bool {
    // SAFETY: a plain query.
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & style.0 != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invisible_borders_stay_outside() {
        let bounds = Bounds { window: Rect::new(93, 100, 907, 707), frame: Rect::new(100, 100, 900, 700) };
        assert_eq!(bounds.window_for(Rect::new(0, 0, 1920, 1080)), Rect::new(-7, 0, 1927, 1087));
        assert_eq!(bounds.window_for(bounds.frame), bounds.window);
    }

    #[test]
    fn usual_borders_are_those_of_a_plain_window() {
        // On Windows 10 and 11: 7 pixels at 100 %, none on top.
        let goal = Rect::new(0, 0, 1920, 1080);
        assert_eq!(Bounds::usual(96).window_for(goal), Rect::new(-7, 0, 1927, 1087));
        assert_eq!(Bounds::usual(144).window_for(goal), Rect::new(-9, 0, 1929, 1089));
    }

    #[test]
    fn windows_that_stay_too_big_keep_to_their_side() {
        let work = Rect::new(0, 0, 3000, 1000);
        let (left, right) = (Rect::new(0, 0, 1000, 1000), Rect::new(2000, 0, 3000, 1000));
        assert_eq!(against_side(right, Rect::new(2000, 0, 3200, 1000), work), Rect::new(1800, 0, 3000, 1000));
        assert_eq!(against_side(left, Rect::new(0, 0, 1200, 1000), work), Rect::new(0, 0, 1200, 1000));
        let portrait = Rect::new(0, 0, 1000, 3000);
        let bottom = Rect::new(0, 2000, 1000, 3000);
        assert_eq!(
            against_side(bottom, Rect::new(0, 2000, 1000, 3100), portrait),
            Rect::new(0, 1900, 1000, 3000)
        );
        // From the middle: it stays there, or comes back on the screen.
        let middle = Rect::new(500, 0, 1500, 1000);
        assert_eq!(against_side(middle, Rect::new(500, 0, 1700, 1000), work), Rect::new(500, 0, 1700, 1000));
        let late = Rect::new(1900, 0, 2900, 1000);
        assert_eq!(against_side(late, Rect::new(1900, 0, 3100, 1000), work), Rect::new(1800, 0, 3000, 1000));
    }

    #[test]
    fn sizes_follow_the_scaling() {
        assert_eq!(scale(1290, 96), 1290);
        assert_eq!(scale(1290, 144), 1935);
        assert_eq!(scale(i32::MAX, 192), i32::MAX);
    }
}
