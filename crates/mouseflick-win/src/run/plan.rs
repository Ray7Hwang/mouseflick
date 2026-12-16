//! Which key events a key sequence or a text becomes.
//!
//! Nothing here touches the keyboard; [`super::keyboard`] sends the result.

use mouseflick_core::keys::{Key, KeyStep, VK_SHIFT};

const VK_TAB: u16 = 0x09;
const VK_RETURN: u16 = 0x0D;
/// Ctrl, Alt and Win, either side: while one is held, a typed character means
/// its key.
const COMMAND_KEYS: [u16; 8] = [0x11, 0xA2, 0xA3, 0x12, 0xA4, 0xA5, 0x5B, 0x5C];
/// Shift, either side.
const SHIFTS: [u16; 3] = [VK_SHIFT, 0xA0, 0xA1];

/// What a key event presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Code {
    /// A virtual key.
    Vk(u16),
    /// A UTF-16 unit, typed as it is on any keyboard layout.
    Unit(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyEvent {
    pub code: Code,
    pub up: bool,
}

/// The key that types a character on the current layout, and the shift state
/// it needs: bit 0 Shift, bit 1 Ctrl, bit 2 Alt.
pub(super) type KeyFor<'a> = &'a dyn Fn(char) -> Option<(u16, u8)>;

/// The events that play `steps`. Keys left down at the end are released, the
/// last one first.
pub(super) fn keys(steps: &[KeyStep], key_for: KeyFor) -> Vec<KeyEvent> {
    let mut plan = Plan { events: Vec::new(), held: Vec::new(), key_for };
    for (i, step) in steps.iter().enumerate() {
        match *step {
            KeyStep::Down(key) => plan.codes(key).into_iter().for_each(|c| plan.press(c)),
            KeyStep::Up(key) => plan.codes(key).into_iter().for_each(|c| plan.release(c)),
            KeyStep::Tap(key) => plan.codes(key).into_iter().for_each(|c| plan.tap(c)),
            // `\r\n` is one Enter.
            KeyStep::Type('\r') if steps.get(i + 1) == Some(&KeyStep::Type('\n')) => {}
            KeyStep::Type('\r' | '\n') => plan.tap(Code::Vk(VK_RETURN)),
            KeyStep::Type('\t') => plan.tap(Code::Vk(VK_TAB)),
            KeyStep::Type(c) => plan.type_char(c),
        }
    }
    while let Some(&code) = plan.held.last() {
        plan.release(code);
    }
    plan.events
}

/// The events that type `text` whatever the layout; line breaks are Enter,
/// tabs Tab.
pub(super) fn text(text: &str) -> Vec<KeyEvent> {
    let steps: Vec<KeyStep> = text.chars().map(KeyStep::Type).collect();
    keys(&steps, &|_| None)
}

/// The virtual keys `events` press, each once, in order.
pub(super) fn pressed(events: &[KeyEvent]) -> Vec<u16> {
    let mut keys = Vec::new();
    for event in events {
        if let KeyEvent { code: Code::Vk(vk), up: false } = *event
            && !keys.contains(&vk)
        {
            keys.push(vk);
        }
    }
    keys
}

struct Plan<'a> {
    events: Vec<KeyEvent>,
    /// Pressed and not yet released, in order.
    held: Vec<Code>,
    key_for: KeyFor<'a>,
}

impl Plan<'_> {
    fn press(&mut self, code: Code) {
        if !self.held.contains(&code) {
            self.held.push(code);
        }
        self.events.push(KeyEvent { code, up: false });
    }

    fn release(&mut self, code: Code) {
        self.held.retain(|&held| held != code);
        self.events.push(KeyEvent { code, up: true });
    }

    /// Press and release; does not change what is held.
    fn tap(&mut self, code: Code) {
        self.events.extend([false, true].map(|up| KeyEvent { code, up }));
    }

    fn holds(&self, vks: &[u16]) -> bool {
        self.held.iter().any(|code| matches!(code, Code::Vk(vk) if vks.contains(vk)))
    }

    /// What `key` presses: a character that has no key presses its UTF-16
    /// units.
    fn codes(&self, key: Key) -> Vec<Code> {
        match key {
            Key::Vk(vk) => vec![Code::Vk(vk)],
            Key::Char(c) => (self.key_for)(c).map_or_else(|| units(c), |(vk, _)| vec![Code::Vk(vk)]),
        }
    }

    /// Type `c` with its key, and Shift if it needs that; without a key, or
    /// with one that needs more than Shift, as it is. While Ctrl, Alt or Win
    /// is held, press its key alone: `Ctrl` then `C` is Ctrl+C, not
    /// Ctrl+Shift+C.
    fn type_char(&mut self, c: char) {
        match (self.key_for)(c) {
            Some((vk, _)) if self.holds(&COMMAND_KEYS) => self.tap(Code::Vk(vk)),
            Some((vk, 0)) => self.tap(Code::Vk(vk)),
            Some((vk, 1)) if self.holds(&SHIFTS) => self.tap(Code::Vk(vk)),
            Some((vk, 1)) => {
                self.press(Code::Vk(VK_SHIFT));
                self.tap(Code::Vk(vk));
                self.release(Code::Vk(VK_SHIFT));
            }
            _ => units(c).into_iter().for_each(|unit| self.tap(unit)),
        }
    }
}

fn units(c: char) -> Vec<Code> {
    c.encode_utf16(&mut [0; 2]).iter().map(|&unit| Code::Unit(unit)).collect()
}

#[cfg(test)]
mod tests {
    use mouseflick_core::keys;

    use super::*;

    /// Enough of a US layout, with `@` on AltGr as on a German one.
    fn layout(c: char) -> Option<(u16, u8)> {
        match c {
            'a'..='z' => Some((c.to_ascii_uppercase() as u16, 0)),
            'A'..='Z' => Some((c as u16, 1)),
            '0'..='9' | ' ' => Some((c as u16, 0)),
            '!' => Some((0x31, 1)),
            '+' => Some((0xBB, 1)),
            '@' => Some((0x51, 6)),
            _ => None,
        }
    }

    /// Events in short: `+11` presses virtual key 0x11, `-11` releases it,
    /// `u4F60` types a unit.
    fn short(events: &[KeyEvent]) -> String {
        let mut out = Vec::new();
        for event in events {
            match (event.code, event.up) {
                (Code::Vk(vk), false) => out.push(format!("+{vk:X}")),
                (Code::Vk(vk), true) => out.push(format!("-{vk:X}")),
                (Code::Unit(unit), false) => out.push(format!("u{unit:X}")),
                (Code::Unit(_), true) => {}
            }
        }
        out.join(" ")
    }

    fn plan(notation: &str) -> Vec<KeyEvent> {
        super::keys(&keys::parse(notation).unwrap(), &layout)
    }

    fn typed(text: &str) -> String {
        let steps: Vec<KeyStep> = text.chars().map(KeyStep::Type).collect();
        short(&super::keys(&steps, &layout))
    }

    #[test]
    fn chords_press_modifiers_around_the_key() {
        assert_eq!(short(&plan("Ctrl+C")), "+11 +43 -43 -11");
        assert_eq!(short(&plan("Ctrl+Shift+T")), "+11 +10 +54 -54 -10 -11");
        // A character stands for its key, without the Shift it needs.
        assert_eq!(short(&plan("Ctrl++")), "+11 +BB -BB -11");
        assert_eq!(short(&plan("Ctrl+K Ctrl+C")), "+11 +4B -4B -11 +11 +43 -43 -11");
    }

    #[test]
    fn characters_typed_with_a_command_key_held_mean_their_key() {
        assert_eq!(short(&plan("[CTRL_DOWN]C[CTRL_UP]")), "+11 +43 -43 -11");
        assert_eq!(short(&plan("[ALT_DOWN]f[ALT_UP]")), "+12 +46 -46 -12");
        assert_eq!(short(&plan("[WIN_DOWN]D[WIN_UP]")), "+5B +44 -44 -5B");
    }

    #[test]
    fn typed_characters_get_shift_when_they_need_it() {
        assert_eq!(short(&plan("Hi[ENTER]")), "+10 +48 -48 -10 +49 -49 +D -D");
        // Held already: not pressed again.
        assert_eq!(short(&plan("[SHIFT_DOWN]![SHIFT_UP]")), "+10 +31 -31 -10");
    }

    #[test]
    fn characters_without_a_plain_key_are_typed_as_they_are() {
        assert_eq!(typed("é@😀"), "uE9 u40 uD83D uDE00");
        let held = super::keys(&[KeyStep::Down(Key::Char('é'))], &layout);
        assert_eq!(held, [false, true].map(|up| KeyEvent { code: Code::Unit(0xE9), up }));
    }

    #[test]
    fn line_breaks_and_tabs_are_keys() {
        assert_eq!(typed("a\r\nb\tc\n"), "+41 -41 +D -D +42 -42 +9 -9 +43 -43 +D -D");
        assert_eq!(short(&text("A你\r\n\t😀\r")), "u41 u4F60 +D -D +9 -9 uD83D uDE00 +D -D");
        assert!(text("").is_empty());
    }

    #[test]
    fn keys_left_down_are_released_last_one_first() {
        assert_eq!(short(&plan("[CTRL_DOWN][SHIFT_DOWN][F5]")), "+11 +10 +74 -74 -10 -11");
        assert_eq!(short(&plan("[ALT_DOWN][ALT_DOWN][TAB][CTRL_DOWN][ALT_UP]")), "+12 +12 +9 -9 +11 -12 -11");
        // A release on its own is sent all the same.
        assert_eq!(short(&plan("[SHIFT_UP]")), "-10");
    }

    #[test]
    fn every_key_pressed_is_listed_once() {
        assert_eq!(pressed(&plan("Ctrl+Alt+Shift+F")), [0x11, 0x12, 0x10, 0x46]);
        assert_eq!(pressed(&plan("Ctrl+K Ctrl+C")), [0x11, 0x4B, 0x43]);
        // Text has no keys to get stuck, but Enter is one.
        assert_eq!(pressed(&text("héllo\n")), [VK_RETURN]);
    }
}
