//! Gesture names and the shapes they stand for.
//!
//! Names follow StrokeIt, so imported configurations work unchanged:
//! - straight strokes and corners: `Up`, `Down-Right`, `Up-Down-Up`;
//! - diagonals `/ Up` (↗), `/ Down` (↙), `\ Up` (↖), `\ Down` (↘) and
//!   sequences of them, `/ Down - / Up`;
//! - letters drawn as written, `C`, and from the other end, `C Reversed`;
//! - the wheel or another button while the trigger is held: `WHEEL_UP`,
//!   `LBUTTON_DOWN`, `XBUTTON1_DOWN`;
//! - any other name, for shapes recorded in the gesture library.
//!
//! Short forms are accepted too (`U-R`, `DL-UR`, `WheelUp`, `LeftClick`),
//! except that a lone `U`, `D`, `L` or `R` is the letter.

use crate::config::Button;
use crate::direction::Direction;
use crate::geometry::{Point, trim_ends};
use crate::letters::{self, Template};

/// Path cut from each end of a trail, in pixels: the jerk as the button goes
/// down or comes up is a few pixels however big the gesture is.
pub const HOOK_PX: f64 = 12.0;

/// A gesture made with the wheel or another button while the trigger is
/// held. It runs at once; the trigger's release then does nothing more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonGesture {
    WheelUp,
    WheelDown,
    /// Another button pressed.
    Click(Button),
}

impl ButtonGesture {
    pub const ALL: [ButtonGesture; 7] = [
        ButtonGesture::WheelUp,
        ButtonGesture::WheelDown,
        ButtonGesture::Click(Button::Left),
        ButtonGesture::Click(Button::Middle),
        ButtonGesture::Click(Button::Right),
        ButtonGesture::Click(Button::X1),
        ButtonGesture::Click(Button::X2),
    ];

    /// Parse a name, ignoring case, spaces, `-` and `_`.
    pub fn parse(name: &str) -> Option<ButtonGesture> {
        let key: String =
            name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        Some(match key.as_str() {
            "wheelup" => ButtonGesture::WheelUp,
            "wheeldown" => ButtonGesture::WheelDown,
            "leftclick" | "lbuttondown" => ButtonGesture::Click(Button::Left),
            "middleclick" | "mbuttondown" => ButtonGesture::Click(Button::Middle),
            "rightclick" | "rbuttondown" => ButtonGesture::Click(Button::Right),
            "x1click" | "xbutton1down" | "x1buttondown" | "backclick" => ButtonGesture::Click(Button::X1),
            "x2click" | "xbutton2down" | "x2buttondown" | "forwardclick" => ButtonGesture::Click(Button::X2),
            _ => return None,
        })
    }

    /// The canonical (StrokeIt) name.
    pub fn name(self) -> &'static str {
        match self {
            ButtonGesture::WheelUp => "WHEEL_UP",
            ButtonGesture::WheelDown => "WHEEL_DOWN",
            ButtonGesture::Click(Button::Left) => "LBUTTON_DOWN",
            ButtonGesture::Click(Button::Middle) => "MBUTTON_DOWN",
            ButtonGesture::Click(Button::Right) => "RBUTTON_DOWN",
            ButtonGesture::Click(Button::X1) => "XBUTTON1_DOWN",
            ButtonGesture::Click(Button::X2) => "XBUTTON2_DOWN",
        }
    }
}

/// Words separated by single spaces.
fn tidy(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name for comparing: names are the same whatever their case and spacing.
pub fn key(name: &str) -> String {
    tidy(name).to_ascii_lowercase()
}

/// The direction sequence a name spells, if it spells one.
pub fn parse_directions(name: &str) -> Option<Vec<Direction>> {
    let tokens: Vec<String> =
        name.split('-').map(|t| t.split_whitespace().collect::<String>().to_ascii_uppercase()).collect();
    // A lone U, D, L or R is a letter.
    if let [only] = tokens.as_slice()
        && only.len() == 1
    {
        return None;
    }
    tokens
        .iter()
        .map(|t| match t.as_str() {
            "/UP" => Some(Direction::UpRight),
            "/DOWN" => Some(Direction::DownLeft),
            "\\UP" => Some(Direction::UpLeft),
            "\\DOWN" => Some(Direction::DownRight),
            t => Direction::parse(t),
        })
        .collect()
}

/// The canonical name of a direction sequence: `Up-Right`, `/ Down - / Up`.
pub fn directions_name(dirs: &[Direction]) -> String {
    let word = |d: &Direction| match d {
        Direction::Up => "Up",
        Direction::Down => "Down",
        Direction::Left => "Left",
        Direction::Right => "Right",
        Direction::UpRight => "/ Up",
        Direction::DownLeft => "/ Down",
        Direction::UpLeft => "\\ Up",
        Direction::DownRight => "\\ Down",
    };
    let separator = if dirs.iter().any(|d| d.is_diagonal()) { " - " } else { "-" };
    dirs.iter().map(word).collect::<Vec<_>>().join(separator)
}

/// A name in its canonical form, if it has one (`U-R` → `Up-Right`); other
/// names are only tidied.
pub fn canonical(name: &str) -> String {
    if let Some(button) = ButtonGesture::parse(name) {
        return button.name().to_string();
    }
    match parse_directions(name) {
        Some(dirs) => directions_name(&dirs),
        None => tidy(name),
    }
}

/// Letters that are another gesture under a different name.
const ALIASES: &[(&str, &str)] = &[
    ("U", "V"),
    ("U Reversed", "V Reversed"),
    ("L", "Down-Right"),
    ("L Reversed", "Left-Up"),
    ("T", "Right-Down"),
    ("T Reversed", "Up-Left"),
    ("F", "Left-Down"),
    ("F Reversed", "Up-Right"),
    ("I", "Down"),
    ("I Reversed", "Up"),
    ("N", "Up - \\ Down - Up"),
    ("N Reversed", "Down - \\ Up - Down"),
    ("M", "Up - \\ Down - / Up - Down"),
    ("M Reversed", "Up - / Down - \\ Up - Down"),
    ("W", "\\ Down - / Up - \\ Down - / Up"),
    ("W Reversed", "/ Down - \\ Up - / Down - \\ Up"),
    ("7", "Right - / Down"),
    ("7 Reversed", "/ Up - Left"),
    ("1", "Down"),
    ("2", "Z"),
    ("5", "S"),
    ("0", "O"),
];

/// The gesture a letter is another name for, if any.
pub fn builtin_alias(name: &str) -> Option<&'static str> {
    let k = key(name);
    ALIASES.iter().find(|(from, _)| key(from) == k).map(|&(_, to)| to)
}

/// What a drawn stroke or a button is compared with.
#[derive(Debug, Clone)]
pub enum Shape {
    Button(ButtonGesture),
    /// Read leg by leg. Samples recorded for such a gesture are no shapes to
    /// match: stretched to a square, a line drawn there and back looks like
    /// a V.
    Directions(Vec<Direction>),
    /// Built-in letter templates and the user's recorded samples.
    Letter(Vec<Template>),
    /// Nothing here can draw it; a code in the gesture library still might.
    Unknown,
}

impl Shape {
    /// The shape of gesture `name`, given the samples recorded for it.
    pub fn of(name: &str, recorded: &[Vec<Point>]) -> Shape {
        if let Some(button) = ButtonGesture::parse(name) {
            return Shape::Button(button);
        }
        let target = builtin_alias(name).unwrap_or(name);
        if let Some(dirs) = parse_directions(target) {
            return Shape::Directions(dirs);
        }
        let mut templates = letters::templates(target).unwrap_or_default();
        // Recorded with the same jerks at the ends as any stroke.
        let samples = recorded.iter().filter(|s| s.len() >= 2);
        templates.extend(samples.map(|s| Template::new(&trim_ends(s, HOOK_PX), false)));
        if templates.is_empty() { Shape::Unknown } else { Shape::Letter(templates) }
    }

    pub fn is_known(&self) -> bool {
        !matches!(self, Shape::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    #[test]
    fn names_spell_directions() {
        for (name, dirs) in [
            ("Up", &[Up][..]),
            ("Right-Left-Right", &[Right, Left, Right]),
            ("/ Up", &[UpRight]),
            ("/ Down - / Up", &[DownLeft, UpRight]),
            ("\\ Down - \\ Up", &[DownRight, UpLeft]),
            ("\\Up", &[UpLeft]),
            ("U-R", &[Up, Right]),
            ("UR", &[UpRight]),
            ("DL-UR", &[DownLeft, UpRight]),
        ] {
            assert_eq!(parse_directions(name).as_deref(), Some(dirs), "{name}");
        }
        for letter in ["U", "D", "L", "R", "C", "C Reversed", "WHEEL_UP", "", "Up-", "Up-X"] {
            assert_eq!(parse_directions(letter), None, "{letter}");
        }
    }

    #[test]
    fn canonical_names_read_back() {
        for (name, expected) in [
            ("U-R", "Up-Right"),
            ("UR", "/ Up"),
            ("WheelUp", "WHEEL_UP"),
            ("LeftClick", "LBUTTON_DOWN"),
            ("  C   Reversed ", "C Reversed"),
            ("U", "U"),
        ] {
            assert_eq!(canonical(name), expected);
        }
        for d in Direction::ALL {
            for e in Direction::ALL {
                let name = directions_name(&[d, e]);
                assert_eq!(parse_directions(&name), Some(vec![d, e]), "{name}");
            }
        }
        for g in ButtonGesture::ALL {
            assert_eq!(ButtonGesture::parse(g.name()), Some(g));
        }
        assert_eq!(key(" C   Reversed"), key("c reversed"));
    }

    #[test]
    fn shapes_resolve() {
        let zigzag: Vec<Point> = (0..20).map(|i| Point::new(i as f64 * 5.0, (i % 2) as f64 * 30.0)).collect();
        let recorded = [zigzag];
        assert!(matches!(Shape::of("WHEEL_UP", &[]), Shape::Button(ButtonGesture::WheelUp)));
        assert!(matches!(Shape::of("L", &recorded), Shape::Directions(d) if d == [Down, Right]));
        assert!(matches!(Shape::of("t reversed", &[]), Shape::Directions(d) if d == [Up, Left]));
        assert!(!Shape::of("Zigzag", &[]).is_known());
        assert!(Shape::of("Zigzag", &recorded).is_known());
        // A letter takes recordings as further ways to write it.
        let count = |s| if let Shape::Letter(t) = s { t.len() } else { 0 };
        assert_eq!(count(Shape::of("V", &recorded)), count(Shape::of("V", &[])) + 1);
    }

    #[test]
    fn aliases_are_consistent() {
        for (from, to) in ALIASES {
            assert!(Shape::of(to, &[]).is_known(), "{from} → {to}");
            // A reversed alias is its letter drawn from the other end.
            if let (Some(letter), Some(dirs)) = (from.strip_suffix(" Reversed"), parse_directions(to))
                && let Some(forward) = builtin_alias(letter).and_then(parse_directions)
            {
                let back: Vec<Direction> = forward.iter().rev().map(|d| d.opposite()).collect();
                assert_eq!(dirs, back, "{from}");
            }
        }
    }
}
