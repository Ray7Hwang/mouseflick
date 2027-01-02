//! The configuration: preferences, actions, applications, gesture library.
//!
//! It is one TOML file, readable and easy to edit by hand. The settings
//! window writes it; the background program watches it and reloads.
//!
//! **Applications** (recognized by executable, window class or title) hold
//! **actions**; an action has one or more gestures and a list of
//! [commands](crate::command). Actions at the top level apply everywhere.
//! When a gesture is drawn over a window, the applications matching it are
//! searched in order, then the global actions; the first enabled action bound
//! to the gesture runs. An action without commands counts too, so an
//! application can switch a global gesture off.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::command::{Command, Rgb, WindowOp, is_default};
use crate::gesture::{self, ButtonGesture};
use crate::i18n::Language;
use crate::store;
use crate::tile::Part;

/// The format this build writes.
pub const VERSION: u32 = 2;

/// The config file's name.
pub const FILE_NAME: &str = "config.toml";

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left,
    #[default]
    Right,
    Middle,
    /// The first side button (usually "back").
    X1,
    /// The second side button (usually "forward").
    X2,
}

impl Button {
    pub const ALL: [Button; 5] = [Button::Left, Button::Right, Button::Middle, Button::X1, Button::X2];
}

/// A key that, held while the trigger button goes down, leaves that press
/// alone, so the button works as usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IgnoreKey {
    None,
    #[default]
    Ctrl,
    Shift,
    Alt,
}

/// How strictly strokes are recognized (see [`crate::tolerance`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Strictness {
    /// Lines close to their direction, letters drawn clearly.
    #[serde(alias = "legacy")]
    Strict,
    /// Forgiving of tilted lines, round corners and scrawled letters.
    #[default]
    #[serde(alias = "hybrid", alias = "modern")]
    Relaxed,
}

/// Light or dark colours for the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// As Windows is set.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The button that draws gestures.
    pub trigger_button: Button,
    pub ignore_key: IgnoreKey,
    /// How far, in physical pixels, the pointer must get from where the
    /// button went down for the press to be a gesture and not a click.
    pub move_threshold_px: f64,
    /// Holding the pointer still this long while drawing cancels the
    /// gesture. 0 turns this off.
    pub gesture_timeout_ms: u32,
    pub recognizer: Strictness,
    /// Draw the trail while a gesture is being drawn.
    pub show_trail: bool,
    pub trail_color: Rgb,
    /// Trail width at 100 % display scaling, in pixels.
    pub trail_width: u32,
    /// Show the action's name when a gesture is recognized.
    pub show_action_name: bool,
    /// Keep the trail and the action's name out of screenshots and screen
    /// recordings: a gesture that takes a screenshot would otherwise be in
    /// it. Off to show them in a recording.
    pub hide_from_capture: bool,
    /// Without the tray icon, start the program again to open the settings.
    pub show_tray_icon: bool,
    /// Offer to teach a gesture that was not recognized.
    pub learn_prompt: bool,
    /// Gestures work only in the configured applications.
    pub exclusive: bool,
    /// Keep a pointer speed for every mouse, and set it when one is used.
    pub remember_pointer_speed: bool,
    /// Append every drawn gesture to `strokes.log` (see [`crate::strokes`]).
    pub log_strokes: bool,
    /// Windows given a share of the screen go against the nearer side;
    /// otherwise their left side, or top, stays put (see [`crate::tile`]).
    pub tile_to_edge: bool,
    /// Click links, buttons and menus when the left button goes down, not
    /// when it comes up.
    pub quick_clicks: bool,
    /// Not in windows with one of these in the title, nor in programs of
    /// this name (see [`crate::quick`]).
    pub quick_clicks_except: Vec<String>,
    /// Keep the programs that add to Explorer's right-click menu loaded, so
    /// that it need not wait for them.
    pub ready_menus: bool,
    /// Light or dark colours for the settings window.
    pub appearance: Appearance,
    /// The interface language; `None` follows Windows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            trigger_button: Button::default(),
            ignore_key: IgnoreKey::default(),
            move_threshold_px: 10.0,
            gesture_timeout_ms: 500,
            recognizer: Strictness::default(),
            show_trail: true,
            trail_color: Rgb::ACCENT,
            trail_width: 3,
            show_action_name: true,
            hide_from_capture: true,
            show_tray_icon: true,
            learn_prompt: false,
            exclusive: false,
            remember_pointer_speed: true,
            log_strokes: false,
            tile_to_edge: false,
            quick_clicks: false,
            quick_clicks_except: crate::quick::EXCEPT.map(String::from).to_vec(),
            ready_menus: false,
            appearance: Appearance::System,
            language: None,
        }
    }
}

/// What an [`Identifier`] looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdKind {
    /// The executable's file name, e.g. `firefox.exe`.
    Exe,
    /// The top-level window's class name.
    Class,
    /// The top-level window's title.
    Title,
}

/// One way to recognize an application's windows, written
/// `{ exe = "firefox.exe" }` or `{ title = "* - Notepad", pattern = true }`.
/// Plain values compare whole, ignoring case; with `pattern` the value is a
/// [wildcard pattern](crate::glob).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawIdentifier", into = "RawIdentifier")]
pub struct Identifier {
    pub kind: IdKind,
    pub value: String,
    pub pattern: bool,
}

impl Identifier {
    pub fn exe(value: impl Into<String>) -> Identifier {
        Identifier { kind: IdKind::Exe, value: value.into(), pattern: false }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct RawIdentifier {
    #[serde(skip_serializing_if = "Option::is_none")]
    exe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pattern: bool,
}

impl TryFrom<RawIdentifier> for Identifier {
    type Error = &'static str;
    fn try_from(raw: RawIdentifier) -> Result<Identifier, &'static str> {
        let (kind, value) = match (raw.exe, raw.class, raw.title) {
            (Some(v), None, None) => (IdKind::Exe, v),
            (None, Some(v), None) => (IdKind::Class, v),
            (None, None, Some(v)) => (IdKind::Title, v),
            _ => return Err("an identifier needs exactly one of exe, class or title"),
        };
        Ok(Identifier { kind, value, pattern: raw.pattern })
    }
}

impl From<Identifier> for RawIdentifier {
    fn from(id: Identifier) -> RawIdentifier {
        let mut raw = RawIdentifier { pattern: id.pattern, ..RawIdentifier::default() };
        let field = match id.kind {
            IdKind::Exe => &mut raw.exe,
            IdKind::Class => &mut raw.class,
            IdKind::Title => &mut raw.title,
        };
        *field = Some(id.value);
        raw
    }
}

fn is_true(b: &bool) -> bool {
    *b
}

fn yes() -> bool {
    true
}

/// Gestures bound to a list of commands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Gesture names (see [`crate::gesture`]); any of them runs the action.
    #[serde(default)]
    pub gestures: Vec<String>,
    /// Run in order. None: the gesture does nothing here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
}

impl Action {
    pub fn new(name: impl Into<String>, gesture: impl Into<String>, commands: Vec<Command>) -> Action {
        Action { name: name.into(), enabled: true, gestures: vec![gesture.into()], commands }
    }

    /// Whether this action is bound to `gesture`.
    pub fn has_gesture(&self, gesture: &str) -> bool {
        let k = gesture::key(gesture);
        self.gestures.iter().any(|g| gesture::key(g) == k)
    }
}

/// A group of windows with actions of their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct App {
    pub name: String,
    /// Windows matching any of these belong to the application.
    #[serde(rename = "match", default, skip_serializing_if = "Vec::is_empty")]
    pub matchers: Vec<Identifier>,
    /// Gestures are off in these windows.
    #[serde(default, skip_serializing_if = "is_default")]
    pub exclude: bool,
    /// Fall back to the global actions for gestures not bound here.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub use_defaults: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
}

impl App {
    pub fn new(name: impl Into<String>, matchers: Vec<Identifier>) -> App {
        App { name: name.into(), matchers, exclude: false, use_defaults: true, actions: Vec::new() }
    }
}

/// An entry of the gesture library: samples drawn by the user, and
/// StrokeIt's codes. Built-in gestures need no entry; samples make further
/// ways of writing a letter count, and a custom name needs at least one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GestureDef {
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Another gesture this one is the same as (StrokeIt's `alias=`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// A transformation of another gesture (StrokeIt's `special=`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special: Option<String>,
    /// StrokeIt's 3×3-grid codes, as digits (`"456"` is Right).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<String>,
    /// Strokes: whole-pixel points relative to where each started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<Vec<[i32; 2]>>,
}

impl GestureDef {
    pub fn new(name: impl Into<String>) -> GestureDef {
        GestureDef {
            name: name.into(),
            enabled: true,
            alias: None,
            special: None,
            codes: Vec::new(),
            samples: Vec::new(),
        }
    }
}

/// A name the user gave to a mouse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MouseName {
    /// The device, as in [`crate::mice`].
    pub id: String,
    pub name: String,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub preferences: Preferences,
    /// Global actions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    /// Searched in order; several may match one window.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<App>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mice: Vec<MouseName>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gestures: Vec<GestureDef>,
    /// Commands of the user's own, kept to give gestures later. Only their
    /// names and commands count: no gesture runs them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub library: Vec<Action>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: VERSION,
            preferences: Preferences::default(),
            actions: Vec::new(),
            apps: Vec::new(),
            mice: Vec::new(),
            gestures: Vec::new(),
            library: Vec::new(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        toml::from_str(text).map_err(|e: toml::de::Error| {
            let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            match line {
                Some(line) => format!("line {line}: {}", e.message()),
                None => e.message().to_string(),
            }
        })
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        Config::parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Write the file, keeping the version it replaces as
    /// `config.backup.toml` if that one could be read.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_toml()?;
        if let Ok(old) = std::fs::read(path)
            && old != text.as_bytes()
            && std::str::from_utf8(&old).is_ok_and(|t| !t.trim().is_empty() && Config::parse(t).is_ok())
        {
            // The new version matters more than the old one's copy.
            let _ = store::write(&backup_path(path), &old);
        }
        store::write(path, text.as_bytes()).map_err(|e| e.to_string())
    }

    /// Button gestures bound by an enabled action anywhere gestures are on.
    /// The hook swallows only these, so an unbound wheel turn while the
    /// trigger is held still scrolls.
    pub fn button_gestures(&self) -> Vec<ButtonGesture> {
        let in_apps = self.apps.iter().filter(|a| !a.exclude).flat_map(|a| &a.actions);
        let enabled = self.actions.iter().chain(in_apps).filter(|a| a.enabled);
        let mut out = Vec::new();
        for g in enabled.flat_map(|a| &a.gestures).filter_map(|g| ButtonGesture::parse(g)) {
            if !out.contains(&g) {
                out.push(g);
            }
        }
        out
    }

    /// The library entry of a gesture.
    pub fn gesture(&self, name: &str) -> Option<&GestureDef> {
        let k = gesture::key(name);
        self.gestures.iter().find(|g| gesture::key(&g.name) == k)
    }

    pub fn gesture_mut(&mut self, name: &str) -> Option<&mut GestureDef> {
        let k = gesture::key(name);
        self.gestures.iter_mut().find(|g| gesture::key(&g.name) == k)
    }

    /// The config a new user starts with: everyday gestures, named in
    /// `language`.
    pub fn starter(language: Language) -> Config {
        let keys = |keys: &str| Command::Keys { keys: keys.into() };
        let window = |op: WindowOp| Command::Window { op };
        let entries: [([&str; 3], &str, Command); 19] = [
            (["Copy", "複製", "复制"], "Up", keys("Ctrl+C")),
            (["Paste", "貼上", "粘贴"], "Down", keys("Ctrl+V")),
            (["Back", "上一頁", "后退"], "Left", keys("Alt+Left")),
            (["Forward", "下一頁", "前进"], "Right", keys("Alt+Right")),
            (["Maximize or restore", "最大化/還原", "最大化/还原"], "/ Up", window(WindowOp::ToggleMaximize)),
            (["Minimize", "最小化", "最小化"], "/ Down", window(WindowOp::Minimize)),
            (
                ["Third of the screen", "1/3 視窗", "1/3 窗口"],
                "\\ Up",
                window(WindowOp::Tile { part: Part::Third }),
            ),
            (
                ["Two thirds of the screen", "2/3 視窗", "2/3 窗口"],
                "\\ Down",
                window(WindowOp::Tile { part: Part::TwoThirds }),
            ),
            (
                ["Half of the screen", "1/2 視窗", "1/2 窗口"],
                "\\ Up - \\ Down",
                window(WindowOp::Tile { part: Part::Half }),
            ),
            (
                ["Three quarters of the screen", "3/4 視窗", "3/4 窗口"],
                "\\ Down - \\ Up",
                window(WindowOp::Tile { part: Part::ThreeQuarters }),
            ),
            (["Show the desktop", "顯示桌面", "显示桌面"], "/ Down - / Up", keys("Win+D")),
            (["Close the window", "關閉視窗", "关闭窗口"], "C", keys("Alt+F4")),
            (["Close the tab", "關閉分頁", "关闭标签页"], "C Reversed", keys("Ctrl+F4")),
            (["Save", "儲存", "保存"], "S", keys("Ctrl+S")),
            (["Undo", "復原", "撤销"], "Up-Left", keys("Ctrl+Z")),
            (["Redo", "取消復原", "重做"], "Up-Right", keys("Ctrl+Y")),
            (["Refresh", "重新整理", "刷新"], "Up-Down", keys("F5")),
            (["Page up", "向上翻頁", "向上翻页"], "WHEEL_UP", keys("PageUp")),
            (["Page down", "向下翻頁", "向下翻页"], "WHEEL_DOWN", keys("PageDown")),
        ];
        let name = |names: [&str; 3]| language.pick(names).to_string();
        Config {
            actions: entries.into_iter().map(|(names, g, c)| Action::new(name(names), g, vec![c])).collect(),
            ..Config::default()
        }
    }
}

/// Where the previous good version of a config file is kept.
pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("backup.toml")
}

/// What [`open`] found.
#[derive(Debug)]
pub enum Opened {
    /// The file, as it is.
    Read(Config),
    /// There was none (a first run): the starter config.
    New(Config),
    /// The file is damaged (why). Its backup, or failing that the starter
    /// config; the damaged file is left alone.
    Damaged(Config, String),
}

/// Read the config, whatever state it is in. Writes nothing.
pub fn open(path: &Path, language: Language) -> Opened {
    let backup = || Config::load(&backup_path(path)).ok();
    match std::fs::read_to_string(path) {
        // A file of nothing (a crash, a full disk) is damage, not a choice.
        Ok(text) if text.trim().is_empty() || text.starts_with('\0') => {
            Opened::Damaged(backup().unwrap_or_else(|| Config::starter(language)), "the file is empty".into())
        }
        Ok(text) => match Config::parse(&text) {
            Ok(config) => Opened::Read(config),
            Err(e) => Opened::Damaged(backup().unwrap_or_else(|| Config::starter(language)), e),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match backup() {
            Some(config) => Opened::Damaged(config, "the file is missing".into()),
            None => Opened::New(Config::starter(language)),
        },
        Err(e) => Opened::Damaged(backup().unwrap_or_else(|| Config::starter(language)), e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::Shape;

    const TEXT: &str = r##"
version = 2

[preferences]
trigger_button = "middle"
gesture_timeout_ms = 0
trail_color = "#DE1616"
recognizer = "hybrid"

[[actions]]
name = "Copy"
gestures = ["Up"]
commands = [{ type = "keys", keys = "Ctrl+C" }]

[[apps]]
name = "Browsers"
match = [{ exe = "firefox.exe" }, { class = "Chrome_WidgetWin_*", pattern = true }]

[[apps.actions]]
name = "Back"
gestures = ["Left", "WHEEL_UP"]
commands = [{ type = "keys", keys = "Alt+Left" }]

[[apps.actions]]
name = "No copy here"
gestures = ["Up"]
"##;

    #[test]
    fn roundtrip() {
        let cfg = Config::parse(TEXT).unwrap();
        assert_eq!(cfg.preferences.trigger_button, Button::Middle);
        assert_eq!(cfg.preferences.recognizer, Strictness::Relaxed);
        assert_eq!(cfg.preferences.ignore_key, IgnoreKey::Ctrl);
        let app = &cfg.apps[0];
        assert_eq!(
            app.matchers[1],
            Identifier { kind: IdKind::Class, value: "Chrome_WidgetWin_*".into(), pattern: true }
        );
        assert!(app.use_defaults && !app.exclude && app.actions[1].commands.is_empty());
        assert_eq!(cfg.button_gestures(), [ButtonGesture::WheelUp]);
        let text = cfg.to_toml().unwrap();
        assert_eq!(Config::parse(&text).unwrap(), cfg);
        for unneeded in ["use_defaults", "enabled", "exclude", "language", "mice"] {
            assert!(!text.contains(unneeded), "{unneeded} in {text}");
        }
        assert_eq!(Config::parse("").unwrap(), Config::default());
        assert!(Config::parse("[[apps]]\nname = \"x\"\nmatch = [{ exe = \"a\", class = \"b\" }]").is_err());
        assert!(Config::parse("[[apps]]\nname = \"x\"\nmatch = [{ pattern = true }]").is_err());
    }

    #[test]
    fn the_starter_config_works_in_every_language() {
        for language in Language::ALL {
            let cfg = Config::starter(language);
            assert_eq!(Config::parse(&cfg.to_toml().unwrap()).unwrap(), cfg);
            for action in &cfg.actions {
                assert!(action.gestures.iter().all(|g| Shape::of(g, &[]).is_known()), "{}", action.name);
                assert!(action.commands.iter().all(|c| c.problem().is_none()), "{}", action.name);
            }
        }
    }

    #[test]
    fn a_damaged_file_falls_back_to_the_last_good_one() {
        let dir = std::env::temp_dir().join(format!("mouseflick-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(FILE_NAME);
        let language = Language::English;
        assert!(matches!(open(&path, language), Opened::New(_)));

        let first = Config::starter(language);
        first.save(&path).unwrap();
        let mut second = first.clone();
        second.actions.truncate(1);
        second.save(&path).unwrap();
        assert!(matches!(open(&path, language), Opened::Read(c) if c == second));
        assert_eq!(Config::load(&backup_path(&path)).unwrap(), first);

        // Damaged, emptied or gone: the backup is used, and not overwritten
        // by the next save.
        for damage in [Some("actions = 7"), Some(""), Some("\0\0\0\0"), None] {
            match damage {
                Some(text) => std::fs::write(&path, text).unwrap(),
                None => std::fs::remove_file(&path).unwrap(),
            }
            assert!(matches!(open(&path, language), Opened::Damaged(c, _) if c == first), "{damage:?}");
            second.save(&path).unwrap();
            assert_eq!(Config::load(&backup_path(&path)).unwrap(), first, "{damage:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
