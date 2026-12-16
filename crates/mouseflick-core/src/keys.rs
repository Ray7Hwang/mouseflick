//! The notation of the `keys` command.
//!
//! Two forms are accepted:
//! - **chords**, which the settings window writes: `Ctrl+Shift+T`, `F5`, or
//!   several to press one after another, `Ctrl+K Ctrl+C`;
//! - **sequences** compatible with StrokeIt: `[CTRL_DOWN]c[CTRL_UP]`,
//!   `hello[TAB]world`. `[NAME]` taps a key, `[NAME_DOWN]` and `[NAME_UP]`
//!   press and release it, anything else is typed.
//!
//! Keys go by their Windows virtual-key names without `VK_` (`PRIOR`,
//! `VOLUME_UP`) and by everyday ones (`PgUp`, `Esc`), in any case.

use std::fmt;

/// A key on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// A Windows virtual-key code.
    Vk(u16),
    /// The key that types this character on the current keyboard layout, for
    /// characters whose virtual key depends on the layout (`/`, `[`).
    Char(char),
}

/// One step of a key sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStep {
    Down(Key),
    Up(Key),
    /// Press and release.
    Tap(Key),
    /// Type a character; `\n` and `\t` are Enter and Tab. While the sequence
    /// holds Ctrl, Alt or Win, press the character's key instead:
    /// `[CTRL_DOWN]C[CTRL_UP]` is Ctrl+C, not Ctrl+Shift+C.
    Type(char),
}

pub const VK_SHIFT: u16 = 0x10;
pub const VK_CONTROL: u16 = 0x11;
pub const VK_MENU: u16 = 0x12;
pub const VK_LWIN: u16 = 0x5B;

/// The modifiers of a chord, in the order they are written and pressed.
pub const MODIFIERS: [u16; 4] = [VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT];

/// Keys and their names, separated by spaces; the first one is displayed.
/// Letters, digits and F-keys are not listed.
const NAMES: &[(u16, &str)] = &[
    (VK_CONTROL, "Ctrl Control"),
    (VK_MENU, "Alt Menu"),
    (VK_SHIFT, "Shift"),
    (VK_LWIN, "Win LWin"),
    (0x5C, "RWin"),
    (0xA0, "LShift"),
    (0xA1, "RShift"),
    (0xA2, "LCtrl LControl"),
    (0xA3, "RCtrl RControl"),
    (0xA4, "LAlt LMenu"),
    (0xA5, "RAlt RMenu"),
    (0x5D, "Apps"),
    (0x0D, "Enter Return"),
    (0x09, "Tab"),
    (0x1B, "Esc Escape"),
    (0x20, "Space"),
    (0x08, "Backspace Back BkSp"),
    (0x2E, "Delete Del"),
    (0x2D, "Insert Ins"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x21, "PageUp PgUp Prior"),
    (0x22, "PageDown PgDn Next"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2C, "PrintScreen PrtSc PrtScr Snapshot"),
    (0x13, "Pause"),
    (0x14, "CapsLock Capital"),
    (0x90, "NumLock"),
    (0x91, "ScrollLock Scroll"),
    (0x60, "Num0 Numpad0"),
    (0x61, "Num1 Numpad1"),
    (0x62, "Num2 Numpad2"),
    (0x63, "Num3 Numpad3"),
    (0x64, "Num4 Numpad4"),
    (0x65, "Num5 Numpad5"),
    (0x66, "Num6 Numpad6"),
    (0x67, "Num7 Numpad7"),
    (0x68, "Num8 Numpad8"),
    (0x69, "Num9 Numpad9"),
    (0x6A, "Multiply"),
    (0x6B, "Add"),
    (0x6C, "Separator"),
    (0x6D, "Subtract"),
    (0x6E, "Decimal"),
    (0x6F, "Divide"),
    (0xA6, "BrowserBack Browser_Back"),
    (0xA7, "BrowserForward Browser_Forward"),
    (0xA8, "BrowserRefresh Browser_Refresh"),
    (0xA9, "BrowserStop Browser_Stop"),
    (0xAA, "BrowserSearch Browser_Search"),
    (0xAB, "BrowserFavorites Browser_Favorites"),
    (0xAC, "BrowserHome Browser_Home"),
    (0xAD, "VolumeMute Volume_Mute"),
    (0xAE, "VolumeDown Volume_Down"),
    (0xAF, "VolumeUp Volume_Up"),
    (0xB0, "MediaNext Media_Next_Track"),
    (0xB1, "MediaPrev Media_Prev_Track"),
    (0xB2, "MediaStop Media_Stop"),
    (0xB3, "MediaPlayPause Media_Play_Pause"),
    (0xB4, "LaunchMail Launch_Mail"),
    (0xB5, "LaunchMedia Launch_Media_Select"),
    (0xB6, "LaunchApp1 Launch_App1"),
    (0xB7, "LaunchApp2 Launch_App2"),
    (0x5F, "Sleep"),
];

/// The virtual key with this name: a named key, `F1`–`F24`, a letter or a
/// digit.
pub fn vk_for_name(name: &str) -> Option<u16> {
    if let &[c] = name.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return Some(c.to_ascii_uppercase().into());
    }
    if let Some(n) = name.strip_prefix(['F', 'f']).and_then(|n| n.parse::<u16>().ok())
        && (1..=24).contains(&n)
    {
        return Some(0x6F + n);
    }
    let is_named = |names: &str| names.split(' ').any(|n| n.eq_ignore_ascii_case(name));
    NAMES.iter().find(|(_, names)| is_named(names)).map(|&(vk, _)| vk)
}

/// A key's name as written in chords.
pub fn key_name(key: Key) -> String {
    match key {
        Key::Char(c) => c.to_string(),
        Key::Vk(vk @ (0x30..=0x39 | 0x41..=0x5A)) => char::from(vk as u8).to_string(),
        Key::Vk(vk @ 0x70..=0x87) => format!("F{}", vk - 0x6F),
        Key::Vk(vk) => {
            match NAMES.iter().find(|(v, _)| *v == vk).and_then(|(_, names)| names.split(' ').next()) {
                Some(name) => name.to_string(),
                None => format!("VK{vk:02X}"),
            }
        }
    }
}

/// The key a name or a single character stands for.
fn key_for(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    match (vk_for_name(name), chars.next(), chars.next()) {
        (Some(vk), ..) => Some(Key::Vk(vk)),
        (None, Some(c), None) => Some(Key::Char(c)),
        _ => None,
    }
}

/// Place among the [`MODIFIERS`]; `None` for other keys.
fn modifier_rank(vk: u16) -> Option<usize> {
    MODIFIERS.iter().position(|&m| m == vk)
}

/// Why key notation could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    Empty,
    /// No key has this name.
    Unknown(String),
    /// A key other than Ctrl, Alt, Shift or Win before a `+`.
    NotModifier(String),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::Empty => write!(f, "no keys given"),
            KeyError::Unknown(name) => write!(f, "unknown key {name:?}"),
            KeyError::NotModifier(name) => write!(f, "{name:?} is not a modifier (Ctrl, Alt, Shift, Win)"),
        }
    }
}

impl std::error::Error for KeyError {}

/// A key pressed while modifiers are held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    /// Virtual keys of the modifiers, in the order they are pressed.
    pub mods: Vec<u16>,
    pub key: Key,
}

impl Chord {
    /// Parse `Ctrl+Shift+T`, `Alt+F4`, `Ctrl++`, `/`.
    pub fn parse(s: &str) -> Result<Chord, KeyError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(KeyError::Empty);
        }
        let (held, key) = match s.strip_suffix("++") {
            Some(held) => (held, "+"),
            None => s.rsplit_once('+').unwrap_or(("", s)),
        };
        if key.is_empty() {
            return Err(KeyError::Unknown(s.into()));
        }
        let mut mods = Vec::new();
        for name in held.split('+').map(str::trim).filter(|name| !name.is_empty()) {
            let vk = vk_for_name(name).ok_or_else(|| KeyError::Unknown(name.into()))?;
            if modifier_rank(vk).is_none() {
                return Err(KeyError::NotModifier(name.into()));
            }
            if !mods.contains(&vk) {
                mods.push(vk);
            }
        }
        mods.sort_by_key(|&vk| modifier_rank(vk));
        let key = key.trim();
        Ok(Chord { mods, key: key_for(key).ok_or_else(|| KeyError::Unknown(key.into()))? })
    }

    /// The steps that press this chord.
    pub fn steps(&self) -> Vec<KeyStep> {
        let down = self.mods.iter().map(|&vk| KeyStep::Down(Key::Vk(vk)));
        let up = self.mods.iter().rev().map(|&vk| KeyStep::Up(Key::Vk(vk)));
        down.chain([KeyStep::Tap(self.key)]).chain(up).collect()
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &vk in &self.mods {
            write!(f, "{}+", key_name(Key::Vk(vk)))?;
        }
        f.write_str(&key_name(self.key))
    }
}

/// Parse either notation. Text that is neither chords nor has a `[` is an
/// error.
pub fn parse(s: &str) -> Result<Vec<KeyStep>, KeyError> {
    match s.split_whitespace().map(Chord::parse).collect::<Result<Vec<_>, _>>() {
        Ok(chords) if chords.is_empty() => Err(KeyError::Empty),
        Ok(chords) => Ok(chords.iter().flat_map(Chord::steps).collect()),
        Err(_) if s.contains('[') => Ok(parse_sequence(s)),
        Err(e) => Err(e),
    }
}

/// Parse a StrokeIt sequence. Brackets that name no key are typed as they
/// are.
pub fn parse_sequence(s: &str) -> Vec<KeyStep> {
    let mut steps = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let bracket = rest.strip_prefix('[').and_then(|r| r.split_once(']'));
        if let Some((name, after)) = bracket
            && let Some(step) = bracket_step(name)
        {
            steps.push(step);
            rest = after;
        } else {
            steps.push(KeyStep::Type(c));
            rest = &rest[c.len_utf8()..];
        }
    }
    steps
}

/// A whole name wins over a suffix: `VOLUME_UP` taps a key.
fn bracket_step(name: &str) -> Option<KeyStep> {
    let name = name.to_ascii_uppercase();
    let key = |suffix| vk_for_name(name.strip_suffix(suffix)?).map(Key::Vk);
    let tap = key("").map(KeyStep::Tap);
    tap.or_else(|| key("_DOWN").map(KeyStep::Down)).or_else(|| key("_UP").map(KeyStep::Up))
}

/// Write steps as chords if they are chords, else as a StrokeIt sequence.
pub fn to_notation(steps: &[KeyStep]) -> String {
    if let Some(chords) = as_chords(steps) {
        return chords.iter().map(Chord::to_string).collect::<Vec<_>>().join(" ");
    }
    let bracket = |key: Key, suffix: &str| match key {
        Key::Vk(_) => format!("[{}{suffix}]", key_name(key).to_ascii_uppercase()),
        Key::Char(c) => c.to_string(),
    };
    let write = |step: &KeyStep| match *step {
        KeyStep::Down(key) => bracket(key, "_DOWN"),
        KeyStep::Up(key) => bracket(key, "_UP"),
        KeyStep::Tap(key) => bracket(key, ""),
        KeyStep::Type(c) => c.to_string(),
    };
    steps.iter().map(write).collect()
}

/// Read steps as chords: modifiers down, one key, the modifiers up in
/// reverse. `None` if they are anything else.
pub fn as_chords(mut steps: &[KeyStep]) -> Option<Vec<Chord>> {
    let is_modifier = |key: &Key| matches!(key, Key::Vk(vk) if modifier_rank(*vk).is_some());
    let mut chords = Vec::new();
    while !steps.is_empty() {
        let mut mods = Vec::new();
        while let [KeyStep::Down(Key::Vk(vk)), rest @ ..] = steps
            && modifier_rank(*vk).is_some()
        {
            mods.push(*vk);
            steps = rest;
        }
        let key;
        (key, steps) = match steps {
            [KeyStep::Tap(key), rest @ ..] if !is_modifier(key) => (*key, rest),
            [KeyStep::Down(key), KeyStep::Up(up), rest @ ..] if key == up && !is_modifier(key) => {
                (*key, rest)
            }
            // With a modifier held a character means its key. Alone it means
            // itself: `H` as a chord would type `h`.
            [KeyStep::Type(c), rest @ ..] if !mods.is_empty() => (key_for(&c.to_string())?, rest),
            _ => return None,
        };
        for vk in mods.iter().rev() {
            steps = match steps {
                [KeyStep::Up(Key::Vk(up)), rest @ ..] if up == vk => rest,
                _ => return None,
            };
        }
        mods.sort_by_key(|&vk| modifier_rank(vk));
        chords.push(Chord { mods, key });
    }
    (!chords.is_empty()).then_some(chords)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Key = Key::Vk(VK_CONTROL);

    #[test]
    fn chords_parse_and_print() {
        let chord = Chord::parse("shift+Control+t").unwrap();
        assert_eq!(chord, Chord { mods: vec![VK_CONTROL, VK_SHIFT], key: Key::Vk(0x54) });
        for (text, printed) in [
            ("shift+Control+t", "Ctrl+Shift+T"),
            ("alt+f4", "Alt+F4"),
            ("F24", "F24"),
            ("Ctrl++", "Ctrl++"),
            ("Ctrl+/", "Ctrl+/"),
            ("win+pgdn", "Win+PageDown"),
            ("Volume_Up", "VolumeUp"),
            ("é", "é"),
        ] {
            assert_eq!(Chord::parse(text).unwrap().to_string(), printed);
        }
    }

    #[test]
    fn bad_chords_say_why() {
        assert_eq!(Chord::parse(" "), Err(KeyError::Empty));
        assert_eq!(Chord::parse("Ctrl+Foo"), Err(KeyError::Unknown("Foo".into())));
        assert_eq!(Chord::parse("Ctrl+"), Err(KeyError::Unknown("Ctrl+".into())));
        assert_eq!(Chord::parse("F25"), Err(KeyError::Unknown("F25".into())));
        assert_eq!(Chord::parse("A+B"), Err(KeyError::NotModifier("A".into())));
        assert_eq!(parse("hello"), Err(KeyError::Unknown("hello".into())));
        assert_eq!(parse("  "), Err(KeyError::Empty));
    }

    #[test]
    fn every_listed_name_is_found() {
        for &(vk, names) in NAMES {
            assert!(names.split(' ').all(|n| vk_for_name(&n.to_uppercase()) == Some(vk)), "{names}");
            assert_eq!(vk_for_name(&key_name(Key::Vk(vk))), Some(vk));
        }
        assert_eq!(key_name(Key::Vk(0x0C)), "VK0C");
    }

    #[test]
    fn chords_hold_their_modifiers() {
        let copy = [KeyStep::Down(CTRL), KeyStep::Tap(Key::Vk(0x43)), KeyStep::Up(CTRL)];
        assert_eq!(parse("Ctrl+C").unwrap(), copy);
        assert_eq!(parse("Ctrl+C Ctrl+C").unwrap(), [copy, copy].concat());
    }

    #[test]
    fn sequences_parse() {
        assert_eq!(
            parse("[CTRL_DOWN]C[ctrl_up]"),
            Ok(vec![KeyStep::Down(CTRL), KeyStep::Type('C'), KeyStep::Up(CTRL)])
        );
        assert_eq!(parse("é[VOLUME_UP]"), Ok(vec![KeyStep::Type('é'), KeyStep::Tap(Key::Vk(0xAF))]));
        // No such key, and never closed: typed.
        assert_eq!(parse_sequence("[nope][TAB").len(), 10);
    }

    #[test]
    fn sequences_that_are_chords_become_chords() {
        let tidy = |s: &str| to_notation(&parse(s).unwrap());
        assert_eq!(tidy("[CTRL_DOWN]b[CTRL_UP]"), "Ctrl+B");
        assert_eq!(tidy("[CTRL_DOWN]/[CTRL_UP][PRIOR]"), "Ctrl+/ PageUp");
        assert_eq!(tidy("[WIN_DOWN][TAB_DOWN][TAB_UP][WIN_UP]"), "Win+Tab");
        assert_eq!(tidy("[SHIFT_DOWN][CTRL_DOWN][F4][CTRL_UP][SHIFT_UP]"), "Ctrl+Shift+F4");
        for sequence in ["hi[ENTER]", "[CTRL_DOWN]ab[CTRL_UP]", "[ALT_DOWN][TAB]", "[SHIFT]"] {
            assert_eq!(tidy(sequence), sequence);
        }
    }
}
