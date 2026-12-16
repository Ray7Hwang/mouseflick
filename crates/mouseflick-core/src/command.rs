//! What an action does: an ordered list of [`Command`]s.
//!
//! They cover StrokeIt's built-in plugins (keys, exec, win, multimon, msg,
//! OSD, utilities, sicontrol) and its mouse commands, as plain data. The
//! system layer runs them one after another against the window the gesture
//! was drawn over. [`Command::Confirm`] can stop the rest of the list;
//! [`Command::Activate`] retargets it.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::keys;
use crate::tile::Part;

/// One step of an action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Press keys: chords (`Ctrl+Shift+T`, `Ctrl+K Ctrl+C`) or a StrokeIt
    /// sequence (`[CTRL_DOWN]c[CTRL_UP]`); see [`keys`]. The target window is
    /// brought to the front first.
    Keys { keys: String },
    /// Type text, in any language. `\n` is Enter, `\t` is Tab.
    Text { text: String },
    /// Run a program, or open a document, folder or URL with its associated
    /// program. `%VAR%`s are expanded.
    Run {
        target: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        args: String,
        /// Working folder; empty = the program's own folder.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        dir: String,
        #[serde(default, skip_serializing_if = "is_default")]
        show: ShowState,
    },
    /// Start the default web browser.
    Browser,
    /// Start the default e-mail program.
    Mail,
    /// Act on the target window.
    Window { op: WindowOp },
    /// Find a window by class and/or title and bring it to the front; it
    /// becomes the target of the rest of the list. Waits up to `wait_ms` for
    /// it to appear.
    Activate {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        class: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        /// `class` and `title` are [wildcard patterns](crate::glob).
        #[serde(default, skip_serializing_if = "is_default")]
        pattern: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        wait_ms: u32,
    },
    /// Send or post a window message to the target window, or to the first
    /// window with this class and/or title.
    Message {
        /// Post (don't wait for the window to handle it) instead of send.
        #[serde(default, skip_serializing_if = "is_default")]
        post: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        class: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default, skip_serializing_if = "is_default")]
        pattern: bool,
        msg: u32,
        #[serde(default)]
        wparam: i64,
        #[serde(default)]
        lparam: i64,
    },
    /// Show text on screen for a moment.
    Osd(Osd),
    /// Show a message and wait for OK.
    MessageBox {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        text: String,
    },
    /// Ask OK/Cancel; Cancel skips the rest of the list.
    Confirm {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        text: String,
    },
    /// Play a `.wav` file, without waiting for it to finish.
    Sound { file: String },
    /// Wait before the next command.
    Delay { ms: u32 },
    /// Turn the displays off (any input wakes them).
    MonitorOff,
    /// Click or move the mouse.
    Mouse { op: MouseOp },
    /// Control MouseFlick itself.
    Control { op: ControlOp },
}

/// Whether a field has its default value and need not be written.
pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// How a started program's window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowState {
    #[default]
    Normal,
    Maximized,
    Minimized,
    Hidden,
}

/// A window operation on the target window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WindowOp {
    Maximize,
    Minimize,
    Restore,
    /// Maximize, or restore if already maximized.
    ToggleMaximize,
    /// Keep above other windows, or stop.
    ToggleTopmost,
    /// Ask the window to close, as its close button does.
    Close,
    /// Fill this share of the screen, against the side the window is nearer
    /// to: left or right on a landscape screen, top or bottom on a portrait
    /// one (see [`crate::tile`]).
    Tile {
        part: Part,
    },
    /// Move the top-left corner to a screen position, in physical pixels.
    Move {
        x: i32,
        y: i32,
    },
    /// Resize to a size given at 100 % display scaling. The top-left corner
    /// stays, and a maximized window is sized where it stands.
    Resize {
        w: i32,
        h: i32,
    },
    /// Move to the next monitor, keeping the relative position and size.
    NextMonitor {
        /// Move the pointer along, to the window's new centre.
        #[serde(default, skip_serializing_if = "is_default")]
        mouse: bool,
    },
    PrevMonitor {
        #[serde(default, skip_serializing_if = "is_default")]
        mouse: bool,
    },
    PrimaryMonitor {
        #[serde(default, skip_serializing_if = "is_default")]
        mouse: bool,
    },
    /// Stretch over every monitor.
    SpanMonitors,
}

/// On-screen text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Osd {
    pub text: String,
    pub duration_ms: u32,
    /// Font size in points, at 100 % scaling.
    pub size: u32,
    /// Empty: the system's interface font.
    pub font: String,
    pub color: Rgb,
    pub h_align: HAlign,
    pub v_align: VAlign,
}

impl Default for Osd {
    fn default() -> Self {
        Osd {
            text: String::new(),
            duration_ms: 1000,
            size: 36,
            font: String::new(),
            color: Rgb::ACCENT,
            h_align: HAlign::Center,
            v_align: VAlign::Center,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    Top,
    #[default]
    Center,
    Bottom,
}

/// A mouse command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MouseOp {
    Click {
        button: MouseButton,
        #[serde(default, skip_serializing_if = "is_default")]
        click: ClickKind,
    },
    /// Move the pointer.
    Move {
        to: Anchor,
        /// Offset from the anchor (the position, for `screen`).
        #[serde(default)]
        x: i32,
        #[serde(default)]
        y: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    #[default]
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickKind {
    #[default]
    Single,
    Double,
    /// Press only.
    Down,
    /// Release only.
    Up,
}

/// Where a mouse move goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    /// Where the gesture started.
    GestureStart,
    /// Where it ended.
    GestureEnd,
    /// The target window's top-left corner.
    Window,
    /// The screen's origin: `x`, `y` are absolute.
    Screen,
}

/// MouseFlick controlling itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlOp {
    /// Open the settings window.
    Settings,
    /// Open the gesture trainer with the last stroke nothing matched.
    Learn,
    /// Pause gestures (resume from the tray, or by starting the program).
    Pause,
    /// Let the next press of the trigger button through untouched.
    IgnoreNext,
    /// Reload the config file.
    Reload,
    /// Exit MouseFlick.
    Quit,
}

/// A colour, written `#RRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// MouseFlick's blue.
    pub const ACCENT: Rgb = Rgb(0x2B, 0x7F, 0xFF);
    /// For messages about a problem.
    pub const PROBLEM: Rgb = Rgb(0xE5, 0x48, 0x4D);
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

impl FromStr for Rgb {
    type Err = String;

    /// `#RRGGBB` or `RRGGBB`, any case.
    fn from_str(s: &str) -> Result<Rgb, String> {
        let hex = s.trim().trim_start_matches('#');
        let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (hex.len(), byte(0), byte(2), byte(4)) {
            (6, Some(r), Some(g), Some(b)) => Ok(Rgb(r, g, b)),
            _ => Err(format!("{s:?} is not a #RRGGBB colour")),
        }
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(s: String) -> Result<Rgb, String> {
        s.parse()
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> String {
        c.to_string()
    }
}

/// Why a command could not run as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Keys(keys::KeyError),
    NoText,
    NothingToRun,
    NoWindow,
    NoSound,
    BadSize,
}

impl Command {
    /// A problem that would stop this command from running, for the settings
    /// window to point out.
    pub fn problem(&self) -> Option<Problem> {
        match self {
            Command::Keys { keys } => keys::parse(keys).err().map(Problem::Keys),
            Command::Text { text } if text.is_empty() => Some(Problem::NoText),
            Command::Run { target, .. } if target.trim().is_empty() => Some(Problem::NothingToRun),
            Command::Activate { class, title, .. } if class.is_empty() && title.is_empty() => {
                Some(Problem::NoWindow)
            }
            Command::Sound { file } if file.trim().is_empty() => Some(Problem::NoSound),
            Command::Window { op: WindowOp::Resize { w, h } } if *w <= 0 || *h <= 0 => Some(Problem::BadSize),
            _ => None,
        }
    }

    /// The command's type as written in the config.
    pub fn kind(&self) -> &'static str {
        match self {
            Command::Keys { .. } => "keys",
            Command::Text { .. } => "text",
            Command::Run { .. } => "run",
            Command::Browser => "browser",
            Command::Mail => "mail",
            Command::Window { .. } => "window",
            Command::Activate { .. } => "activate",
            Command::Message { .. } => "message",
            Command::Osd(_) => "osd",
            Command::MessageBox { .. } => "message_box",
            Command::Confirm { .. } => "confirm",
            Command::Sound { .. } => "sound",
            Command::Delay { .. } => "delay",
            Command::MonitorOff => "monitor_off",
            Command::Mouse { .. } => "mouse",
            Command::Control { .. } => "control",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct List {
        commands: Vec<Command>,
    }

    #[test]
    fn every_command_roundtrips() {
        let commands = vec![
            Command::Keys { keys: "Ctrl+C".into() },
            Command::Text { text: "你好\n".into() },
            Command::Run {
                target: "%WINDIR%\\explorer.exe".into(),
                args: "/e,".into(),
                dir: String::new(),
                show: ShowState::Maximized,
            },
            Command::Browser,
            Command::Mail,
            Command::Window { op: WindowOp::ToggleMaximize },
            Command::Window { op: WindowOp::Tile { part: Part::TwoThirds } },
            Command::Window { op: WindowOp::Resize { w: 1290, h: 1550 } },
            Command::Window { op: WindowOp::NextMonitor { mouse: true } },
            Command::Window { op: WindowOp::SpanMonitors },
            Command::Activate {
                class: "Winamp v1.x".into(),
                title: String::new(),
                pattern: false,
                wait_ms: 500,
            },
            Command::Message {
                post: true,
                class: String::new(),
                title: String::new(),
                pattern: false,
                msg: 0x0111,
                wparam: 40045,
                lparam: 0,
            },
            Command::Osd(Osd { text: "已复制".into(), ..Osd::default() }),
            Command::MessageBox { title: String::new(), text: "hi".into() },
            Command::Confirm { title: "Sure?".into(), text: "Really?".into() },
            Command::Sound { file: "C:\\ding.wav".into() },
            Command::Delay { ms: 200 },
            Command::MonitorOff,
            Command::Mouse { op: MouseOp::Click { button: MouseButton::Middle, click: ClickKind::Double } },
            Command::Mouse { op: MouseOp::Move { to: Anchor::GestureStart, x: 0, y: 0 } },
            Command::Control { op: ControlOp::IgnoreNext },
        ];
        for c in &commands {
            let text = toml::to_string(&List { commands: vec![c.clone()] }).unwrap();
            assert!(text.contains(&format!("type = \"{}\"", c.kind())), "{text}");
        }
        let list = List { commands };
        let text = toml::to_string_pretty(&list).unwrap();
        assert_eq!(toml::from_str::<List>(&text).unwrap(), list, "{text}");
    }

    #[test]
    fn hand_written_commands_parse() {
        let text = r##"commands = [
            { type = "keys", keys = "Alt+F4" },
            { type = "window", op = { kind = "tile", part = "1/3" } },
            { type = "osd", text = "Hi", color = "#ff0000" },
        ]"##;
        let list: List = toml::from_str(text).unwrap();
        assert_eq!(list.commands[1], Command::Window { op: WindowOp::Tile { part: Part::Third } });
        let Command::Osd(osd) = &list.commands[2] else { panic!() };
        assert_eq!((osd.color, osd.duration_ms), (Rgb(255, 0, 0), 1000));
    }

    #[test]
    fn colours_parse_and_print() {
        assert_eq!("1616de".parse::<Rgb>().unwrap().to_string(), "#1616DE");
        assert!("#12345".parse::<Rgb>().is_err() && "#GG0000".parse::<Rgb>().is_err());
        assert!("é1234".parse::<Rgb>().is_err());
    }

    #[test]
    fn problems_are_reported() {
        assert!(matches!(Command::Keys { keys: "Ctrl+Nope".into() }.problem(), Some(Problem::Keys(_))));
        assert_eq!(Command::Keys { keys: "[CTRL_DOWN]c[CTRL_UP]".into() }.problem(), None);
        assert_eq!(
            Command::Window { op: WindowOp::Resize { w: 0, h: 10 } }.problem(),
            Some(Problem::BadSize)
        );
    }
}
