//! Sends keys and text to the target window.

use mouseflick_core::keys;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyExW,
    VIRTUAL_KEY, VkKeyScanExW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::plan::{self, Code, KeyEvent};
use super::{Target, guard, send_input, window};
use crate::{desktop, integrity};

/// Windows would drop the keys without a word.
const OUT_OF_REACH: &str = "Windows does not let MouseFlick send keys to the window in front";

const NOT_IN_FRONT: &str = "Windows does not let the window come to the front";

/// Press the keys written as `notation`.
pub(super) fn press(notation: &str, target: &Target) -> Result<(), String> {
    let steps = keys::parse(notation).map_err(|e| e.to_string())?;
    let layout = prepare(target)?;
    send(&plan::keys(&steps, &|c| layout.key_for(c)), layout)
}

pub(super) fn type_text(text: &str, target: &Target) -> Result<(), String> {
    let layout = prepare(target)?;
    send(&plan::text(text), layout)
}

/// Windows lets only the program behind the latest input change the window in
/// front. Releasing a key that does not exist makes that us.
pub(super) fn claim_foreground() {
    const UNASSIGNED: u16 = 0xE8;
    // If it fails, the window in front may stay; the caller finds out.
    let _ = send_input(&[input(UNASSIGNED, 0, KEYEVENTF_KEYUP)]);
}

/// Bring the target window to the front and return the keyboard layout of
/// the window that gets the keys.
fn prepare(target: &Target) -> Result<Layout, String> {
    let mut front = integrity::foreground();
    if target.window != 0 {
        let wanted = window::of(target)?;
        // Right after a switch Windows may still report the old window, so
        // go by what we asked for.
        front = target.window;
        if !window::bring_to_front(wanted) {
            front = integrity::foreground();
            // A dialog of the same program may well keep its place. Keys
            // meant for one program must not land in another.
            if desktop::process_of(front) != desktop::process_of(target.window) {
                return Err(NOT_IN_FRONT.into());
            }
        }
    }
    if integrity::out_of_reach(front) { Err(OUT_OF_REACH.into()) } else { Ok(Layout::in_front()) }
}

fn send(events: &[KeyEvent], layout: Layout) -> Result<(), String> {
    let inputs: Vec<INPUT> = events.iter().map(|&event| layout.input(event)).collect();
    let sent = send_input(&inputs);
    // However that went, no key may stay down.
    let release = |vk| (vk, layout.input(KeyEvent { code: Code::Vk(vk), up: true }));
    guard::settle(plan::pressed(events).into_iter().map(release));
    sent
}

/// A keyboard layout.
#[derive(Clone, Copy)]
struct Layout(HKL);

impl Layout {
    /// The layout of the window in front, or else our own.
    fn in_front() -> Layout {
        // SAFETY: plain queries; thread 0 is this one.
        unsafe {
            let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
            Layout(if layout.0.is_null() { GetKeyboardLayout(0) } else { layout })
        }
    }

    /// The key that types `c`, and the shift state it needs.
    fn key_for(self, c: char) -> Option<(u16, u8)> {
        let unit = u16::try_from(u32::from(c)).ok()?;
        // SAFETY: a plain query.
        unpack(unsafe { VkKeyScanExW(unit, self.0) })
    }

    fn input(self, event: KeyEvent) -> INPUT {
        let up = if event.up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        match event.code {
            Code::Unit(unit) => input(0, unit, up | KEYEVENTF_UNICODE),
            Code::Vk(vk) => {
                // SAFETY: a plain query.
                let scan = unsafe { MapVirtualKeyExW(vk.into(), MAPVK_VK_TO_VSC, Some(self.0)) };
                let extended = if is_extended(vk) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
                input(vk, scan as u16, up | extended)
            }
        }
    }
}

fn input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// The virtual key and shift state in an answer of `VkKeyScan`; `None` if no
/// key types the character.
fn unpack(answer: i16) -> Option<(u16, u8)> {
    let [vk, shift] = answer.to_le_bytes();
    (vk != 0xFF && shift != 0xFF).then_some((vk.into(), shift))
}

/// Keys whose scan code starts with `E0`. Unless told so, programs that read
/// scan codes take Left for the 4 on the number pad, and right Ctrl for left.
fn is_extended(vk: u16) -> bool {
    matches!(
        vk,
        0x03                // Break (Ctrl+Pause)
        | 0x21..=0x28       // PageUp, PageDown, End, Home, arrows
        | 0x2C..=0x2E       // PrintScreen, Insert, Delete
        | 0x5B..=0x5D       // left and right Win, menu key
        | 0x5F              // Sleep
        | 0x6F              // Divide on the number pad
        | 0x90              // NumLock
        | 0xA3 | 0xA5       // right Ctrl, right Alt
        | 0xA6..=0xB7 // browser, volume, media and launch keys
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_keys_are_marked() {
        for vk in [0x21, 0x25, 0x28, 0x2C, 0x2E, 0x5B, 0x5D, 0x6F, 0x90, 0xA3, 0xA5, 0xA6, 0xAD, 0xB3] {
            assert!(is_extended(vk), "{vk:#X}");
        }
        for vk in [0x09, 0x0D, 0x10, 0x11, 0x12, 0x1B, 0x20, 0x41, 0x60, 0x70, 0xA2, 0xA4] {
            assert!(!is_extended(vk), "{vk:#X}");
        }
    }

    #[test]
    fn events_become_inputs() {
        let sent = |code, up| {
            let input = Layout::in_front().input(KeyEvent { code, up });
            // SAFETY: a keyboard event, so `ki` is what is set.
            let ki = unsafe { input.Anonymous.ki };
            (ki.wVk.0, ki.dwFlags)
        };
        assert_eq!(sent(Code::Vk(0x41), false), (0x41, KEYBD_EVENT_FLAGS(0)));
        assert_eq!(sent(Code::Vk(0x25), true), (0x25, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP));
        assert_eq!(sent(Code::Unit(0x4F60), true), (0, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }

    #[test]
    fn layout_answers_unpack() {
        assert_eq!(unpack(0x0141), Some((0x41, 1)));
        assert_eq!(unpack(0x0651), Some((0x51, 6)));
        assert_eq!(unpack(-1), None);
    }
}
