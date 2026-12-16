//! Reading StrokeIt's files: `.sxp` exports, `.cfg` action files and the
//! gesture library `STROKES.BIN`.
//!
//! ```text
//! <APP name="Firefox">          a .cfg is the inside of one such section
//! class=MozillaWindowClass      which windows: class=, caption=, exec=, file=
//! pattern=true                  about the line before
//! exclude=true
//! Back [Left] {                 an action
//!    gesture = Left
//!    Alt+Left = keys, hotkey "[ALT_DOWN][LEFT][ALT_UP]"
//! }                             label = plugin, command arguments
//! </APP>
//! <GESTURE>                     STROKES.BIN is the inside of this section
//! Right {
//! alias=… special=… enabled=…   one per line; any other line is a code,
//! }                             packed two cells per byte
//! </GESTURE>
//! ```
//!
//! Commands MouseFlick has no equivalent for are left out and listed in the
//! [`Report`].

use std::fmt;
use std::path::Path;

use super::code::Code;
use crate::command::{Command, ControlOp, ShowState, WindowOp};
use crate::config::{Action, App, Config, GestureDef, IdKind, Identifier};
use crate::gesture;
use crate::keys::{self, KeyStep};

/// What a file held.
#[derive(Debug, Clone, Default)]
pub struct Import {
    /// Actions, applications and gestures; the preferences are the defaults.
    pub config: Config,
    pub report: Report,
}

/// How much was imported, and what was not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub apps: usize,
    pub actions: usize,
    pub commands: usize,
    pub gestures: usize,
    pub samples: usize,
    /// Commands left out, as `action: line — why`.
    pub skipped: Vec<String>,
    /// Lines that were not understood.
    pub ignored: Vec<String>,
}

/// Why a file could not be imported. Lines count from 1, in a `.sxp` from
/// its `<GESTURE>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The file name ends in none of `.sxp`, `.cfg` and `.bin`.
    UnknownFile,
    /// An export with neither applications nor gestures.
    NoSections,
    /// Something other than `name {` between gestures.
    NotAGesture { line: usize },
    /// A gesture starts inside another.
    Nested { line: usize },
    /// The gesture that starts here has no `}`.
    Unclosed { line: usize },
    /// Neither a setting nor a code.
    BadCode { line: usize },
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::UnknownFile => write!(f, "not a .sxp, .cfg or STROKES.BIN file"),
            ImportError::NoSections => write!(f, "not a StrokeIt export: no <APP> or <GESTURE> section"),
            ImportError::NotAGesture { line } => write!(f, "gestures, line {line}: expected `name {{`"),
            ImportError::Nested { line } => {
                write!(f, "gestures, line {line}: the gesture before is not closed")
            }
            ImportError::Unclosed { line } => {
                write!(f, "gestures, line {line}: this gesture is never closed")
            }
            ImportError::BadCode { line } => write!(f, "gestures, line {line}: not a gesture code"),
        }
    }
}

impl std::error::Error for ImportError {}

/// Read a StrokeIt file; its kind goes by the extension of `file_name`.
///
/// A `.cfg` is the application it is named after. Actions are text in UTF-8,
/// or else in the system's ANSI code page, which `decode_ansi` decodes.
/// Gesture names are always in the latter: StrokeIt writes nothing else, and
/// a name alone is too short to tell.
pub fn import(
    file_name: &str,
    bytes: &[u8],
    decode_ansi: fn(&[u8]) -> String,
) -> Result<Import, ImportError> {
    let path = Path::new(file_name);
    let part = |part: Option<&std::ffi::OsStr>| part.and_then(|p| p.to_str()).unwrap_or_default().to_string();
    let decode = |bytes: &[u8]| match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => decode_ansi(bytes),
    };
    let mut import = Import::default();
    match part(path.extension()).to_ascii_lowercase().as_str() {
        "cfg" => import.add_app(&part(path.file_stem()), &decode(bytes)),
        "bin" => import.add_gestures(bytes, decode_ansi)?,
        "sxp" => {
            let (apps, rest) = split_at_tag(bytes, b"<GESTURE>").unwrap_or((bytes, &[]));
            let text = decode(apps);
            let mut rest_of_apps = text.as_str();
            let mut found = false;
            while let Some((_, section)) = rest_of_apps.split_once("<APP") {
                found = true;
                let (tag, body) = section.split_once('>').unwrap_or((section, ""));
                let name = tag
                    .split_once("name=\"")
                    .and_then(|(_, name)| name.split_once('"'))
                    .map_or("", |(n, _)| n);
                let (body, after) = body.split_once("</APP>").unwrap_or((body, ""));
                import.add_app(name, body);
                rest_of_apps = after;
            }
            if let Some((gestures, _)) = split_at_tag(rest, b"</GESTURE>") {
                found = true;
                import.add_gestures(gestures, decode_ansi)?;
            }
            if !found {
                return Err(ImportError::NoSections);
            }
        }
        _ => return Err(ImportError::UnknownFile),
    }
    Ok(import)
}

/// What is before and after the first `tag`.
fn split_at_tag<'a>(bytes: &'a [u8], tag: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let at = bytes.windows(tag.len()).position(|w| w == tag)?;
    Some((&bytes[..at], &bytes[at + tag.len()..]))
}

fn is_yes(value: &str) -> bool {
    value.eq_ignore_ascii_case("true") || value == "1"
}

impl Import {
    /// Add a gesture library. Its lines are taken apart as bytes: the codes
    /// are no text.
    fn add_gestures(&mut self, bytes: &[u8], decode_ansi: fn(&[u8]) -> String) -> Result<(), ImportError> {
        let mut open: Option<(usize, GestureDef)> = None;
        for (line, text) in (1..).zip(bytes.split(|&b| b == b'\n')) {
            let text = text.strip_suffix(b"\r").unwrap_or(text);
            if text.is_empty() {
                continue;
            }
            let header = text.strip_suffix(b" {");
            let Some((_, gesture)) = &mut open else {
                let name = header.ok_or(ImportError::NotAGesture { line })?;
                open = Some((line, GestureDef::new(decode_ansi(name))));
                continue;
            };
            if text == b"}" {
                self.report.gestures += 1;
                self.report.samples += gesture.codes.len();
                self.config.gestures.extend(open.take().map(|(_, gesture)| gesture));
            } else if header.is_some() {
                return Err(ImportError::Nested { line });
            } else if let Some(value) = text.strip_prefix(b"enabled=") {
                gesture.enabled = !value.eq_ignore_ascii_case(b"false");
            } else if let Some(value) = text.strip_prefix(b"special=") {
                gesture.special = Some(decode_ansi(value));
            } else if let Some(value) = text.strip_prefix(b"alias=") {
                gesture.alias = Some(decode_ansi(value));
            } else {
                let code = Code::unpack(text).ok_or(ImportError::BadCode { line })?;
                if !code.is_empty() {
                    gesture.codes.push(code.to_string());
                }
            }
        }
        match open {
            Some((line, _)) => Err(ImportError::Unclosed { line }),
            None => Ok(()),
        }
    }

    /// Add an application. The one named `Default` is the global actions.
    fn add_app(&mut self, name: &str, body: &str) {
        let mut app = App::new(name.trim(), Vec::new());
        let mut open: Option<Action> = None;
        for line in body.lines().map(str::trim) {
            if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
                continue;
            }
            match (&mut open, line.strip_suffix('{')) {
                (Some(_), _) if line == "}" => app.actions.extend(open.take()),
                (Some(action), _) => self.action_line(action, line),
                (None, Some(name)) => {
                    open = Some(Action { gestures: Vec::new(), ..Action::new(name.trim(), "", Vec::new()) });
                }
                (None, None) => self.app_line(&mut app, line),
            }
        }
        // A file cut off in an action still has that one.
        app.actions.extend(open);
        self.report.actions += app.actions.len();
        if app.name.eq_ignore_ascii_case("default") || app.name == "[Global Actions]" {
            self.config.actions.extend(app.actions);
        } else {
            self.report.apps += 1;
            self.config.apps.push(app);
        }
    }

    fn app_line(&mut self, app: &mut App, line: &str) {
        let (key, value) = line.split_once('=').unwrap_or_default();
        let value = value.trim();
        let mut identifier =
            |kind| app.matchers.push(Identifier { kind, value: value.to_string(), pattern: false });
        match key.trim().to_ascii_lowercase().as_str() {
            "class" => identifier(IdKind::Class),
            "caption" | "title" => identifier(IdKind::Title),
            "exec" | "file" | "exe" => identifier(IdKind::Exe),
            "pattern" => {
                if let Some(last) = app.matchers.last_mut() {
                    last.pattern = is_yes(value);
                }
            }
            "exclude" => app.exclude = is_yes(value),
            "use_defaults" => app.use_defaults = is_yes(value),
            _ => self.report.ignored.push(line.to_string()),
        }
    }

    fn action_line(&mut self, action: &mut Action, line: &str) {
        let Some((label, value)) = line.split_once('=') else {
            return self.report.ignored.push(format!("{}: {line}", action.name));
        };
        let value = value.trim();
        match label.trim().to_ascii_lowercase().as_str() {
            "gesture" => action.gestures.push(gesture::canonical(value)),
            "enabled" => action.enabled = is_yes(value),
            "disabled" => action.enabled = !is_yes(value),
            _ => match convert(value) {
                Ok(command) => {
                    self.report.commands += 1;
                    action.commands.push(command);
                }
                Err(why) => self.report.skipped.push(format!("{}: {line} — {why}", action.name)),
            },
        }
    }
}

/// Convert `plugin, command arguments`, or say why not.
fn convert(line: &str) -> Result<Command, String> {
    let (plugin, rest) = line.split_once(',').unwrap_or((line, ""));
    let plugin = plugin.trim().to_ascii_lowercase();
    let (command, args) = rest.trim().split_once(char::is_whitespace).unwrap_or((rest.trim(), ""));
    let args = split_args(args);
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    let number = |i: usize| arg(i).trim().parse::<i32>().map_err(|_| format!("{:?} is not a number", arg(i)));
    let open =
        |target| Command::Run { target, args: String::new(), dir: String::new(), show: ShowState::Normal };
    let window = |op| Command::Window { op };
    let control = |op| Command::Control { op };
    let name = command.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Ok(match (plugin.as_str(), name.as_str()) {
        ("keys", "hotkey" | "keys") => keys_command(&arg(0)),
        ("keys", "passwd") => return Err("saved passwords are not imported".into()),
        ("exec", "run") => Command::Run {
            target: arg(0),
            dir: arg(1),
            args: arg(2),
            // The numbers are Windows' SW_ constants.
            show: match arg(3).to_ascii_lowercase().as_str() {
                "3" | "max" | "maximized" => ShowState::Maximized,
                "2" | "6" | "7" | "min" | "minimized" => ShowState::Minimized,
                "0" | "hide" | "hidden" => ShowState::Hidden,
                _ => ShowState::Normal,
            },
        },
        ("exec", "web") => open(arg(0)),
        ("exec", "newmail") => open(format!("mailto:{}", arg(0))),
        ("exec", "browser") => Command::Browser,
        ("exec", "mail") => Command::Mail,
        ("win", "max_rest") => window(WindowOp::ToggleMaximize),
        ("win", "min") => window(WindowOp::Minimize),
        ("win", "move") => window(WindowOp::Move { x: number(0)?, y: number(1)? }),
        ("win", "size") => window(WindowOp::Resize { w: number(0)?, h: number(1)? }),
        ("win", "next" | "prev") => return Err("StrokeIt's old task switching; use Alt+Tab keys".into()),
        ("multimon", _) if has(&["next"]) => window(WindowOp::NextMonitor { mouse: false }),
        ("multimon", _) if has(&["prev"]) => window(WindowOp::PrevMonitor { mouse: false }),
        ("multimon", _) if has(&["primary"]) => window(WindowOp::PrimaryMonitor { mouse: false }),
        ("multimon", _) if has(&["all", "max"]) => window(WindowOp::SpanMonitors),
        ("sicontrol", "show") => control(ControlOp::Settings),
        ("sicontrol", "learn") => control(ControlOp::Learn),
        ("sicontrol", "disable") => control(ControlOp::Pause),
        ("sicontrol", "quit") => control(ControlOp::Quit),
        ("sicontrol", "ignore") => control(ControlOp::IgnoreNext),
        ("utilities", _) if has(&["aot", "top"]) => window(WindowOp::ToggleTopmost),
        ("utilities", _) if has(&["delay"]) => Command::Delay { ms: number(0)?.max(0).unsigned_abs() },
        ("utilities", _) if has(&["standby", "monitor"]) => Command::MonitorOff,
        ("utilities", _) if has(&["sound", "wav"]) => Command::Sound { file: arg(0) },
        ("utilities", _) if has(&["cancel", "confirm"]) => Command::Confirm { title: arg(0), text: arg(1) },
        ("utilities", _) if has(&["msg", "message"]) => Command::MessageBox { title: arg(0), text: arg(1) },
        _ => return Err(format!("no equivalent for {plugin}, {command}")),
    })
}

/// Split arguments: words, or strings in quotes. Of the backslashes in a
/// string only `\"`, `\\`, `\n` and `\t` are escapes, so paths survive.
fn split_args(s: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(first) = chars.next() {
        let mut arg = String::new();
        if first == '"' {
            while let Some(c) = chars.next().filter(|&c| c != '"') {
                let escaped = match chars.peek() {
                    Some(&e @ ('"' | '\\')) => Some(e),
                    Some('n') => Some('\n'),
                    Some('t') => Some('\t'),
                    _ => None,
                };
                match escaped {
                    Some(e) if c == '\\' => {
                        chars.next();
                        arg.push(e);
                    }
                    _ => arg.push(c),
                }
            }
        } else if first.is_whitespace() {
            continue;
        } else {
            arg.push(first);
            while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                arg.push(c);
            }
        }
        args.push(arg);
    }
    args
}

/// Keys, written as chords where they are chords; text if nothing but
/// characters is typed.
fn keys_command(sequence: &str) -> Command {
    let steps = keys::parse_sequence(sequence);
    let only_types = !steps.is_empty() && steps.iter().all(|s| matches!(s, KeyStep::Type(_)));
    if only_types && keys::parse(sequence).is_err() {
        return Command::Text { text: sequence.to_string() };
    }
    Command::Keys { keys: keys::to_notation(&steps) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for a code page: every byte above 0x7F is an `é`.
    fn ansi(bytes: &[u8]) -> String {
        bytes.iter().map(|&b| if b.is_ascii() { b.into() } else { 'é' }).collect()
    }

    #[test]
    fn arguments_split() {
        assert_eq!(split_args(r#" "1290"  "" word "/e,::{20D0}""#), ["1290", "", "word", "/e,::{20D0}"]);
        assert_eq!(
            split_args(r#""say \"hi\"\n\\" "C:\Program Files\x.exe""#),
            ["say \"hi\"\n\\", r"C:\Program Files\x.exe"]
        );
        assert_eq!(split_args(r#""open\"#), ["open\\"]);
    }

    #[test]
    fn commands_convert() {
        let keys = |keys: &str| Ok(Command::Keys { keys: keys.into() });
        let window = |op| Ok(Command::Window { op });
        for (line, command) in [
            (r#"keys, hotkey "[CTRL_DOWN]C[CTRL_UP]""#, keys("Ctrl+C")),
            (r#"keys, keys "hi[ENTER]""#, keys("hi[ENTER]")),
            (r#"keys, keys "lol""#, Ok(Command::Text { text: "lol".into() })),
            ("Win, Max_Rest", window(WindowOp::ToggleMaximize)),
            (r#"win, size "860" "1550""#, window(WindowOp::Resize { w: 860, h: 1550 })),
            (r#"win, size "a" "b""#, Err(r#""a" is not a number"#.into())),
            ("utilities, AOT", window(WindowOp::ToggleTopmost)),
            (r#"utilities, delay "-5""#, Ok(Command::Delay { ms: 0 })),
            ("sicontrol, ignore", Ok(Command::Control { op: ControlOp::IgnoreNext })),
            ("Lua, Script x", Err("no equivalent for lua, Script".into())),
        ] {
            assert_eq!(convert(line), command, "{line}");
        }
        let run = convert(r#"exec, run "a.exe" "C:\dir" "/e," "3""#).unwrap();
        let (target, dir, args) = ("a.exe".into(), r"C:\dir".into(), "/e,".into());
        assert_eq!(run, Command::Run { target, args, dir, show: ShowState::Maximized });
    }

    const CFG: &str = r#"
        ; a comment
        class=Chrome_WidgetWin_0
        caption=*Chrome*
        pattern=true
        colour=red
        Back [Left] {
            gesture = L-U
            gesture = WHEEL_UP
            Alt+Left = keys, hotkey "[ALT_DOWN][LEFT][ALT_UP]"
            Old = win, next
        }
        Nothing [/ Up] {
            disabled = true
            gesture = / Up
            what"#;

    #[test]
    fn action_files_are_imported() {
        let Import { config, report } = import("Web.Browser.CFG", CFG.as_bytes(), ansi).unwrap();
        let app = &config.apps[0];
        assert_eq!(app.name, "Web.Browser");
        let id = |kind, value: &str, pattern| Identifier { kind, value: value.into(), pattern };
        assert_eq!(
            app.matchers,
            [id(IdKind::Class, "Chrome_WidgetWin_0", false), id(IdKind::Title, "*Chrome*", true)]
        );
        let [back, nothing] = app.actions.as_slice() else { panic!("{:?}", app.actions) };
        assert_eq!((back.name.as_str(), back.enabled), ("Back [Left]", true));
        assert_eq!(back.gestures, ["Left-Up", "WHEEL_UP"]);
        assert_eq!(back.commands, [Command::Keys { keys: "Alt+Left".into() }]);
        assert!(!nothing.enabled && nothing.commands.is_empty());
        let expected = Report {
            apps: 1,
            actions: 2,
            commands: 1,
            skipped: vec![
                "Back [Left]: Old = win, next — StrokeIt's old task switching; use Alt+Tab keys".into(),
            ],
            ignored: vec!["colour=red".into(), "Nothing [/ Up]: what".into()],
            ..Report::default()
        };
        assert_eq!(report, expected);
        let global = import("default.cfg", CFG.as_bytes(), ansi).unwrap().config;
        assert_eq!((global.actions.len(), global.apps.len()), (2, 0));
    }

    #[test]
    fn exports_are_imported() {
        let file =
            b"<VERSION>1</VERSION>\r\n<APP name=\"Remote\">\r\nexec=mstsc.exe\r\nexclude=true\r\n</APP>\r\n\
            <APP name=\"Default\">\r\nCopy \xB8 {\r\ngesture = Up\r\n}\r\n</APP>\r\n\
            <GESTURE>\r\nRight \xB8 {\r\n\x45\x60\r\n\x78\x63\r\n}\r\n\r\n\
            V {\r\nenabled=false\r\nalias=U\r\nspecial=|D\r\n}\r\n</GESTURE>\r\n";
        let Import { config, report } = import("export.sxp", file, ansi).unwrap();
        assert!(config.apps[0].exclude);
        assert_eq!(config.apps[0].matchers, [Identifier::exe("mstsc.exe")]);
        assert_eq!(config.actions, [Action::new("Copy é", "Up", vec![])]);
        let right = GestureDef { codes: vec!["456".into(), "7863".into()], ..GestureDef::new("Right é") };
        let v = GestureDef {
            enabled: false,
            alias: Some("U".into()),
            special: Some("|D".into()),
            ..GestureDef::new("V")
        };
        assert_eq!(config.gestures, [right, v]);
        assert_eq!((report.apps, report.actions, report.gestures, report.samples), (1, 1, 2, 2));
    }

    #[test]
    fn bad_files_are_refused() {
        let error = |name: &str, bytes: &[u8]| import(name, bytes, ansi).err();
        assert_eq!(error("config.toml", b""), Some(ImportError::UnknownFile));
        assert_eq!(error("a.sxp", b"hello <GESTURE>"), Some(ImportError::NoSections));
        assert_eq!(error("STROKES.BIN", b"A {\n\x45\x60\n}"), None);
        assert_eq!(error("STROKES.BIN", b"\r\nhello\r\n"), Some(ImportError::NotAGesture { line: 2 }));
        assert_eq!(error("STROKES.BIN", b"A {\r\nB {\r\n}\r\n"), Some(ImportError::Nested { line: 2 }));
        assert_eq!(error("STROKES.BIN", b"A {\r\n}\r\nB {\r\n"), Some(ImportError::Unclosed { line: 3 }));
        assert_eq!(error("STROKES.BIN", b"A {\r\n\x4B\r\n}\r\n"), Some(ImportError::BadCode { line: 2 }));
    }
}
