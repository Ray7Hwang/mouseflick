//! Gestures as the user sees them: what they are called, how they are
//! drawn, whether they can be told, which there are.

use std::collections::HashMap;
use std::fmt::Write as _;

use mouseflick_core::config::{Action, Button, Config, GestureDef};
use mouseflick_core::direction::Direction;
use mouseflick_core::geometry::{Point, path_length};
use mouseflick_core::gesture::{self, ButtonGesture, Shape};
use mouseflick_core::i18n::fill;
use mouseflick_core::{letters, teach};

use crate::Glyph;
use crate::words::Words;

pub fn button_name(button: Button, w: &Words) -> &'static str {
    match button {
        Button::Left => w.left_button,
        Button::Right => w.right_button,
        Button::Middle => w.middle_button,
        Button::X1 => w.x1_button,
        Button::X2 => w.x2_button,
    }
}

fn direction_name(direction: Direction, w: &Words) -> &'static str {
    match direction {
        Direction::Up => w.up,
        Direction::Down => w.down,
        Direction::Left => w.left,
        Direction::Right => w.right,
        Direction::UpRight => w.up_right,
        Direction::DownLeft => w.down_left,
        Direction::UpLeft => w.up_left,
        Direction::DownRight => w.down_right,
    }
}

/// The letter a name ends up as, and whether it is drawn from its end.
fn letter(name: &str) -> (&str, bool) {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words.as_slice() {
        [letter, reversed] if reversed.eq_ignore_ascii_case("reversed") && letter.chars().count() == 1 => {
            (letter, true)
        }
        _ => (name, false),
    }
}

/// A gesture's name in the user's language.
pub fn name(gesture: &str, w: &Words) -> String {
    if let Some(button) = ButtonGesture::parse(gesture) {
        return match button {
            ButtonGesture::WheelUp => w.wheel_up.into(),
            ButtonGesture::WheelDown => w.wheel_down.into(),
            ButtonGesture::Click(b) => fill(w.click_of, &[button_name(b, w)]),
        };
    }
    if let Some(directions) = gesture::parse_directions(gesture) {
        let names: Vec<&str> = directions.iter().map(|&d| direction_name(d, w)).collect();
        // English needs a hyphen for `Down-left` itself.
        let joint = if names.iter().any(|n| n.contains('-')) { ", " } else { "-" };
        return names.join(joint);
    }
    match letter(gesture) {
        (letter, true) => fill(w.reversed, &[letter]),
        (name, false) => name.to_string(),
    }
}

/// How a gesture is made, in a sentence.
pub fn how(config: &Config, gesture: &str, w: &Words) -> String {
    let trigger = button_name(config.preferences.trigger_button, w);
    if let Some(button) = ButtonGesture::parse(gesture) {
        return match button {
            ButtonGesture::WheelUp => fill(w.how_wheel_up, &[trigger]),
            ButtonGesture::WheelDown => fill(w.how_wheel_down, &[trigger]),
            ButtonGesture::Click(b) => fill(w.how_click, &[trigger, button_name(b, w)]),
        };
    }
    if let (letter, reversed) = letter(gesture)
        && letter.chars().count() == 1
    {
        return fill(if reversed { w.how_reversed } else { w.how_letter }, &[trigger, letter]);
    }
    match gesture::parse_directions(&target(config, gesture)) {
        Some(directions) => {
            let mut legs = String::new();
            for (i, &d) in directions.iter().enumerate() {
                let name = direction_name(d, w).to_lowercase();
                legs.push_str(&fill(if i == 0 { w.first_leg } else { w.next_leg }, &[&name]));
            }
            fill(w.how_lines, &[trigger, &legs])
        }
        None => fill(w.how_shape, &[trigger]),
    }
}

/// The gesture a name finally stands for, the library's aliases and
/// StrokeIt's letters followed.
pub fn target(config: &Config, name: &str) -> String {
    let mut current = gesture::canonical(name);
    let mut seen = vec![gesture::key(&current)];
    loop {
        let in_library = config.gesture(&current).and_then(|g| g.alias.clone());
        let next = in_library.or_else(|| gesture::builtin_alias(&current).map(str::to_string));
        let Some(next) = next.map(|n| gesture::canonical(&n)) else { return current };
        let key = gesture::key(&next);
        if seen.contains(&key) {
            return current;
        }
        seen.push(key);
        current = next;
    }
}

/// Whether two names are the same gesture: their [`target`]s' keys.
pub fn same_as(config: &Config, name: &str) -> String {
    gesture::key(&target(config, name))
}

/// Whether it is read leg by leg, so that it has nothing to learn.
pub fn is_lines(config: &Config, name: &str) -> bool {
    gesture::parse_directions(&target(config, name)).is_some()
}

/// Whether anything can tell it when it is drawn.
pub fn is_known(config: &Config, name: &str) -> bool {
    if ButtonGesture::parse(name).is_some() {
        return true;
    }
    let target = target(config, name);
    let entry = config.gesture(&target).filter(|g| g.enabled);
    let samples: Vec<Vec<Point>> =
        entry.iter().flat_map(|g| &g.samples).map(|s| s.iter().map(|&p| p.into()).collect()).collect();
    let coded = entry.is_some_and(|g| !g.codes.is_empty() || g.special.is_some());
    coded || Shape::of(&target, &samples).is_known()
}

/// For each action of a list, another enabled one that has one of its
/// gestures, if any. Only the first in the list ever runs.
pub fn rivals(config: &Config, list: &[Action]) -> Vec<Option<usize>> {
    let keys: Vec<Vec<String>> =
        list.iter().map(|a| a.gestures.iter().map(|g| same_as(config, g)).collect()).collect();
    let rival = |index: usize| {
        let mut others = list.iter().enumerate().filter(|(i, a)| *i != index && a.enabled);
        others.find(|(i, _)| keys[*i].iter().any(|k| keys[index].contains(k))).map(|(i, _)| i)
    };
    (0..list.len()).map(rival).collect()
}

/// The groups of the library page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Own,
    Lines,
    Diagonals,
    Letters,
    Buttons,
}

impl Kind {
    pub fn title(self, w: &Words) -> &'static str {
        match self {
            Kind::Own => w.l_own,
            Kind::Lines => w.l_lines,
            Kind::Diagonals => w.l_diagonals,
            Kind::Letters => w.l_letters,
            Kind::Buttons => w.l_buttons,
        }
    }
}

/// Every gesture there is, each once, by group.
pub fn catalogue(config: &Config) -> Vec<(Kind, Vec<String>)> {
    use Direction::*;
    let straight = [Up, Down, Left, Right];
    let corners =
        straight.iter().flat_map(|&a| straight.iter().filter(move |&&b| a != b).map(move |&b| vec![a, b]));
    let lines = straight.iter().map(|&d| vec![d]).chain(corners).map(|d| gesture::directions_name(&d));
    let diagonals = [
        &[UpRight][..],
        &[DownLeft],
        &[UpLeft],
        &[DownRight],
        &[DownLeft, UpRight],
        &[UpRight, DownLeft],
        &[DownRight, UpLeft],
        &[UpLeft, DownRight],
    ];
    let mut letters: Vec<&str> = letters::BUILTIN.to_vec();
    letters.extend(["U", "L", "T", "F"]);
    letters.sort_unstable();
    letters.dedup();
    let letters = letters.iter().flat_map(|l| [l.to_string(), format!("{l} Reversed")]);
    let groups: [(Kind, Vec<String>); 4] = [
        (Kind::Lines, lines.collect()),
        (Kind::Diagonals, diagonals.iter().map(|d| gesture::directions_name(d)).collect()),
        (Kind::Letters, letters.collect()),
        (Kind::Buttons, ButtonGesture::ALL.iter().map(|b| b.name().to_string()).collect()),
    ];
    // The user's are what no built-in group has.
    let known: Vec<String> =
        groups.iter().flat_map(|(_, names)| names.iter().map(|n| gesture::key(n))).collect();
    let mut own: Vec<String> = Vec::new();
    let bound =
        config.actions.iter().chain(config.apps.iter().flat_map(|a| &a.actions)).flat_map(|a| &a.gestures);
    for name in config.gestures.iter().map(|g| &g.name).chain(bound) {
        let name = gesture::canonical(name);
        let key = gesture::key(&name);
        if !known.contains(&key) && !own.iter().any(|o| gesture::key(o) == key) {
            own.push(name);
        }
    }
    let own = (!own.is_empty()).then_some((Kind::Own, own));
    own.into_iter().chain(groups).collect()
}

/// Whether a gesture fits what was typed into a search field.
pub fn fits(name_of: &str, query: &str, w: &Words) -> bool {
    let plain =
        |s: &str| s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_lowercase();
    let query = plain(query);
    plain(name_of).contains(&query) || plain(&name(name_of, w)).contains(&query)
}

/// Who uses a gesture: the action names.
pub fn users<'a>(config: &'a Config, name: &str) -> Vec<&'a str> {
    let key = same_as(config, name);
    let all = config.actions.iter().chain(config.apps.iter().flat_map(|a| &a.actions));
    all.filter(|a| a.gestures.iter().any(|g| same_as(config, g) == key)).map(|a| a.name.as_str()).collect()
}

/// A name no gesture has: `base`, `base 2`, `base 3`…
pub fn free_name(config: &Config, base: &str) -> String {
    let taken = |n: &str| config.gesture(n).is_some() || Shape::of(n, &[]).is_known();
    numbered(base, taken)
}

/// `base`, or `base 2`, `base 3`… if that is taken.
pub fn numbered(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while taken(&name) {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// Pictures by gesture, as drawing a page asks for the same ones again and
/// again.
#[derive(Default)]
pub struct Pictures {
    made: HashMap<String, Glyph>,
    /// The library they were made from.
    from: Vec<GestureDef>,
}

impl Pictures {
    /// The picture of a gesture.
    pub fn of(&mut self, config: &Config, name: &str) -> Glyph {
        if self.from != config.gestures {
            self.from.clone_from(&config.gestures);
            self.made.clear();
        }
        let key = gesture::key(name);
        if let Some(made) = self.made.get(&key) {
            return made.clone();
        }
        let glyph = match ButtonGesture::parse(name) {
            Some(button) => mouse(button),
            None => teach::picture(config, name).map_or_else(unknown, |path| line(&path)),
        };
        self.made.insert(key, glyph.clone());
        glyph
    }
}

/// A line in the unit square as a glyph: 32 units wide, with a dot where it
/// starts and an arrow head where it ends.
pub fn line(path: &[Point]) -> Glyph {
    const MARGIN: f64 = 5.5;
    let at =
        |p: &Point| Point::new(MARGIN + p.x * (32.0 - 2.0 * MARGIN), MARGIN + p.y * (32.0 - 2.0 * MARGIN));
    let path = spread(path.iter().map(at).collect());
    let (Some(&start), Some(&end)) = (path.first(), path.last()) else { return unknown() };
    // The direction it ends in, over a stretch long enough to mean it.
    let before = path.iter().rev().find(|p| p.distance(end) >= 4.0).copied().unwrap_or(start);
    let length = before.distance(end);
    let mut head = String::new();
    if length > 0.1 {
        let (dx, dy) = ((end.x - before.x) / length, (end.y - before.y) / length);
        let (along, across) = (4.6, 3.6);
        let wing =
            |side: f64| (end.x - dx * along - dy * across * side, end.y - dy * along + dx * across * side);
        let (a, b) = (wing(1.0), wing(-1.0));
        head = format!("M{:.2} {:.2}L{:.2} {:.2}L{:.2} {:.2}", a.0, a.1, end.x, end.y, b.0, b.1);
    }
    Glyph {
        line: commands(&path).into(),
        head: head.into(),
        length: path_length(&path) as f32,
        dot_x: start.x as f32,
        dot_y: start.y as f32,
        dot_r: 2.1,
    }
}

/// Lines that go back the way they came, with the way back beside the way
/// there: on top of each other, they could not be told apart.
fn spread(mut path: Vec<Point>) -> Vec<Point> {
    const GAP: f64 = 8.0;
    // What was drawn by hand has many points, and turns on none of them.
    if path.len() > 8 {
        return path;
    }
    let mut i = 1;
    while i + 1 < path.len() {
        let (a, b, c) = (path[i - 1], path[i], path[i + 1]);
        let (there, back) = (a.distance(b), b.distance(c));
        let cosine = ((b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y)) / (there * back).max(0.01);
        if cosine < -0.99 {
            let (dx, dy) = (-(b.y - a.y) / there * GAP, (b.x - a.x) / there * GAP);
            let move_by = |p: &mut Point, by: f64| *p = Point::new(p.x + dx * by, p.y + dy * by);
            path.insert(i + 1, b);
            path[..=i].iter_mut().for_each(|p| move_by(p, -0.5));
            path[i + 1..].iter_mut().for_each(|p| move_by(p, 0.5));
            i += 1;
        }
        i += 1;
    }
    path
}

/// A line as path commands.
pub fn commands(path: &[Point]) -> String {
    let mut out = String::with_capacity(path.len() * 12);
    for (i, p) in path.iter().enumerate() {
        let _ = write!(out, "{}{:.2} {:.2}", if i == 0 { 'M' } else { 'L' }, p.x, p.y);
    }
    out
}

/// A question mark, for what nothing can draw.
fn unknown() -> Glyph {
    Glyph {
        line: "M11.5 12C11.5 9.2 13.4 7.5 16 7.5C18.7 7.5 20.5 9.3 20.5 11.6C20.5 14.8 16 15 16 18.8".into(),
        head: "".into(),
        length: 24.0,
        dot_x: 16.0,
        dot_y: 24.0,
        dot_r: 1.5,
    }
}

/// A mouse, with the button or the wheel's direction marked.
fn mouse(button: ButtonGesture) -> Glyph {
    const BODY: &str = "M16 4.5C20.7 4.5 23.5 7.4 23.5 12V20C23.5 24.6 20.7 27.5 16 27.5C11.3 27.5 8.5 24.6 8.5 20V12\
                        C8.5 7.4 11.3 4.5 16 4.5Z";
    let (head, dot) = match button {
        ButtonGesture::WheelUp => ("M16 17V9.5M12.6 12.6L16 9.2L19.4 12.6", None),
        ButtonGesture::WheelDown => ("M16 9.5V17M12.6 13.9L16 17.3L19.4 13.9", None),
        ButtonGesture::Click(Button::Left) => ("M16 4.5V14M8.5 14H23.5", Some((12.2, 10.0))),
        ButtonGesture::Click(Button::Right) => ("M16 4.5V14M8.5 14H23.5", Some((19.8, 10.0))),
        ButtonGesture::Click(Button::Middle) => ("", Some((16.0, 10.5))),
        ButtonGesture::Click(Button::X1) => ("M8.5 14H12", Some((12.0, 18.5))),
        ButtonGesture::Click(Button::X2) => ("M8.5 14H12", Some((12.0, 11.0))),
    };
    let (dot_x, dot_y) = dot.unwrap_or_default();
    Glyph {
        line: BODY.into(),
        head: head.into(),
        length: 62.0,
        dot_x,
        dot_y,
        dot_r: if dot.is_some() { 2.1 } else { 0.0 },
    }
}

#[cfg(test)]
mod tests {
    use mouseflick_core::command::Command;
    use mouseflick_core::i18n::Language;

    use super::*;
    use crate::words::words;

    fn action(name: &str, gestures: &[&str]) -> Action {
        Action {
            gestures: gestures.iter().map(|g| g.to_string()).collect(),
            ..Action::new(name, "", vec![Command::Keys { keys: "F5".into() }])
        }
    }

    #[test]
    fn names() {
        let (en, cn) = (words(Language::English), words(Language::SimplifiedChinese));
        for (gesture, in_english, in_chinese) in [
            ("Up", "Up", "上"),
            ("U-R", "Up-Right", "上-右"),
            ("/ Down - / Up", "Down-left, Up-right", "左下-右上"),
            ("C Reversed", "C backwards", "反写 C"),
            ("WHEEL_UP", "Wheel up", "滚轮向上"),
            ("LBUTTON_DOWN", "Click the left button", "点左键"),
            ("Star", "Star", "Star"),
        ] {
            assert_eq!(name(gesture, en), in_english);
            assert_eq!(name(gesture, cn), in_chinese);
        }
    }

    #[test]
    fn how_to_draw() {
        let (config, w) = (Config::default(), words(Language::SimplifiedChinese));
        assert_eq!(how(&config, "Up-Right", w), "按住右键，往上，再往右划");
        assert_eq!(how(&config, "L", w), "按住右键，写一个 L");
        assert_eq!(how(&config, "C Reversed", w), "按住右键，反着写一个 C");
        let w = words(Language::English);
        assert_eq!(how(&config, "Up-Right", w), "Hold the right button and draw up, then right");
    }

    #[test]
    fn aliases() {
        let mut config = Config::default();
        assert_eq!(same_as(&config, "U"), same_as(&config, "v"));
        assert_eq!(same_as(&config, "L"), same_as(&config, "Down-Right"));
        assert!(is_lines(&config, "L") && !is_lines(&config, "C"));
        // A circle of aliases does not hang.
        config.gestures.push(GestureDef { alias: Some("B".into()), ..GestureDef::new("A shape") });
        config.gestures.push(GestureDef { alias: Some("A shape".into()), ..GestureDef::new("B") });
        target(&config, "A shape");
    }

    #[test]
    fn all_of_the_catalogue_is_known_and_drawn() {
        let config = Config { actions: vec![action("a", &["Star", "U-R"])], ..Config::default() };
        let mut pictures = Pictures::default();
        let mut keys = Vec::new();
        for (kind, names) in catalogue(&config) {
            for name in names {
                assert_eq!(is_known(&config, &name), kind != Kind::Own, "{name}");
                assert!(!pictures.of(&config, &name).line.is_empty(), "{name}");
                keys.push(gesture::key(&name));
            }
        }
        let count = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), count);
        assert!(keys.contains(&"star".to_string()));
    }

    #[test]
    fn only_the_first_of_two_runs() {
        let config = Config::default();
        let mut list = vec![action("a", &["Up", "V"]), action("b", &["Down"]), action("c", &["U"])];
        assert_eq!(rivals(&config, &list), [Some(2), None, Some(0)]);
        list[0].enabled = false;
        assert_eq!(rivals(&config, &list), [Some(2), None, None]);
    }
}
