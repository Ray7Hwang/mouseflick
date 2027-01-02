//! Forms. Each is described once, as rows bound to the values they edit:
//! showing a form reads the values through the rows, and an edit made in
//! the window is written back through the same row.

use std::fmt::Display;
use std::ops::RangeInclusive;

use mouseflick_core::command::{Command, HAlign, MouseOp, Rgb, ShowState, VAlign, WindowOp};
use mouseflick_core::config::{App, Appearance, Button, Config, IdKind, IgnoreKey, Strictness};
use mouseflick_core::i18n::{Language, fill};
use mouseflick_core::mice::{BUILT_IN, Mice, Mouse};
use mouseflick_core::tile::Part;

use crate::words::Words;
use crate::{Control, describe, gestures};

/// Colours to pick with one click. The first is MouseFlick's own; the same
/// are in `form.slint`.
pub const SWATCHES: [Rgb; 5] =
    [Rgb::ACCENT, Rgb(0xE5, 0x48, 0x4D), Rgb(0xF5, 0xA5, 0x24), Rgb(0x30, 0xA4, 0x6C), Rgb(0x8E, 0x4E, 0xC6)];

/// Something other than a value of the config that a row stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Autostart,
    Import,
    Export,
    OpenFolder,
    Restore,
    ProgramUp,
    ProgramDelete,
    GestureName,
    GestureDelete,
    Keys(usize),
    Kind(usize),
    PickWindow,
    AddRule,
    /// Between clicking and moving the pointer.
    MouseOp(usize),
    File(usize),
}

type Pick<'a> = Box<dyn FnOnce(usize) + 'a>;
type Write<'a> = Box<dyn FnOnce(&str) -> Result<(), String> + 'a>;

/// What a row edits.
enum Value<'a> {
    Note,
    Switch(&'a mut bool),
    /// One of a few: which, and how to choose another.
    Choice {
        options: Vec<&'static str>,
        pick: usize,
        choose: Pick<'a>,
        menu: bool,
    },
    Text {
        shown: String,
        write: Write<'a>,
    },
    Number {
        shown: String,
        unit: &'static str,
        write: Write<'a>,
    },
    /// A colour, and what to say about a text that is none.
    Color(&'a mut Rgb, &'static str),
    /// Text with a button that fills it in.
    Filled {
        shown: String,
        write: Write<'a>,
        deed: Deed,
    },
    /// A switch or a button for something outside the config.
    OutsideSwitch(bool, Deed),
    OutsideText(String, Deed),
    OutsideChoice {
        options: Vec<&'static str>,
        pick: usize,
        /// Shown when nothing is picked.
        none: &'static str,
        deed: Deed,
    },
    Button {
        text: &'static str,
        danger: bool,
        deed: Deed,
    },
}

pub struct Line<'a> {
    title: String,
    hint: String,
    placeholder: &'static str,
    error: Option<String>,
    value: Value<'a>,
}

impl<'a> Line<'a> {
    fn new(title: impl Into<String>, value: Value<'a>) -> Line<'a> {
        Line { title: title.into(), hint: String::new(), placeholder: "", error: None, value }
    }

    fn hint(self, hint: impl Into<String>) -> Line<'a> {
        Line { hint: hint.into(), ..self }
    }

    fn placeholder(self, placeholder: &'static str) -> Line<'a> {
        Line { placeholder, ..self }
    }

    fn error(self, error: Option<String>) -> Line<'a> {
        Line { error, ..self }
    }

    /// What to show.
    pub fn row(&self) -> Row {
        let mut row = Row {
            title: self.title.clone(),
            hint: self.hint.clone(),
            unit: self.placeholder,
            error: self.error.clone().unwrap_or_default(),
            ..Row::default()
        };
        match &self.value {
            Value::Note => {}
            Value::Switch(on) => (row.control, row.on) = (Control::Switch, **on),
            Value::OutsideSwitch(on, _) => (row.control, row.on) = (Control::Switch, *on),
            Value::Choice { options, pick, menu, .. } => {
                row.control = if *menu { Control::Menu } else { Control::Segments };
                row.value = options.get(*pick).copied().unwrap_or_default().to_string();
                (row.options, row.pick) = (options.clone(), i32::try_from(*pick).unwrap_or(-1));
            }
            Value::OutsideChoice { options, pick, none, .. } => {
                row.control = Control::Menu;
                row.value = options.get(*pick).copied().unwrap_or(none).to_string();
                (row.options, row.pick) = (options.clone(), i32::try_from(*pick).unwrap_or(-1));
            }
            Value::Text { shown, .. } | Value::OutsideText(shown, _) => {
                (row.control, row.value) = (Control::Text, shown.clone());
            }
            Value::Number { shown, unit, .. } => {
                (row.control, row.value, row.unit) = (Control::Number, shown.clone(), unit);
            }
            Value::Color(color, _) => {
                (row.control, row.value) = (Control::Color, color.to_string());
                row.pick = SWATCHES.iter().position(|s| s == *color).map_or(-1, |i| i as i32);
            }
            Value::Filled { shown, deed, .. } => {
                row.control = if matches!(deed, Deed::Keys(_)) { Control::Keys } else { Control::File };
                row.value.clone_from(shown);
            }
            Value::Button { text, danger, .. } => {
                (row.control, row.value, row.on) = (Control::Button, text.to_string(), *danger);
            }
        }
        row
    }

    /// Carry out what was done to the row. `Err` says why a text will not
    /// do; nothing is changed then.
    pub fn apply(self, input: Input) -> Result<Option<Deed>, String> {
        match (self.value, input) {
            (Value::Switch(value), Input::Switch(on)) => *value = on,
            (Value::Choice { options, choose, .. }, Input::Pick(i)) if i < options.len() => choose(i),
            (
                Value::Text { write, .. } | Value::Number { write, .. } | Value::Filled { write, .. },
                Input::Text(text),
            ) => write(text)?,
            (Value::Color(color, why), Input::Text(text)) => {
                *color = text.parse().map_err(|_| why.to_string())?
            }
            (Value::Color(color, _), Input::Pick(i)) if i < SWATCHES.len() => *color = SWATCHES[i],
            (Value::Filled { deed, .. } | Value::Button { deed, .. }, Input::Press) => return Ok(Some(deed)),
            (Value::OutsideSwitch(_, deed), Input::Switch(_))
            | (Value::OutsideText(_, deed), Input::Text(_))
            | (Value::OutsideChoice { deed, .. }, Input::Pick(_)) => {
                return Ok(Some(deed));
            }
            _ => {}
        }
        Ok(None)
    }
}

/// What was done to a row in the window.
#[derive(Debug, Clone, Copy)]
pub enum Input<'a> {
    Text(&'a str),
    Switch(bool),
    Pick(usize),
    Press,
}

/// A row as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub control: Control,
    pub title: String,
    pub hint: String,
    pub value: String,
    pub on: bool,
    pub options: Vec<&'static str>,
    pub pick: i32,
    pub unit: &'static str,
    pub error: String,
}

impl Default for Row {
    fn default() -> Row {
        Row {
            control: Control::Note,
            title: String::new(),
            hint: String::new(),
            value: String::new(),
            on: false,
            options: Vec::new(),
            pick: -1,
            unit: "",
            error: String::new(),
        }
    }
}

/// What is above a group: its title, whether it can be moved, and removed.
pub type Head = (String, bool, bool);

/// Rows that belong together.
pub struct Group<'a> {
    pub title: String,
    pub movable: bool,
    pub removable: bool,
    pub lines: Vec<Line<'a>>,
}

impl<'a> Group<'a> {
    fn new(title: impl Into<String>, lines: Vec<Line<'a>>) -> Group<'a> {
        Group { title: title.into(), movable: false, removable: false, lines }
    }
}

fn switch(value: &mut bool) -> Value<'_> {
    Value::Switch(value)
}

/// One of a table's values.
fn choice<'a, T: PartialEq + Clone + 'a>(
    value: &'a mut T,
    table: impl IntoIterator<Item = (&'static str, T)>,
    menu: bool,
) -> Value<'a> {
    let (options, values): (Vec<&'static str>, Vec<T>) = table.into_iter().unzip();
    let pick = values.iter().position(|v| v == value).unwrap_or(usize::MAX);
    Value::Choice { options, pick, choose: Box::new(move |i| *value = values[i].clone()), menu }
}

fn text(value: &mut String) -> Value<'_> {
    Value::Text {
        shown: value.clone(),
        write: Box::new(|text| {
            *value = text.to_string();
            Ok(())
        }),
    }
}

/// Several short texts in one line, with commas between them.
fn list(value: &mut Vec<String>) -> Value<'_> {
    Value::Text {
        shown: value.join(", "),
        write: Box::new(|text| {
            let parts = text.split([',', '，', '、']).map(str::trim);
            *value = parts.filter(|part| !part.is_empty()).map(String::from).collect();
            Ok(())
        }),
    }
}

/// Text that may have several lines, written with `\n`, `\t` and `\\`.
fn lines_of_text(value: &mut String) -> Value<'_> {
    Value::Text {
        shown: escape(value),
        write: Box::new(|text| {
            *value = unescape(text);
            Ok(())
        }),
    }
}

/// A number within limits.
fn number<'a, T>(
    value: &'a mut T,
    limits: RangeInclusive<T>,
    unit: &'static str,
    w: &'static Words,
) -> Value<'a>
where
    T: Display + Copy + PartialOrd + TryFrom<i64> + 'a,
{
    Value::Number {
        shown: value.to_string(),
        unit,
        write: Box::new(move |text| {
            let number = parse_whole(text).and_then(|n| T::try_from(n).ok()).filter(|n| limits.contains(n));
            *value = number
                .ok_or_else(|| fill(w.p_number, &[&limits.start().to_string(), &limits.end().to_string()]))?;
            Ok(())
        }),
    }
}

/// A whole number: decimal, or hexadecimal with `0x`.
fn parse_whole(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, digits) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let number = match digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        // Not `+5` or a second minus.
        None if digits.starts_with(|c: char| c.is_ascii_digit()) => digits.parse().ok()?,
        None => return None,
    };
    Some(sign * number)
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            // A lone backslash, as in a path, stays one.
            Some('\\') | None => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
        }
    }
    out
}

const PIXELS: RangeInclusive<i32> = -32_768..=32_767;
const WAIT: RangeInclusive<u32> = 0..=600_000;

/// The steps of an action, a group each.
pub fn commands<'a>(commands: &'a mut [Command], w: &'static Words) -> Vec<Group<'a>> {
    if commands.is_empty() {
        return vec![Group::new("", vec![Line::new(w.blocks, Value::Note)])];
    }
    let only = commands.len() == 1;
    let names: Vec<&'static str> =
        describe::kinds(w).into_iter().flat_map(|(_, kinds)| kinds).map(|(name, _)| name).collect();
    let groups = commands.iter_mut().enumerate().map(|(i, command)| {
        let pick = names.iter().position(|n| *n == describe::kind(command, w)).unwrap_or(0);
        let kind = Value::OutsideChoice { options: names.clone(), pick, none: "", deed: Deed::Kind(i) };
        let mut lines = vec![Line::new(w.f_what, kind)];
        lines.extend(command_lines(i, command, w));
        let title = if only { String::new() } else { fill(w.step, &[&(i + 1).to_string()]) };
        Group { title, movable: !only, removable: !only, lines }
    });
    groups.collect()
}

fn command_lines<'a>(index: usize, command: &'a mut Command, w: &'static Words) -> Vec<Line<'a>> {
    let problem = describe::problem(command, w);
    let wildcards = |pattern| Line::new(w.rule_pattern, switch(pattern));
    match command {
        Command::Keys { keys } => {
            let Value::Text { shown, write } = text(keys) else { return Vec::new() };
            let value = Value::Filled { shown, write, deed: Deed::Keys(index) };
            vec![Line::new(w.f_keys, value).hint(w.f_keys_hint).error(problem)]
        }
        Command::Text { text } => {
            vec![Line::new(w.f_text, lines_of_text(text)).hint(w.f_text_hint).error(problem)]
        }
        Command::Run { target, args, dir, show } => {
            let Value::Text { shown, write } = text(target) else { return Vec::new() };
            let value = Value::Filled { shown, write, deed: Deed::File(index) };
            let states = [
                (w.show_normal, ShowState::Normal),
                (w.w_max, ShowState::Maximized),
                (w.w_min, ShowState::Minimized),
                (w.show_hidden, ShowState::Hidden),
            ];
            vec![
                Line::new(w.f_target, value).hint(w.f_target_hint).error(problem),
                Line::new(w.f_args, text(args)).placeholder(w.f_optional),
                Line::new(w.f_dir, text(dir)).placeholder(w.f_optional),
                Line::new(w.f_show, choice(show, states, true)),
            ]
        }
        Command::Window { op } => window_lines(op, problem, w),
        Command::Activate { class, title, pattern, wait_ms } => vec![
            Line::new(w.f_title, text(title)).error(problem),
            Line::new(w.f_class, text(class)).placeholder(w.f_optional),
            wildcards(pattern),
            Line::new(w.f_wait, number(wait_ms, WAIT, w.ms, w)),
        ],
        Command::Message { post, class, title, pattern, msg, wparam, lparam } => {
            let mut message = number(msg, 0..=0xFFFF, "", w);
            if let Value::Number { shown, .. } = &mut message {
                *shown = format!("0x{:04X}", parse_whole(shown).unwrap_or_default());
            }
            vec![
                Line::new(w.f_message, message),
                Line::new("wParam", number(wparam, i64::MIN..=i64::MAX, "", w)),
                Line::new("lParam", number(lparam, i64::MIN..=i64::MAX, "", w)),
                Line::new(w.f_title, text(title)).placeholder(w.f_optional),
                Line::new(w.f_class, text(class)).placeholder(w.f_optional),
                wildcards(pattern),
                Line::new(w.f_post, switch(post)),
            ]
        }
        Command::Osd(osd) => vec![
            Line::new(w.f_text, lines_of_text(&mut osd.text)).hint(w.f_text_hint),
            Line::new(w.f_duration, number(&mut osd.duration_ms, 100..=60_000, w.ms, w)),
            Line::new(w.f_size, number(&mut osd.size, 6..=300, w.points, w)),
            Line::new(w.f_font, text(&mut osd.font)).placeholder(w.f_font_hint),
            Line::new(w.f_color, Value::Color(&mut osd.color, w.p_color)),
            Line::new(
                w.f_h_place,
                choice(
                    &mut osd.h_align,
                    [(w.left, HAlign::Left), (w.middle, HAlign::Center), (w.right, HAlign::Right)],
                    false,
                ),
            ),
            Line::new(
                w.f_v_place,
                choice(
                    &mut osd.v_align,
                    [(w.top, VAlign::Top), (w.middle, VAlign::Center), (w.bottom, VAlign::Bottom)],
                    false,
                ),
            ),
        ],
        Command::MessageBox { title, text: body } | Command::Confirm { title, text: body } => vec![
            Line::new(w.f_text, lines_of_text(body)).hint(w.f_text_hint),
            Line::new(w.f_heading, text(title)).placeholder(w.f_optional),
        ],
        Command::Sound { file } => {
            let Value::Text { shown, write } = text(file) else { return Vec::new() };
            let value = Value::Filled { shown, write, deed: Deed::File(index) };
            vec![Line::new(w.f_file, value).placeholder(".wav").error(problem)]
        }
        Command::Delay { ms } => vec![Line::new(w.f_time, number(ms, WAIT, w.ms, w))],
        Command::Mouse { op } => mouse_lines(index, op, w),
        Command::Control { op } => vec![Line::new(w.f_operation, choice(op, describe::control_ops(w), true))],
        Command::Browser | Command::Mail | Command::MonitorOff => Vec::new(),
    }
}

/// The operation is chosen in the first row, and has rows of its own. Both
/// need the same value, so the rows of the operation come from a copy that
/// is written back whole.
fn window_lines<'a>(op: &'a mut WindowOp, problem: Option<String>, w: &'static Words) -> Vec<Line<'a>> {
    let cell = std::rc::Rc::new(std::cell::RefCell::new(op));
    let now = **cell.borrow();
    let set = {
        let cell = cell.clone();
        move |new: WindowOp| **cell.borrow_mut() = new
    };
    let ops = describe::window_ops(w);
    let choose = {
        let set = set.clone();
        move |i: usize| set(ops[i].1)
    };
    let mut out = vec![
        Line::new(
            w.f_operation,
            Value::Choice {
                options: ops.iter().map(|(name, _)| *name).collect(),
                pick: describe::window_op(&now, w),
                choose: Box::new(choose),
                menu: true,
            },
        )
        .error(problem),
    ];
    let mut whole =
        |title: &str, value: i32, limits: RangeInclusive<i32>, make: fn(WindowOp, i32) -> WindowOp| {
            let set = set.clone();
            let write = move |text: &str| {
                let mut new = value;
                let Value::Number { write, .. } = number(&mut new, limits, w.px, w) else { return Ok(()) };
                write(text)?;
                set(make(now, new));
                Ok(())
            };
            out.push(Line::new(
                title,
                Value::Number { shown: value.to_string(), unit: w.px, write: Box::new(write) },
            ));
        };
    match now {
        WindowOp::Move { x, y } => {
            whole(w.f_x, x, PIXELS, |op, x| {
                if let WindowOp::Move { y, .. } = op { WindowOp::Move { x, y } } else { op }
            });
            whole(w.f_y, y, PIXELS, |op, y| {
                if let WindowOp::Move { x, .. } = op { WindowOp::Move { x, y } } else { op }
            });
        }
        WindowOp::Resize { w: width, h } => {
            let limits = 1..=32_767;
            whole(w.f_width, width, limits.clone(), |op, w| {
                if let WindowOp::Resize { h, .. } = op { WindowOp::Resize { w, h } } else { op }
            });
            whole(w.f_height, h, limits, |op, h| {
                if let WindowOp::Resize { w, .. } = op { WindowOp::Resize { w, h } } else { op }
            });
        }
        WindowOp::Tile { part } => out.push(Line::new(
            w.f_share,
            Value::Choice {
                options: Part::ALL.iter().map(|p| p.label()).collect(),
                pick: Part::ALL.iter().position(|p| *p == part).unwrap_or(0),
                choose: Box::new(move |i| set(WindowOp::Tile { part: Part::ALL[i] })),
                menu: false,
            },
        )),
        WindowOp::NextMonitor { mouse }
        | WindowOp::PrevMonitor { mouse }
        | WindowOp::PrimaryMonitor { mouse } => {
            let carry = move |i: usize| {
                let mouse = i == 1;
                set(match now {
                    WindowOp::NextMonitor { .. } => WindowOp::NextMonitor { mouse },
                    WindowOp::PrevMonitor { .. } => WindowOp::PrevMonitor { mouse },
                    _ => WindowOp::PrimaryMonitor { mouse },
                });
            };
            let options = vec![w.no, w.yes];
            let value =
                Value::Choice { options, pick: usize::from(mouse), choose: Box::new(carry), menu: false };
            out.push(Line::new(w.f_carry, value));
        }
        _ => {}
    }
    out
}

fn mouse_lines<'a>(index: usize, op: &'a mut MouseOp, w: &'static Words) -> Vec<Line<'a>> {
    let pick = usize::from(matches!(op, MouseOp::Move { .. }));
    let which = Value::OutsideChoice {
        options: vec![w.m_click, w.m_move],
        pick,
        none: "",
        deed: Deed::MouseOp(index),
    };
    let mut out = vec![Line::new(w.f_operation, which)];
    out.extend(match op {
        MouseOp::Click { button, click } => vec![
            Line::new(w.f_button, choice(button, describe::mouse_buttons(w), true)),
            Line::new(w.f_click, choice(click, describe::click_kinds(w), true)),
        ],
        MouseOp::Move { to, x, y } => vec![
            Line::new(w.f_to, choice(to, describe::anchors(w), true)),
            Line::new(w.f_x, number(x, PIXELS, w.px, w)),
            Line::new(w.f_y, number(y, PIXELS, w.px, w)),
        ],
    });
    out
}

/// The settings of a program. Group 0 is the program, then a group for each
/// rule, then what can be done with it.
pub fn program<'a>(app: &'a mut App, is_first: bool, w: &'static Words) -> Vec<Group<'a>> {
    let mut first = vec![Line::new(w.program_name, text(&mut app.name))];
    let off = app.exclude;
    first.push(Line::new(w.program_off, switch(&mut app.exclude)).hint(w.program_off_hint));
    if !off {
        first.push(Line::new(w.program_global, switch(&mut app.use_defaults)).hint(w.program_global_hint));
    }
    let mut groups = vec![Group::new("", first)];
    if app.matchers.is_empty() {
        groups.push(Group::new(w.known_by, vec![Line::new(w.no_rules, Value::Note)]));
    }
    for rule in &mut app.matchers {
        let kinds = [(w.rule_exe, IdKind::Exe), (w.rule_class, IdKind::Class), (w.rule_title, IdKind::Title)];
        let placeholder = if rule.kind == IdKind::Exe { "firefox.exe" } else { "" };
        let empty = rule.value.trim().is_empty().then(|| w.no_rules.to_string());
        let lines = vec![
            Line::new(w.known_by, choice(&mut rule.kind, kinds, true)),
            Line::new(w.rule_value, text(&mut rule.value)).placeholder(placeholder).error(empty),
            Line::new(w.rule_pattern, switch(&mut rule.pattern)),
        ];
        groups.push(Group { title: " ".into(), movable: false, removable: true, lines });
    }
    let find = vec![
        Line::new(w.pick_line, Value::Button { text: w.b_pick, danger: false, deed: Deed::PickWindow }),
        Line::new(
            w.rule_line,
            Value::OutsideChoice {
                options: vec![w.rule_exe, w.rule_class, w.rule_title],
                pick: usize::MAX,
                none: w.choose,
                deed: Deed::AddRule,
            },
        ),
    ];
    groups.push(Group::new("", find));
    let mut last = Vec::new();
    if !is_first {
        let up = Value::Button { text: w.b_move_up, danger: false, deed: Deed::ProgramUp };
        last.push(Line::new(w.program_order, up).hint(w.program_order_hint));
    }
    let delete = Value::Button { text: w.b_delete, danger: true, deed: Deed::ProgramDelete };
    last.push(Line::new(w.program_delete, delete));
    groups.push(Group::new("", last));
    groups
}

/// The entry of a gesture in the library. Only the gesture: what it does is
/// up to the actions.
pub fn library_entry<'a>(config: &'a mut Config, name: &str, w: &'static Words) -> Vec<Group<'a>> {
    let mut groups = Vec::new();
    let Some(entry) = config.gesture_mut(name) else { return groups };
    if !entry.codes.is_empty() {
        let codes = format!("{}: {}", w.l_codes, entry.codes.join(", "));
        groups.push(Group::new("", vec![Line::new(codes, Value::Note)]));
    }
    let alias = &mut entry.alias;
    let alias = Value::Text {
        shown: alias.clone().unwrap_or_default(),
        write: Box::new(move |text| {
            *alias = Some(text.trim().to_string()).filter(|a| !a.is_empty());
            Ok(())
        }),
    };
    let delete = Value::Button { text: w.b_delete, danger: true, deed: Deed::GestureDelete };
    groups.push(Group::new(
        "",
        vec![
            Line::new(w.program_name, Value::OutsideText(entry.name.clone(), Deed::GestureName)),
            Line::new(w.l_alias, alias).placeholder(w.l_alias_hint),
            Line::new(w.l_enabled, switch(&mut entry.enabled)),
            Line::new(w.l_delete, delete),
        ],
    ));
    groups
}

/// What a mouse is called: by the user, by itself, or just by number.
pub fn mouse_name(config: &Config, mice: &Mice, mouse: &Mouse, w: &Words) -> String {
    if let Some(named) = config.mice.iter().find(|m| m.id == mouse.id && !m.name.trim().is_empty()) {
        return named.name.clone();
    }
    if mouse.id == BUILT_IN {
        return w.built_in.into();
    }
    if !mouse.product.is_empty() {
        return mouse.product.clone();
    }
    let others = mice.mice.iter().filter(|m| m.id != BUILT_IN);
    let number = others.take_while(|m| m.id != mouse.id).count() + 1;
    fill(w.mouse_n, &[&number.to_string()])
}

/// What the preferences page shows besides the config.
pub struct Around<'a> {
    pub mice: &'a Mice,
    pub autostart: bool,
}

pub fn preferences<'a>(config: &'a mut Config, around: &Around, w: &'static Words) -> Vec<Group<'a>> {
    let mice: Vec<(String, String, String)> = around
        .mice
        .mice
        .iter()
        .map(|m| {
            let speed = m.speed.map_or(w.s_mouse_unset.into(), |s| fill(w.s_mouse_hint, &[&s.to_string()]));
            let hint = if m.id == around.mice.current { fill(w.s_in_use, &[&speed]) } else { speed };
            (m.id.clone(), mouse_name(config, around.mice, m, w), hint)
        })
        .collect();
    let Config { preferences: p, mice: names, .. } = config;

    let buttons =
        Button::ALL.into_iter().filter(|b| *b != Button::Left).map(|b| (gestures::button_name(b, w), b));
    let ignore = [
        ("Ctrl", IgnoreKey::Ctrl),
        ("Shift", IgnoreKey::Shift),
        ("Alt", IgnoreKey::Alt),
        (w.s_none, IgnoreKey::None),
    ];
    let mut threshold = p.move_threshold_px.round() as u32;
    let threshold = {
        let shown = threshold.to_string();
        let target = &mut p.move_threshold_px;
        let write = move |text: &str| {
            let Value::Number { write, .. } = number(&mut threshold, 1..=200, w.px, w) else { return Ok(()) };
            write(text)?;
            *target = f64::from(threshold);
            Ok(())
        };
        Value::Number { shown, unit: w.px, write: Box::new(write) }
    };
    let drawing = vec![
        Line::new(w.s_trigger, choice(&mut p.trigger_button, buttons, true)),
        Line::new(
            w.s_recognizer,
            choice(
                &mut p.recognizer,
                [(w.s_relaxed, Strictness::Relaxed), (w.s_strict, Strictness::Strict)],
                false,
            ),
        )
        .hint(w.s_recognizer_hint),
        Line::new(w.s_threshold, threshold),
        Line::new(w.s_timeout, number(&mut p.gesture_timeout_ms, 0..=10_000, w.ms, w)).hint(w.s_timeout_hint),
        Line::new(w.s_ignore, choice(&mut p.ignore_key, ignore, false)).hint(w.s_ignore_hint),
        Line::new(w.s_exclusive, switch(&mut p.exclusive)),
    ];
    let with_trail = p.show_trail;
    let mut screen = vec![Line::new(w.s_trail, switch(&mut p.show_trail))];
    if with_trail {
        screen.push(Line::new(w.s_trail_color, Value::Color(&mut p.trail_color, w.p_color)));
        screen.push(Line::new(w.s_trail_width, number(&mut p.trail_width, 1..=64, w.px, w)));
    }
    let with_name = p.show_action_name;
    screen.push(Line::new(w.s_name, switch(&mut p.show_action_name)));
    if with_trail || with_name {
        screen.push(Line::new(w.s_unseen, switch(&mut p.hide_from_capture)).hint(w.s_unseen_hint));
    }
    screen.push(Line::new(w.s_learn, switch(&mut p.learn_prompt)));

    let remember = p.remember_pointer_speed;
    let mut mouse =
        vec![Line::new(w.s_remember, switch(&mut p.remember_pointer_speed)).hint(w.s_remember_hint)];
    if remember {
        // All rows can change the one list of names.
        let names = std::rc::Rc::new(std::cell::RefCell::new(names));
        for (id, shown, hint) in mice {
            let names = names.clone();
            let write = move |text: &str| {
                use mouseflick_core::config::MouseName;
                let mut names = names.borrow_mut();
                names.retain(|n| n.id != id);
                if !text.trim().is_empty() {
                    names.push(MouseName { id, name: text.to_string() });
                }
                Ok(())
            };
            mouse.push(Line::new(hint, Value::Text { shown, write: Box::new(write) }));
        }
    }

    let with_quick = p.quick_clicks;
    let mut quick =
        vec![Line::new(w.s_quick_clicks, switch(&mut p.quick_clicks)).hint(w.s_quick_clicks_hint)];
    if with_quick {
        quick.push(Line::new(w.s_quick_except, list(&mut p.quick_clicks_except)).hint(w.s_quick_except_hint));
    }
    quick.push(Line::new(w.s_menus, switch(&mut p.ready_menus)).hint(w.s_menus_hint));

    let languages = [(w.s_system, None)].into_iter().chain(Language::ALL.map(|l| (l.name(), Some(l))));
    let looks =
        [(w.s_system, Appearance::System), (w.s_light, Appearance::Light), (w.s_dark, Appearance::Dark)];
    let button = |text, danger, deed| Value::Button { text, danger, deed };
    vec![
        Group::new(w.s_look, vec![Line::new(w.s_appearance, choice(&mut p.appearance, looks, false))]),
        Group::new(w.s_drawing, drawing),
        Group::new(w.s_screen, screen),
        Group::new(
            w.s_windows,
            vec![Line::new(w.s_tile_edge, switch(&mut p.tile_to_edge)).hint(w.s_tile_edge_hint)],
        ),
        Group::new(w.s_mouse, mouse),
        Group::new(w.s_quick, quick),
        Group::new(
            w.s_program,
            vec![
                Line::new(w.s_language, choice(&mut p.language, languages, true)),
                Line::new(w.s_autostart, Value::OutsideSwitch(around.autostart, Deed::Autostart)),
                Line::new(w.s_tray, switch(&mut p.show_tray_icon)).hint(w.s_tray_hint),
                Line::new(w.s_log, switch(&mut p.log_strokes)).hint(w.s_log_hint),
            ],
        ),
        Group::new(
            w.s_files,
            vec![
                Line::new(w.s_import, button(w.b_choose, false, Deed::Import)).hint(w.s_import_hint),
                Line::new(w.s_export, button(w.b_save, false, Deed::Export)).hint(w.s_export_hint),
                Line::new(w.s_folder, button(w.b_open, false, Deed::OpenFolder)),
                Line::new(w.s_restore, button(w.b_restore, true, Deed::Restore)).hint(w.s_restore_hint),
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use mouseflick_core::mice::Mouse;

    use super::*;
    use crate::words::words;

    fn w() -> &'static Words {
        words(Language::English)
    }

    /// Do something to the row with this title.
    fn act(groups: Vec<Group>, title: &str, input: Input) -> Result<Option<Deed>, String> {
        let line = groups.into_iter().flat_map(|g| g.lines).find(|l| l.title == title);
        line.unwrap_or_else(|| panic!("no row {title}")).apply(input)
    }

    fn row(groups: Vec<Group>, title: &str) -> Row {
        groups.iter().flat_map(|g| &g.lines).find(|l| l.title == title).unwrap().row()
    }

    #[test]
    fn numbers_are_checked() {
        let mut list = vec![Command::Delay { ms: 200 }];
        assert_eq!(row(commands(&mut list, w()), "Time").value, "200");
        act(commands(&mut list, w()), "Time", Input::Text(" 350 ")).unwrap();
        assert_eq!(list[0], Command::Delay { ms: 350 });
        for wrong in ["", "-1", "x", "99999999", "1.5"] {
            assert!(act(commands(&mut list, w()), "Time", Input::Text(wrong)).is_err(), "{wrong}");
        }
        assert_eq!(list[0], Command::Delay { ms: 350 });
    }

    #[test]
    fn window_operations() {
        let mut list = vec![Command::Window { op: WindowOp::Close }];
        let resize = describe::window_op(&WindowOp::Resize { w: 0, h: 0 }, w());
        act(commands(&mut list, w()), "Operation", Input::Pick(resize)).unwrap();
        act(commands(&mut list, w()), "Width", Input::Text("900")).unwrap();
        act(commands(&mut list, w()), "Height", Input::Text("700")).unwrap();
        assert_eq!(list[0], Command::Window { op: WindowOp::Resize { w: 900, h: 700 } });
        let tile = describe::window_op(&WindowOp::Tile { part: Part::Half }, w());
        act(commands(&mut list, w()), "Operation", Input::Pick(tile)).unwrap();
        act(commands(&mut list, w()), "Share", Input::Pick(2)).unwrap();
        assert_eq!(list[0], Command::Window { op: WindowOp::Tile { part: Part::TwoThirds } });
    }

    #[test]
    fn every_command_shows_its_rows() {
        for (_, kinds) in describe::kinds(w()) {
            for (_, command) in kinds {
                let before = vec![command];
                let mut after = before.clone();
                for group in commands(&mut after, w()) {
                    for line in group.lines {
                        let row = line.row();
                        // Writing back what is shown changes nothing.
                        if matches!(
                            row.control,
                            Control::Text | Control::Number | Control::Color | Control::Keys
                        ) {
                            line.apply(Input::Text(&row.value)).unwrap();
                        } else if row.pick >= 0 {
                            line.apply(Input::Pick(row.pick as usize)).unwrap();
                        }
                    }
                }
                assert_eq!(before, after);
            }
        }
    }

    #[test]
    fn text_in_one_line() {
        for text in ["a\nb\tc", r"C:\new\table", r"\\server", "plain"] {
            assert_eq!(unescape(&escape(text)), text);
        }
        // Typed without thinking of escapes.
        assert_eq!(unescape(r"C:\Windows"), r"C:\Windows");
        assert_eq!(parse_whole("0x1F"), Some(31));
        assert_eq!(parse_whole("-12"), Some(-12));
        assert_eq!(parse_whole("--12"), None);
        assert_eq!(parse_whole("+12"), None);
    }

    #[test]
    fn preferences_are_written_back() {
        let mut config = Config::default();
        let mice = Mice {
            current: "A".into(),
            mice: vec![
                Mouse { id: BUILT_IN.into(), product: String::new(), speed: Some(10) },
                Mouse { id: "A".into(), product: String::new(), speed: Some(4) },
            ],
        };
        let around = Around { mice: &mice, autostart: true };
        act(preferences(&mut config, &around, w()), "Starts after moving", Input::Text("25")).unwrap();
        assert_eq!(config.preferences.move_threshold_px, 25.0);
        act(preferences(&mut config, &around, w()), "Language", Input::Pick(2)).unwrap();
        assert_eq!(config.preferences.language, Some(Language::TraditionalChinese));
        act(preferences(&mut config, &around, w()), "Trail colour", Input::Text("30A46C")).unwrap();
        assert_eq!(row(preferences(&mut config, &around, w()), "Trail colour").pick, 3);
        assert_eq!(
            act(preferences(&mut config, &around, w()), "Start with Windows", Input::Switch(false)),
            Ok(Some(Deed::Autostart))
        );
        let shown = row(preferences(&mut config, &around, w()), "Speed 4, in use");
        assert_eq!(shown.value, "Mouse 1");
        act(preferences(&mut config, &around, w()), "Speed 4, in use", Input::Text("Desk")).unwrap();
        assert_eq!(mouse_name(&config, &mice, &mice.mice[1], w()), "Desk");
        act(preferences(&mut config, &around, w()), "Speed 4, in use", Input::Text("")).unwrap();
        assert!(config.mice.is_empty());

        act(preferences(&mut config, &around, w()), w().s_quick_clicks, Input::Switch(true)).unwrap();
        act(preferences(&mut config, &around, w()), w().s_quick_except, Input::Text(" a b，c, ,")).unwrap();
        assert_eq!(config.preferences.quick_clicks_except, ["a b", "c"]);
        assert_eq!(row(preferences(&mut config, &around, w()), w().s_quick_except).value, "a b, c");
    }
}
