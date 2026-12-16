//! StrokeIt's gesture codes: the cells of a 3×3 grid a stroke passes through.
//!
//! The grid is laid over the stroke's bounding box, so a code depends on the
//! shape and not on place or size. Cells are numbered like phone keys:
//!
//! ```text
//! 1 2 3
//! 4 5 6
//! 7 8 9
//! ```
//!
//! A line to the right is `456`. Codes are compared for equality, so
//! [`encode`] must give exactly the codes that StrokeIt's libraries hold.

use std::fmt;

/// Longest code of a stroke, before corners are cut.
const MAX_CELLS: usize = 32;

/// Strokes of fewer pixels than this are clicks and have no code.
const MIN_PIXELS: usize = 10;

/// A gesture code: cells `1..=9` in the order they are visited.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Code(Vec<u8>);

impl Code {
    /// Parse digits such as `456`; `None` if one is not in `1..=9`.
    pub fn parse(digits: &str) -> Option<Code> {
        digits.bytes().map(|b| matches!(b, b'1'..=b'9').then(|| b - b'0')).collect::<Option<_>>().map(Code)
    }

    /// Read the form used in StrokeIt's files: two cells per byte, the first
    /// in the high half, ended by a zero. `None` if a half is above 9.
    pub(super) fn unpack(bytes: &[u8]) -> Option<Code> {
        let halves: Vec<u8> = bytes.iter().flat_map(|b| [b >> 4, b & 0xF]).collect();
        let cells = halves.iter().copied().take_while(|&h| h != 0).collect();
        halves.iter().all(|&h| h <= 9).then_some(Code(cells))
    }

    /// The cells, each in `1..=9`.
    pub fn regions(&self) -> &[u8] {
        &self.0
    }

    /// Whether this is the code of a click, which matches no gesture.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Drop repeated cells, and cut corners: of three cells in an L (`452`)
    /// the middle one goes, as a stroke barely touches it or misses it.
    pub(super) fn simplified(cells: impl IntoIterator<Item = u8>) -> Code {
        let mut out: Vec<u8> = Vec::new();
        for c in cells {
            while let [.., a, b] = out[..]
                && is_corner(a, b, c)
            {
                out.pop();
            }
            if out.last() != Some(&c) {
                out.push(c);
            }
        }
        Code(out)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|cell| write!(f, "{cell}"))
    }
}

/// Row and column of a cell, from 0.
pub(super) fn position(cell: u8) -> (u8, u8) {
    ((cell - 1) / 3, (cell - 1) % 3)
}

pub(super) fn cell_at((row, column): (u8, u8)) -> u8 {
    row * 3 + column + 1
}

/// Whether the cells make an L: `b` is beside both `a` and `c`, which touch
/// at a corner.
fn is_corner(a: u8, b: u8, c: u8) -> bool {
    let apart = |x: u8, y: u8| {
        let ((r1, c1), (r2, c2)) = (position(x), position(y));
        (r1.abs_diff(r2), c1.abs_diff(c2))
    };
    let beside = |x, y| matches!(apart(x, y), (0, 1) | (1, 0));
    beside(a, b) && beside(b, c) && apart(a, c) == (1, 1)
}

/// One axis of the bounding box, cut into three bands.
struct Axis {
    start: i64,
    length: i64,
    /// The stroke is so narrow this way that all of it counts as the middle:
    /// an unsteady straight line must not stray into the side bands.
    narrow: bool,
}

impl Axis {
    fn new(values: impl Iterator<Item = i32> + Clone) -> Axis {
        let start = values.clone().min().unwrap_or(0).into();
        Axis { start, length: i64::from(values.max().unwrap_or(0)) - start, narrow: false }
    }

    fn band(&self, value: i64) -> u8 {
        let offset = value - self.start;
        if self.narrow {
            1
        } else if offset <= self.length / 3 {
            0
        } else if offset <= 2 * self.length / 3 {
            1
        } else {
            2
        }
    }
}

/// The code of a stroke given as whole-pixel points, y down.
pub fn encode(points: &[(i32, i32)]) -> Code {
    let mut x = Axis::new(points.iter().map(|p| p.0));
    let mut y = Axis::new(points.iter().map(|p| p.1));
    x.narrow = 4 * x.length < y.length;
    y.narrow = 4 * y.length < x.length;

    // The cell of every pixel on the way. The rounding to hundredths, and
    // that the end of each leg counts twice, are StrokeIt's.
    let cell = |px, py| cell_at((y.band(py), x.band(px)));
    let mut cells: Vec<u8> = points.first().map(|p| cell(p.0.into(), p.1.into())).into_iter().collect();
    for leg in points.windows(2) {
        let [(x0, y0), (x1, y1)] = [leg[0], leg[1]].map(|(x, y)| (i64::from(x), i64::from(y)));
        let (dx, dy) = (x1 - x0, y1 - y0);
        let steps = dx.abs().max(dy.abs());
        cells.extend(
            (1..=steps).map(|i| cell(x0 + i * (100 * dx / steps) / 100, y0 + i * (100 * dy / steps) / 100)),
        );
        cells.push(cell(x1, y1));
    }
    if cells.len() < MIN_PIXELS {
        return Code::default();
    }

    // Cells visited only briefly don't count, except the first.
    let brief = cells.len() / 50;
    let visits =
        cells.chunk_by(|a, b| a == b).enumerate().filter(|(i, visit)| *i == 0 || visit.len() > brief);
    let mut visited: Vec<u8> = visits.map(|(_, visit)| visit[0]).collect();
    visited.dedup();
    visited.truncate(MAX_CELLS);
    Code::simplified(visited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn check(points: &[(i32, i32)], code: &str) {
        assert_eq!(encode(points).to_string(), code);
    }

    #[test]
    fn strokes_have_their_known_codes() {
        check(&[(0, 0), (300, 5)], "456");
        check(&[(5, 300), (0, 0)], "852");
        check(&[(0, 300), (0, 0), (300, 0)], "7423");
        // Right-Up, with a sharp and with a round corner, anywhere.
        check(&[(0, 300), (300, 300), (300, 0)], "7863");
        check(&[(-900, 300), (-750, 300), (-600, 150), (-600, 0)], "7863");
        // A line that wobbles by less than a quarter of its length.
        check(&[(0, 0), (30, 60), (-30, 150), (35, 240), (0, 300)], "258");
    }

    #[test]
    fn clicks_have_no_code() {
        check(&[], "");
        check(&[(5, 5)], "");
        check(&[(0, 0), (7, 0)], "");
        check(&[(0, 0), (8, 0)], "456");
    }

    #[test]
    fn brief_visits_do_not_count_and_long_strokes_are_cut_off() {
        // A few of some 900 pixels reach into the upper third.
        check(&[(0, 150), (150, 150), (150, 98), (150, 150), (300, 150), (300, 300), (300, 0)], "45963");
        // 33 cells, each visited for more than 2 % of the way.
        let zigzag: Vec<_> = (0..17).map(|i| (i % 2 * 300, 0)).collect();
        assert_eq!(encode(&zigzag).regions().len(), MAX_CELLS);
    }

    #[test]
    fn corners_are_cut() {
        for (cells, simple) in
            [("452", "42"), ("78963", "7863"), ("125", "15"), ("456", "456"), ("472", "472"), ("4456", "456")]
        {
            assert_eq!(Code::simplified(Code::parse(cells).unwrap().0).to_string(), simple);
        }
    }

    #[test]
    fn codes_parse_and_unpack() {
        assert_eq!(Code::parse("7863").unwrap().regions(), [7, 8, 6, 3]);
        assert_eq!(Code::parse(""), Some(Code::default()));
        assert!(Code::parse("405").is_none() && Code::parse("4a").is_none() && Code::parse("４").is_none());
        assert_eq!(Code::unpack(&[0x45, 0x60]), Code::parse("456"));
        assert_eq!(Code::unpack(&[0x12, 0x03, 0x45]), Code::parse("12"));
        assert_eq!(Code::unpack(&[0x10, 0x0A]), None);
    }
}
