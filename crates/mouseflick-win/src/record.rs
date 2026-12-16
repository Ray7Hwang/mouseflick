//! Recording a key combination, for the settings window.
//!
//! A keyboard hook, installed only while recording: it sees the keys before
//! Windows acts on them, so that `Win+D` can be recorded without showing the
//! desktop, and `Alt+F4` without closing the window.

use std::cell::RefCell;

use mouseflick_core::keys::{Chord, Key, MODIFIERS, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::window;

const ESCAPE: u16 = 0x1B;

/// What has been pressed so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pressed {
    /// Only these modifiers, for showing: `Ctrl+Shift+`.
    Held(String),
    /// The whole combination. Recording is over.
    Chord(String),
    /// Escape alone. Recording is over.
    Cancelled,
}

type Listener = Box<dyn FnMut(Pressed)>;

#[derive(Default)]
struct Recorder {
    hook: Option<HHOOK>,
    listener: Option<Listener>,
    keys: Keys,
}

/// The keys kept from Windows while recording.
#[derive(Debug, Default)]
struct Keys {
    /// Modifiers held, in the order they are written.
    held: Vec<u16>,
    /// Every key whose press was kept: its release is kept, too.
    kept: Vec<u16>,
    over: bool,
}

impl Keys {
    /// Take a key in. Returns whether to keep it from Windows, and what to
    /// tell the listener.
    fn take(&mut self, vk: u16, down: bool) -> (bool, Option<Pressed>) {
        if !down {
            let kept = self.kept.iter().position(|&k| k == vk).map(|i| self.kept.swap_remove(i)).is_some();
            if let Some(m) = modifier(vk)
                && kept
                && !self.over
            {
                self.held.retain(|&h| h != m);
                return (true, Some(Pressed::Held(self.held_text())));
            }
            return (kept, None);
        }
        if self.over {
            return (self.kept.contains(&vk), None);
        }
        let repeated = self.kept.contains(&vk);
        if !repeated {
            self.kept.push(vk);
        }
        if let Some(m) = modifier(vk) {
            if !self.held.contains(&m) {
                self.held.push(m);
                self.held.sort_by_key(|m| MODIFIERS.iter().position(|o| o == m));
            }
            return (true, (!repeated).then(|| Pressed::Held(self.held_text())));
        }
        self.over = true;
        if vk == ESCAPE && self.held.is_empty() {
            return (true, Some(Pressed::Cancelled));
        }
        let chord = Chord { mods: self.held.clone(), key: Key::Vk(vk) };
        (true, Some(Pressed::Chord(chord.to_string())))
    }

    fn held_text(&self) -> String {
        self.held.iter().map(|&m| format!("{}+", mouseflick_core::keys::key_name(Key::Vk(m)))).collect()
    }
}

/// The modifier a key is, left and right being the same.
fn modifier(vk: u16) -> Option<u16> {
    match vk {
        0x10 | 0xA0 | 0xA1 => Some(VK_SHIFT),
        0x11 | 0xA2 | 0xA3 => Some(VK_CONTROL),
        0x12 | 0xA4 | 0xA5 => Some(VK_MENU),
        0x5B | 0x5C => Some(VK_LWIN),
        _ => None,
    }
}

thread_local! {
    static RECORDER: RefCell<Recorder> = RefCell::default();
}

/// Record the next combination. `listener` is called on this thread, which
/// must have a message loop. `false` if Windows would not have it.
pub fn start(listener: impl FnMut(Pressed) + 'static) -> bool {
    stop();
    // SAFETY: the hook runs on this thread and is removed by `stop`.
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), None, 0) };
    let Ok(hook) = hook else { return false };
    RECORDER.with_borrow_mut(|r| {
        *r = Recorder { hook: Some(hook), listener: Some(Box::new(listener)), keys: Keys::default() };
    });
    true
}

/// Stop recording at once.
pub fn stop() {
    let hook = RECORDER.with_borrow_mut(|r| {
        r.listener = None;
        r.hook.take()
    });
    if let Some(hook) = hook {
        // SAFETY: installed by `start` and removed once.
        let _ = unsafe { UnhookWindowsHookEx(hook) };
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: handed on as it came; this also covers codes that are none of
    // our business.
    let pass = || unsafe { CallNextHookEx(None, code, wparam, lparam) };
    if code != HC_ACTION as i32 {
        return pass();
    }
    if !window::is_in_front() {
        // The user went on to something else, perhaps with Ctrl+Alt+Del,
        // after which no release would come.
        if let Some(mut listener) = RECORDER.with_borrow_mut(|r| r.listener.take()) {
            listener(Pressed::Cancelled);
        }
        stop();
        return pass();
    }
    // SAFETY: with this code Windows passes a KBDLLHOOKSTRUCT.
    let key = unsafe { *(lparam.0 as *const KBDLLHOOKSTRUCT) };
    let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let (keep, news, done) = RECORDER.with_borrow_mut(|r| {
        let (keep, news) = r.keys.take(key.vkCode as u16, down);
        // Once over, stay until every key kept was let go: a release Windows
        // sees without its press would be odd, if harmless.
        (keep, news, r.keys.over && r.keys.kept.is_empty())
    });
    if let Some(news) = news
        && let Some(mut listener) = RECORDER.with_borrow_mut(|r| r.listener.take())
    {
        let over = !matches!(news, Pressed::Held(_));
        listener(news);
        // Unless it started or stopped recording itself.
        RECORDER.with_borrow_mut(|r| {
            if !over && r.hook.is_some() && r.listener.is_none() {
                r.listener = Some(listener);
            }
        });
    }
    if done {
        stop();
    }
    if keep { LRESULT(1) } else { pass() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination() {
        let mut keys = Keys::default();
        assert_eq!(keys.take(0xA0, true), (true, Some(Pressed::Held("Shift+".into()))));
        assert_eq!(keys.take(0xA2, true), (true, Some(Pressed::Held("Ctrl+Shift+".into()))));
        assert_eq!(keys.take(0xA2, true), (true, None), "held down, it repeats");
        assert_eq!(keys.take(0x54, true), (true, Some(Pressed::Chord("Ctrl+Shift+T".into()))));
        // The releases are kept as well, and nothing else.
        assert_eq!(keys.take(0x54, false), (true, None));
        assert_eq!(keys.take(0x55, true), (false, None));
        assert_eq!(keys.take(0xA2, false), (true, None));
        assert_eq!(keys.take(0xA0, false), (true, None));
        assert!(keys.kept.is_empty());
    }

    #[test]
    fn escape_cancels_unless_combined() {
        assert_eq!(Keys::default().take(ESCAPE, true).1, Some(Pressed::Cancelled));
        let mut keys = Keys::default();
        keys.take(0xA2, true);
        assert_eq!(keys.take(ESCAPE, true).1, Some(Pressed::Chord("Ctrl+Esc".into())));
    }

    #[test]
    fn keys_held_before_are_let_go_unseen() {
        // The Enter that pressed the button.
        assert_eq!(Keys::default().take(0x0D, false), (false, None));
    }
}
