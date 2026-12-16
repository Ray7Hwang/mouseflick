//! Commands in words: what kinds there are, what one does, what is wrong
//! with it.

use mouseflick_core::command::{
    Anchor, ClickKind, Command, ControlOp, MouseButton, MouseOp, Osd, Problem, ShowState, WindowOp,
};
use mouseflick_core::i18n::{Language, fill};
use mouseflick_core::keys::{self, KeyError};
use mouseflick_core::tile::Part;

use crate::words::{Words, known_keys, words};

/// The kinds of commands, in menu order: the group's title, and for each
/// kind its name and the command to start from.
pub fn kinds(w: &Words) -> [(&'static str, Vec<(&'static str, Command)>); 5] {
    let none = String::new;
    [
        (
            w.g_input,
            vec![
                (w.c_keys, Command::Keys { keys: none() }),
                (w.c_text, Command::Text { text: none() }),
                (
                    w.c_mouse,
                    Command::Mouse {
                        op: MouseOp::Click { button: MouseButton::Left, click: ClickKind::Single },
                    },
                ),
            ],
        ),
        (
            w.g_open,
            vec![
                (
                    w.c_run,
                    Command::Run { target: none(), args: none(), dir: none(), show: ShowState::Normal },
                ),
                (w.c_browser, Command::Browser),
                (w.c_mail, Command::Mail),
            ],
        ),
        (
            w.g_window,
            vec![
                (w.c_window, Command::Window { op: WindowOp::ToggleMaximize }),
                (
                    w.c_activate,
                    Command::Activate { class: none(), title: none(), pattern: false, wait_ms: 0 },
                ),
                (
                    w.c_message,
                    Command::Message {
                        post: true,
                        class: none(),
                        title: none(),
                        pattern: false,
                        msg: 0x0111,
                        wparam: 0,
                        lparam: 0,
                    },
                ),
            ],
        ),
        (
            w.g_tell,
            vec![
                (w.c_osd, Command::Osd(Osd::default())),
                (w.c_box, Command::MessageBox { title: none(), text: none() }),
                (w.c_confirm, Command::Confirm { title: none(), text: none() }),
                (w.c_sound, Command::Sound { file: none() }),
            ],
        ),
        (
            w.g_system,
            vec![
                (w.c_delay, Command::Delay { ms: 200 }),
                (w.c_monitor, Command::MonitorOff),
                (w.c_control, Command::Control { op: ControlOp::Settings }),
            ],
        ),
    ]
}

/// The name of a command's kind.
pub fn kind(command: &Command, w: &Words) -> &'static str {
    let all = kinds(w).into_iter().flat_map(|(_, kinds)| kinds);
    all.into_iter().find(|(_, c)| c.kind() == command.kind()).map_or("", |(name, _)| name)
}

/// A command of another kind that keeps what both have.
pub fn turned_into(from: &Command, mut to: Command) -> Command {
    if from.kind() == to.kind() {
        return from.clone();
    }
    let text = match from {
        Command::Text { text } | Command::MessageBox { text, .. } | Command::Confirm { text, .. } => {
            Some(text)
        }
        Command::Osd(osd) => Some(&osd.text),
        _ => None,
    };
    match &mut to {
        Command::Text { text: t }
        | Command::MessageBox { text: t, .. }
        | Command::Confirm { text: t, .. } => {
            *t = text.cloned().unwrap_or_default();
        }
        Command::Osd(osd) => osd.text = text.cloned().unwrap_or_default(),
        _ => {}
    }
    if let Command::Activate { class, title, pattern, .. } | Command::Message { class, title, pattern, .. } =
        from
        && let Command::Activate { class: c, title: t, pattern: p, .. }
        | Command::Message { class: c, title: t, pattern: p, .. } = &mut to
    {
        (*c, *t, *p) = (class.clone(), title.clone(), *pattern);
    }
    to
}

/// The window operations, in menu order.
pub fn window_ops(w: &Words) -> [(&'static str, WindowOp); 13] {
    [
        (w.w_toggle_max, WindowOp::ToggleMaximize),
        (w.w_max, WindowOp::Maximize),
        (w.w_min, WindowOp::Minimize),
        (w.w_restore, WindowOp::Restore),
        (w.w_close, WindowOp::Close),
        (w.w_topmost, WindowOp::ToggleTopmost),
        (w.w_tile, WindowOp::Tile { part: Part::Half }),
        (w.w_move, WindowOp::Move { x: 0, y: 0 }),
        (w.w_resize, WindowOp::Resize { w: 1280, h: 800 }),
        (w.w_next, WindowOp::NextMonitor { mouse: false }),
        (w.w_prev, WindowOp::PrevMonitor { mouse: false }),
        (w.w_primary, WindowOp::PrimaryMonitor { mouse: false }),
        (w.w_span, WindowOp::SpanMonitors),
    ]
}

/// The place of an operation among [`window_ops`].
pub fn window_op(op: &WindowOp, w: &Words) -> usize {
    let same = |o: &WindowOp| std::mem::discriminant(o) == std::mem::discriminant(op);
    window_ops(w).iter().position(|(_, o)| same(o)).unwrap_or(0)
}

pub fn anchors(w: &Words) -> [(&'static str, Anchor); 4] {
    [
        (w.anchor_start, Anchor::GestureStart),
        (w.anchor_end, Anchor::GestureEnd),
        (w.anchor_window, Anchor::Window),
        (w.anchor_screen, Anchor::Screen),
    ]
}

pub fn mouse_buttons(w: &Words) -> [(&'static str, MouseButton); 3] {
    [
        (w.left_button, MouseButton::Left),
        (w.middle_button, MouseButton::Middle),
        (w.right_button, MouseButton::Right),
    ]
}

pub fn click_kinds(w: &Words) -> [(&'static str, ClickKind); 4] {
    [
        (w.click_single, ClickKind::Single),
        (w.click_double, ClickKind::Double),
        (w.click_down, ClickKind::Down),
        (w.click_up, ClickKind::Up),
    ]
}

pub fn control_ops(w: &Words) -> [(&'static str, ControlOp); 6] {
    [
        (w.op_settings, ControlOp::Settings),
        (w.op_learn, ControlOp::Learn),
        (w.op_pause, ControlOp::Pause),
        (w.op_ignore, ControlOp::IgnoreNext),
        (w.op_reload, ControlOp::Reload),
        (w.op_quit, ControlOp::Quit),
    ]
}

/// The name a value has in one of the tables above.
pub fn label<T: PartialEq>(table: &[(&'static str, T)], value: &T) -> &'static str {
    table.iter().find(|(_, v)| v == value).map_or("", |(name, _)| name)
}

/// A key combination in the usual spelling; what cannot be read stays.
pub fn tidy_keys(text: &str) -> String {
    keys::parse(text).map_or_else(|_| text.trim().to_string(), |steps| keys::to_notation(&steps))
}

/// User text for showing: one line, not too long, in quotation marks.
fn quoted(text: &str, w: &Words) -> String {
    const MOST: usize = 16;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short: String = line.chars().take(MOST).collect();
    if line.chars().count() > MOST {
        short.push('…');
    }
    fill(w.d_quoted, &[&short])
}

/// The last part of a path; an address stays whole.
fn file_name(target: &str) -> &str {
    let target = target.trim().trim_matches('"');
    if target.contains("://") {
        return target;
    }
    target.rsplit(['\\', '/']).find(|part| !part.is_empty()).unwrap_or(target)
}

/// What a command does, in a few words.
pub fn short(command: &Command, w: &Words) -> String {
    let named = |template: &str, target: &str| fill(template, &[target]);
    match command {
        Command::Keys { keys } if keys.trim().is_empty() => w.no_keys.into(),
        Command::Keys { keys } => tidy_keys(keys),
        Command::Text { text } => named(w.d_type, &quoted(text, w)),
        Command::Run { target, .. } if target.trim().is_empty() => w.c_run.into(),
        Command::Run { target, .. } => named(w.d_run, file_name(target)),
        Command::Window { op: WindowOp::Tile { part } } => named(w.d_part, part.label()),
        Command::Window { op: WindowOp::Move { x, y } } => fill(w.d_move, &[&x.to_string(), &y.to_string()]),
        Command::Window { op: WindowOp::Resize { w: width, h } } => {
            fill(w.d_size, &[&width.to_string(), &h.to_string()])
        }
        Command::Window { op } => window_ops(w)[window_op(op, w)].0.into(),
        Command::Activate { class, title, .. } => {
            named(w.d_switch, &quoted(if title.is_empty() { class } else { title }, w))
        }
        Command::Message { msg, .. } => named(w.d_send, &format!("0x{msg:04X}")),
        Command::Osd(osd) => named(w.d_show, &quoted(&osd.text, w)),
        Command::MessageBox { text, .. } => named(w.d_show, &quoted(text, w)),
        Command::Confirm { text, .. } => named(w.d_ask, &quoted(text, w)),
        Command::Sound { file } => named(w.d_play, file_name(file)),
        Command::Delay { ms } => named(w.d_wait, &ms.to_string()),
        Command::Mouse { op: MouseOp::Click { button, click } } => {
            fill(w.d_mouse, &[label(&click_kinds(w), click), label(&mouse_buttons(w), button)])
        }
        Command::Mouse { op: MouseOp::Move { to, .. } } => named(w.d_pointer, label(&anchors(w), to)),
        Command::Control { op } => label(&control_ops(w), op).into(),
        Command::Browser | Command::Mail | Command::MonitorOff => kind(command, w).into(),
    }
}

/// What a command does, in a sentence.
fn sentence(command: &Command, language: Language) -> String {
    let w = words(language);
    match command {
        Command::Keys { keys } if !keys.trim().is_empty() => {
            let keys = tidy_keys(keys);
            known_keys(&keys, language).map_or_else(|| fill(w.d_keys, &[&keys]), str::to_string)
        }
        Command::Window { op: WindowOp::Tile { part } } => fill(w.d_tile, &[part.label()]),
        Command::Window { op: WindowOp::ToggleMaximize } => w.d_toggle_max.into(),
        Command::Window { op: WindowOp::ToggleTopmost } => w.d_topmost.into(),
        Command::Window { op: WindowOp::Minimize } => w.d_min.into(),
        _ => short(command, w),
    }
}

/// What a list of commands does.
pub fn list(commands: &[Command], language: Language) -> String {
    let w = words(language);
    match commands {
        [] => w.d_nothing.into(),
        [one] => sentence(one, language),
        [a, b] => fill(w.d_then, &[&short(a, w), &short(b, w)]),
        [a, rest @ ..] => {
            // English counts the rest, Chinese all of them.
            let count = if language == Language::English { rest.len() } else { commands.len() };
            fill(w.d_more, &[&short(a, w), &count.to_string()])
        }
    }
}

/// The same for a row of the list.
pub fn brief(commands: &[Command], language: Language) -> String {
    match commands {
        [one] => short(one, words(language)),
        _ => list(commands, language),
    }
}

/// What keeps a command from running.
pub fn problem(command: &Command, w: &Words) -> Option<String> {
    Some(match command.problem()? {
        Problem::Keys(KeyError::Empty) => w.p_keys.into(),
        Problem::Keys(KeyError::Unknown(key)) => fill(w.p_unknown_key, &[&key]),
        Problem::Keys(KeyError::NotModifier(key)) => fill(w.p_not_modifier, &[&key]),
        Problem::NoText => w.p_text.into(),
        Problem::NothingToRun => w.p_run.into(),
        Problem::NoWindow => w.p_window.into(),
        Problem::NoSound => w.p_sound.into(),
        Problem::BadSize => w.p_size.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_place_in_the_menu() {
        let w = words(Language::English);
        let mut names: Vec<&str> =
            kinds(w).iter().flat_map(|(_, k)| k.iter().map(|(_, c)| c.kind())).collect();
        assert_eq!(names.len(), 16);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 16);
    }

    #[test]
    fn descriptions() {
        let keys = |k: &str| Command::Keys { keys: k.into() };
        let cn = Language::SimplifiedChinese;
        assert_eq!(list(&[keys("ctrl+c")], cn), "复制选中的内容");
        assert_eq!(
            list(&[keys("Ctrl+F9")], Language::English),
            "Presses Ctrl+F9; the program that gets it decides what happens"
        );
        assert_eq!(list(&[keys("Ctrl+A"), keys("Ctrl+C")], cn), "Ctrl+A，然后Ctrl+C");
        assert_eq!(list(&[keys("F1"), keys("F2"), keys("F3")], Language::English), "F1 and 2 more");
        assert_eq!(list(&[], cn), "什么都不做：挡掉这个手势");
        let tile = Command::Window { op: WindowOp::Tile { part: Part::Third } };
        assert_eq!(brief(&[tile], cn), "占屏幕 1/3");
        let open = Command::Run {
            target: r"C:\Windows\notepad.exe".into(),
            args: String::new(),
            dir: String::new(),
            show: ShowState::Normal,
        };
        assert_eq!(brief(&[open], Language::English), "Opens notepad.exe");
    }

    #[test]
    fn another_kind_keeps_the_text() {
        let from = Command::Text { text: "hi".into() };
        let to = Command::Confirm { title: String::new(), text: String::new() };
        assert_eq!(turned_into(&from, to), Command::Confirm { title: String::new(), text: "hi".into() });
    }

    #[test]
    fn problems_in_words() {
        let w = words(Language::English);
        assert_eq!(
            problem(&Command::Keys { keys: "Ctrl+Nope".into() }, w).unwrap(),
            "There is no key “Nope”"
        );
        assert_eq!(problem(&Command::Browser, w), None);
    }
}
