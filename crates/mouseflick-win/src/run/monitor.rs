//! The monitors, and moving windows between them.

use mouseflick_core::geometry::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{MONITORINFOF_PRIMARY, SW_MAXIMIZE, SW_RESTORE};
use windows::core::BOOL;

use super::mouse;
use super::window::{self, Bounds};

const NO_MONITOR: &str = "cannot tell which monitor the window is on";

pub(super) struct Monitor {
    handle: HMONITOR,
    whole: Rect,
    /// The screen without the taskbar.
    pub work: Rect,
    primary: bool,
}

impl Monitor {
    fn new(handle: HMONITOR) -> Option<Monitor> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` has its size set.
        unsafe { GetMonitorInfoW(handle, &mut info) }.as_bool().then(|| Monitor {
            handle,
            whole: window::rect(info.rcMonitor),
            work: window::rect(info.rcWork),
            primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }

    /// The monitor that shows most of `hwnd`, or the nearest one.
    pub fn showing(hwnd: HWND) -> Result<Monitor, String> {
        // SAFETY: a plain query.
        let handle = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        Monitor::new(handle).ok_or_else(|| NO_MONITOR.into())
    }

    fn all() -> Vec<Monitor> {
        unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
            // SAFETY: the `Vec` below, which nothing else uses meanwhile.
            unsafe { &mut *(list.0 as *mut Vec<Monitor>) }.extend(Monitor::new(handle));
            true.into()
        }
        let mut list: Vec<Monitor> = Vec::new();
        // SAFETY: `list` outlives the call, and `collect` takes it for what it
        // is. On failure the list is just shorter.
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut list as isize)) };
        list
    }

    /// `rect` as window placements have it: from the corner of the work area,
    /// not of the screen.
    pub fn in_workspace(&self, rect: Rect) -> Rect {
        let (x, y) = (self.work.left - self.whole.left, self.work.top - self.whole.top);
        Rect::new(rect.left - x, rect.top - y, rect.right - x, rect.bottom - y)
    }

    /// Pixels per inch; 96 is 100 % scaling. Unlike the DPI of a window, this
    /// is right for windows that know nothing of DPI too.
    pub fn dpi(&self) -> u32 {
        let (mut x, mut y) = (96, 96);
        // SAFETY: writes the two numbers; if it fails they stay as they are.
        let _ = unsafe { GetDpiForMonitor(self.handle, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
        x
    }
}

/// Which monitor to move to.
#[derive(Debug, Clone, Copy)]
pub(super) enum Step {
    Next,
    Previous,
    Primary,
}

impl Step {
    /// Where to go from monitor `current` of `count`, wrapping around; `None`
    /// to stay.
    fn from(self, current: usize, count: usize, primary: Option<usize>) -> Option<usize> {
        let to = match self {
            Step::Next => (current + 1) % count,
            Step::Previous => (current + count - 1) % count,
            Step::Primary => primary?,
        };
        (to != current).then_some(to)
    }
}

/// Move a window to another monitor, to the same place on it, smaller if it
/// does not fit. A maximized window stays maximized, a minimized one is left
/// alone. `take_pointer`: the pointer goes along.
pub(super) fn move_window(hwnd: HWND, step: Step, take_pointer: bool) -> Result<(), String> {
    if window::is_minimized(hwnd) {
        return Ok(());
    }
    let monitors = Monitor::all();
    let current = Monitor::showing(hwnd)?.handle;
    let from = monitors.iter().position(|m| m.handle == current).ok_or(NO_MONITOR)?;
    let primary = monitors.iter().position(|m| m.primary);
    let Some(to) = step.from(from, monitors.len(), primary) else { return Ok(()) };
    let (from, to) = (&monitors[from], &monitors[to]);

    let maximized = window::is_maximized(hwnd);
    if maximized {
        window::show(hwnd, SW_RESTORE);
    }
    let mut bounds = Bounds::of(hwnd)?;
    let place = relative_place(bounds.frame, from.work);
    if from.dpi() != to.dpi() {
        // Go there first, so that the window rescales itself; then size it.
        let corner = bounds.window_for(Rect::sized(to.work.left, to.work.top, 0, 0));
        window::move_to(hwnd, corner.left, corner.top)?;
        bounds = Bounds::of(hwnd)?;
    }
    let goal = place_in(to.work, place, bounds.frame.width(), bounds.frame.height());
    window::set_rect(hwnd, bounds.window_for(goal))?;
    if maximized {
        window::show(hwnd, SW_MAXIMIZE);
    }
    if take_pointer {
        let window = Bounds::of(hwnd)?.window;
        mouse::move_to(window.left + window.width() / 2, window.top + window.height() / 2)?;
    }
    Ok(())
}

/// Where `frame` is in `work`, across and down: 0 at the left or top edge, 1
/// at the right or bottom one. 0 if there is no room to move.
fn relative_place(frame: Rect, work: Rect) -> (f64, f64) {
    let share = |offset: i32, room: i32| {
        if room <= 0 { 0.0 } else { (f64::from(offset) / f64::from(room)).clamp(0.0, 1.0) }
    };
    (
        share(frame.left - work.left, work.width() - frame.width()),
        share(frame.top - work.top, work.height() - frame.height()),
    )
}

/// A frame of this size at `place` (see [`relative_place`]) in `work`, cut
/// down to fit.
fn place_in(work: Rect, place: (f64, f64), width: i32, height: i32) -> Rect {
    let width = width.clamp(1, work.width().max(1));
    let height = height.clamp(1, work.height().max(1));
    let offset = |room: i32, share: f64| (f64::from(room.max(0)) * share).round() as i32;
    let left = work.left + offset(work.width() - width, place.0);
    let top = work.top + offset(work.height() - height, place.1);
    Rect::sized(left, top, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Rect = Rect::new(0, 0, 1920, 1040);
    const RIGHT: Rect = Rect::new(1920, -200, 4480, 1200);

    #[test]
    fn steps_wrap_around() {
        assert_eq!(Step::Next.from(0, 3, Some(1)), Some(1));
        assert_eq!(Step::Next.from(2, 3, Some(1)), Some(0));
        assert_eq!(Step::Previous.from(0, 3, Some(1)), Some(2));
        assert_eq!(Step::Primary.from(2, 3, Some(1)), Some(1));
        // Nowhere else to go.
        assert_eq!(Step::Primary.from(1, 3, Some(1)), None);
        assert_eq!(Step::Primary.from(0, 2, None), None);
        assert_eq!(Step::Next.from(0, 1, Some(0)), None);
        assert_eq!(Step::Previous.from(0, 1, Some(0)), None);
    }

    fn moved(frame: Rect, from: Rect, to: Rect) -> Rect {
        place_in(to, relative_place(frame, from), frame.width(), frame.height())
    }

    #[test]
    fn windows_keep_their_place() {
        let centred = Rect::sized(560, 220, 800, 600);
        assert_eq!(moved(centred, LEFT, RIGHT), Rect::sized(1920 + 880, -200 + 400, 800, 600));
        let in_the_corner = Rect::sized(1120, 440, 800, 600);
        assert_eq!(moved(in_the_corner, LEFT, RIGHT), Rect::new(4480 - 800, 1200 - 600, 4480, 1200));
        let partly_off_screen = Rect::sized(-30, -10, 800, 600);
        assert_eq!(moved(partly_off_screen, LEFT, RIGHT), Rect::sized(1920, -200, 800, 600));
    }

    #[test]
    fn windows_shrink_to_fit() {
        assert_eq!(moved(Rect::sized(1950, -100, 2400, 1300), RIGHT, LEFT), LEFT);
        // As wide as its own screen: goes to the left.
        assert_eq!(moved(Rect::sized(0, 0, 1920, 500), LEFT, RIGHT).left, RIGHT.left);
        assert_eq!(place_in(Rect::new(5, 5, 5, 5), (0.5, 0.5), 100, 100), Rect::sized(5, 5, 1, 1));
    }

    #[test]
    fn one_monitor_is_the_primary() {
        let monitors = Monitor::all();
        assert_eq!(monitors.iter().filter(|m| m.primary).count(), 1);
        assert!(monitors.iter().all(|m| !m.work.is_empty() && m.dpi() >= 96));
    }
}
