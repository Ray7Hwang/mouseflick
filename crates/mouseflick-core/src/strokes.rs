//! The stroke log: an opt-in record of drawn gestures, to tune recognition
//! on real hands (`log_strokes = true`).
//!
//! One tab-separated line per gesture in `strokes.log` beside the config:
//! local time, the executable under the pointer, what the stroke was taken
//! for, and the trail as whole-pixel offsets from its start. Clicks, wheel
//! and button gestures are not logged. A stroke given up half-drawn is, as
//! `abandoned (…)`: how often that happens says whether the gesture timeout
//! is too short.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

use crate::engine::Outcome;
use crate::geometry::Point;

pub const FILE_NAME: &str = "strokes.log";
/// Past this size the log is set aside as `strokes.old.log` and begun anew.
const MAX_BYTES: u64 = 4 << 20;

/// Why a stroke was given up half-drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abandoned {
    /// The pointer was held still for the gesture timeout.
    HeldStill,
    /// Windows stopped calling the hook in mid-stroke.
    CutOff,
    /// By a left click, as a rule.
    Cancelled,
}

impl Abandoned {
    pub fn label(self) -> &'static str {
        match self {
            Abandoned::HeldStill => "abandoned (held still)",
            Abandoned::CutOff => "abandoned (hook cut off)",
            Abandoned::Cancelled => "abandoned (cancelled)",
        }
    }
}

/// How an outcome is logged; `None` for a click, which is not.
pub fn label(outcome: &Outcome) -> Option<String> {
    match outcome {
        Outcome::Matched(fired) => Some(fired.gesture.clone()),
        Outcome::Unrecognized(reading) => Some(format!("unrecognized (reads {reading})")),
        Outcome::Click => None,
    }
}

/// One logged stroke.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub time: String,
    pub exe: String,
    pub label: String,
    pub points: Vec<Point>,
}

/// The log line for a stroke, without a line break.
pub fn format(time: &str, exe: &str, label: &str, trail: &[Point]) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let exe = if exe.is_empty() { "-" } else { exe };
    let mut line = format!("{}\t{}\t{}\t", clean(time), clean(exe), clean(label));
    let origin = trail.first().copied().unwrap_or_default();
    for (i, p) in trail.iter().enumerate() {
        let space = if i == 0 { "" } else { " " };
        let (x, y) = ((p.x - origin.x).round() as i32, (p.y - origin.y).round() as i32);
        // Writing to a string cannot fail.
        let _ = write!(line, "{space}{x},{y}");
    }
    line
}

/// Parse a line written by [`format`].
pub fn parse(line: &str) -> Option<Entry> {
    let mut fields = line.trim_end().splitn(4, '\t');
    let mut field = || fields.next().map(str::to_string);
    let (time, exe, label, points) = (field()?, field()?, field()?, field()?);
    let point = |xy: &str| {
        let (x, y) = xy.split_once(',')?;
        Some(Point::new(x.parse().ok()?, y.parse().ok()?))
    };
    let points = points.split(' ').map(point).collect::<Option<_>>()?;
    Some(Entry { time, exe, label, points })
}

/// Append a line to the log in `dir`, setting a log grown too big aside.
pub fn append(dir: &Path, line: &str) -> io::Result<()> {
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        fs::rename(&path, dir.join("strokes.old.log"))?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{line}\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_back() {
        let trail = [Point::new(100.0, 200.0), Point::new(95.4, 180.0), Point::new(130.0, 210.0)];
        let line = format("2026-01-02 03:04:05", "a\tb.exe", "/ Up", &trail);
        assert_eq!(line, "2026-01-02 03:04:05\ta b.exe\t/ Up\t0,0 -5,-20 30,10");
        let entry = parse(&line).unwrap();
        assert_eq!((entry.exe.as_str(), entry.label.as_str()), ("a b.exe", "/ Up"));
        assert_eq!(entry.points[1], Point::new(-5.0, -20.0));
        assert!(format("t", "", "C", &trail).contains("\t-\t"));
        assert_eq!(parse("not a log line"), None);
        assert_eq!(parse("t\te\tl\t1,2 x"), None);
    }
}
