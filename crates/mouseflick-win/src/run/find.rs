//! Finding windows by class and title, to activate or send messages to.

use std::ffi::c_void;
use std::thread;
use std::time::{Duration, Instant};

use mouseflick_core::glob::Pattern;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, PostMessageW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, WS_EX_NOACTIVATE,
};
use windows::core::BOOL;

use super::{Target, last_error, reason, window};

/// The longest time [`activate`] waits for a window.
const MAX_WAIT_MS: u32 = 120_000;
/// How long a window may take to handle a message.
const ANSWER_MS: u32 = 5000;

/// How a class or title is compared.
enum Text {
    Any,
    /// The same but for case; kept in lower case.
    Exact(String),
    Pattern(Pattern),
}

impl Text {
    fn new(source: &str, pattern: bool) -> Text {
        match source {
            "" => Text::Any,
            _ if pattern => Text::Pattern(Pattern::new(source)),
            _ => Text::Exact(source.to_lowercase()),
        }
    }

    fn matches(&self, text: &str) -> bool {
        match self {
            Text::Any => true,
            Text::Exact(exact) => text.to_lowercase() == *exact,
            Text::Pattern(pattern) => pattern.matches(text),
        }
    }
}

/// The class and title of the window wanted. Both must match.
pub(super) struct Wanted {
    class: Text,
    title: Text,
}

impl Wanted {
    /// An empty `class` or `title` matches any. `pattern`: they are wildcard
    /// patterns rather than plain text.
    pub fn new(class: &str, title: &str, pattern: bool) -> Wanted {
        Wanted { class: Text::new(class, pattern), title: Text::new(title, pattern) }
    }

    /// Neither class nor title was given.
    fn is_any(&self) -> bool {
        matches!((&self.class, &self.title), (Text::Any, Text::Any))
    }

    /// `title` is only read if the class matches.
    fn matches(&self, class: &str, title: impl FnOnce() -> String) -> bool {
        self.class.matches(class) && self.title.matches(&title())
    }

    /// The front-most such window among those that pass `filter`.
    fn find(&self, filter: fn(HWND) -> bool) -> Option<HWND> {
        all_windows()
            .into_iter()
            .find(|&hwnd| filter(hwnd) && self.matches(&class_of(hwnd), || title_of(hwnd)))
    }
}

/// Bring the wanted window to the front and make it the target. Waits for it
/// to appear, up to `wait_ms`.
pub(super) fn activate(wanted: &Wanted, wait_ms: u32, target: &mut Target) -> Result<(), String> {
    if wanted.is_any() {
        return Err("no window class or title".into());
    }
    let deadline = Instant::now() + Duration::from_millis(wait_ms.min(MAX_WAIT_MS).into());
    let hwnd = loop {
        if let Some(hwnd) = wanted.find(|hwnd| is_visible(hwnd) && !window::has_style(hwnd, WS_EX_NOACTIVATE))
        {
            break hwnd;
        }
        if Instant::now() >= deadline {
            return Err("no such window".into());
        }
        thread::sleep(Duration::from_millis(10));
    };
    if window::is_minimized(hwnd) && !window::answers(hwnd) {
        return Err(window::NO_ANSWER.into());
    }
    window::unminimize(hwnd);
    window::bring_to_front(hwnd);
    target.window = hwnd.0 as isize;
    Ok(())
}

/// A window message, as the user wrote it.
pub(super) struct Message {
    /// Don't wait for the window to handle it.
    pub post: bool,
    pub msg: u32,
    pub wparam: i64,
    pub lparam: i64,
}

/// Send `message` to the wanted window, or to the target if none is named.
pub(super) fn send_message(wanted: &Wanted, message: &Message, target: &Target) -> Result<(), String> {
    let hwnd = if wanted.is_any() {
        window::of(target)?
    } else {
        // Hidden windows take messages too, but one in sight goes first.
        wanted.find(is_visible).or_else(|| wanted.find(|_| true)).ok_or("no such window")?
    };
    let (msg, wparam, lparam) =
        (message.msg, WPARAM(message.wparam as usize), LPARAM(message.lparam as isize));
    if message.post {
        // SAFETY: plain values; what they mean is up to the window.
        return unsafe { PostMessageW(Some(hwnd), msg, wparam, lparam) }.map_err(reason);
    }
    // SAFETY: as above.
    let answered =
        unsafe { SendMessageTimeoutW(hwnd, msg, wparam, lparam, SMTO_ABORTIFHUNG, ANSWER_MS, None) };
    if answered.0 == 0 { Err(format!("the window did not answer: {}", last_error())) } else { Ok(()) }
}

/// Every top-level window, front to back.
fn all_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: the `Vec` below, which nothing else uses meanwhile.
        unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(hwnd);
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: `list` outlives the call, and `collect` takes it for what it is.
    // On failure the list is just shorter.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut list as isize)) };
    list
}

pub(super) fn class_of(hwnd: HWND) -> String {
    let mut buf = [0; 256];
    // SAFETY: writes at most the size of `buf`.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    text(&buf, len)
}

fn title_of(hwnd: HWND) -> String {
    // SAFETY: a plain query.
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    let mut buf = vec![0; usize::try_from(len).unwrap_or(0) + 1];
    // SAFETY: writes at most the size of `buf`.
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    text(&buf, len)
}

/// The first `len` units of `buf`; nothing if `len` makes no sense.
fn text(buf: &[u16], len: i32) -> String {
    String::from_utf16_lossy(usize::try_from(len).ok().and_then(|len| buf.get(..len)).unwrap_or_default())
}

/// Shown, and not just kept out of sight as on another virtual desktop.
fn is_visible(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let out = (&raw mut cloaked).cast::<c_void>();
    // SAFETY: plain queries; the first writes one `u32`, or nothing if it fails.
    unsafe {
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, out, size_of::<u32>() as u32);
        IsWindowVisible(hwnd).as_bool() && cloaked == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(wanted: &Wanted, class: &str, title: &str) -> bool {
        wanted.matches(class, || title.to_owned())
    }

    #[test]
    fn plain_text_matches_whole_but_for_case() {
        let notepad = Wanted::new("Notepad", "", false);
        assert!(hit(&notepad, "notepad", "anything"));
        assert!(!hit(&notepad, "Notepad++", "x"));
        let untitled = Wanted::new("", "无标题 - 记事本", false);
        assert!(hit(&untitled, "Notepad", "无标题 - 记事本"));
        assert!(!hit(&untitled, "Notepad", "无标题 - 记事本 2"));
        // A wildcard is nothing special here.
        assert!(!hit(&Wanted::new("", "*", false), "x", "Untitled"));
    }

    #[test]
    fn class_and_title_must_both_match() {
        let video = Wanted::new("Chrome_WidgetWin_1", "*YouTube*", true);
        assert!(hit(&video, "Chrome_WidgetWin_1", "Music - YouTube - Google Chrome"));
        assert!(!hit(&video, "Chrome_WidgetWin_1", "Gmail"));
        assert!(!hit(&video, "MozillaWindowClass", "Music - YouTube"));
        assert!(Wanted::new("", "", true).is_any() && !Wanted::new("x", "", false).is_any());
    }

    #[test]
    fn the_desktop_is_found() {
        assert!(Wanted::new("progman", "", false).find(|_| true).is_some());
    }
}
