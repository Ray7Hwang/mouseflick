//! Windows as a share of the screen, whatever its size and scaling.
//!
//! On a landscape screen the window gets a share of the width at full
//! height; on a portrait screen a share of the height at full width. Where
//! it goes: where it is, its top left corner kept and moved only to stay on
//! the screen, or, with [`Preferences::tile_to_edge`], against the side it is nearer to
//! (left or right, top or bottom).
//!
//! [`Preferences::tile_to_edge`]: crate::config::Preferences::tile_to_edge

use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

/// A share of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    #[serde(rename = "1/3")]
    Third,
    #[serde(rename = "1/2")]
    Half,
    #[serde(rename = "2/3")]
    TwoThirds,
    #[serde(rename = "3/4")]
    ThreeQuarters,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Third, Part::Half, Part::TwoThirds, Part::ThreeQuarters];

    /// As written in the config.
    pub fn label(self) -> &'static str {
        match self {
            Part::Third => "1/3",
            Part::Half => "1/2",
            Part::TwoThirds => "2/3",
            Part::ThreeQuarters => "3/4",
        }
    }

    fn of(self, length: i32) -> i32 {
        let (n, d) = match self {
            Part::Third => (1, 3),
            Part::Half => (1, 2),
            Part::TwoThirds => (2, 3),
            Part::ThreeQuarters => (3, 4),
        };
        // Rounded so that two complementary parts fill the screen exactly.
        (length * n + d / 2) / d
    }
}

/// Where a window at `window` goes on a screen whose free area is `work`.
pub fn place(window: Rect, work: Rect, part: Part, to_edge: bool) -> Rect {
    if to_edge { against_edge(window, work, part) } else { in_place(window, work, part) }
}

/// Where it is: the top left corner stays, only the size changes. The side
/// that is shared becomes the share, the other keeps its length. Moved only
/// as far as it takes to stay on the screen.
fn in_place(window: Rect, work: Rect, part: Part) -> Rect {
    let (width, height) = if work.width() >= work.height() {
        (part.of(work.width()), window.height().min(work.height()))
    } else {
        (window.width().min(work.width()), part.of(work.height()))
    };
    let keep = |at: i32, low: i32, high: i32, size: i32| at.min(high - size).max(low);
    Rect::sized(
        keep(window.left, work.left, work.right, width),
        keep(window.top, work.top, work.bottom, height),
        width,
        height,
    )
}

/// Against the side the window is nearer to.
fn against_edge(window: Rect, work: Rect, part: Part) -> Rect {
    // Twice the distance between the centres, to stay in whole pixels. A
    // window in the middle goes left or up.
    if work.width() >= work.height() {
        let size = part.of(work.width());
        let right = window.left + window.right > work.left + work.right;
        let left = if right { work.right - size } else { work.left };
        Rect::sized(left, work.top, size, work.height())
    } else {
        let size = part.of(work.height());
        let below = window.top + window.bottom > work.top + work.bottom;
        let top = if below { work.bottom - size } else { work.top };
        Rect::sized(work.left, top, work.width(), size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landscape_screens_split_left_and_right() {
        let work = Rect::new(0, 0, 3840, 2100);
        let on_left = Rect::sized(100, 100, 1000, 800);
        let on_right = Rect::sized(2500, 100, 1000, 800);
        assert_eq!(place(on_left, work, Part::Third, true), Rect::new(0, 0, 1280, 2100));
        assert_eq!(place(on_right, work, Part::TwoThirds, true), Rect::new(1280, 0, 3840, 2100));
        assert_eq!(place(on_right, work, Part::Half, true), Rect::new(1920, 0, 3840, 2100));
        // Maximized: the middle counts as left.
        assert_eq!(place(work, work, Part::Half, true).left, 0);
    }

    #[test]
    fn portrait_screens_split_top_and_bottom() {
        let work = Rect::new(-1600, 200, 0, 2760);
        let low = Rect::sized(-1500, 2000, 500, 600);
        let placed = place(low, work, Part::Third, true);
        assert_eq!((placed.left, placed.right, placed.bottom), (-1600, 0, 2760));
        assert_eq!(placed.height(), 853);
    }

    #[test]
    fn complementary_parts_fill_any_screen() {
        for width in 1000..1100 {
            let work = Rect::new(7, 0, 7 + width, 600);
            let left = place(Rect::sized(7, 0, 10, 10), work, Part::Third, true);
            let right = place(Rect::sized(width, 0, 7, 10), work, Part::TwoThirds, true);
            assert_eq!(left.right, right.left, "{width}");
        }
    }

    #[test]
    fn placing_twice_changes_nothing() {
        let work = Rect::new(0, 0, 2560, 1552);
        for part in Part::ALL {
            for to_edge in [true, false] {
                let once = place(Rect::sized(1800, 10, 500, 500), work, part, to_edge);
                assert_eq!(place(once, work, part, to_edge), once);
            }
        }
    }

    #[test]
    fn without_the_edge_the_top_left_corner_stays() {
        let work = Rect::new(0, 0, 3840, 2100);
        // A third is 1280 wide; the height is the window's own.
        let window = Rect::sized(300, 200, 500, 900);
        assert_eq!(place(window, work, Part::Third, false), Rect::sized(300, 200, 1280, 900));
        // Too far right for the new width: moved left just enough.
        let right = Rect::sized(3000, 200, 500, 900);
        assert_eq!(place(right, work, Part::Half, false), Rect::sized(1920, 200, 1920, 900));
        // Taller than the screen: as tall as the screen.
        let tall = Rect::sized(100, 100, 500, 3000);
        assert_eq!(place(tall, work, Part::Half, false), Rect::sized(100, 0, 1920, 2100));
        // Portrait: the height is shared instead.
        let portrait = Rect::new(-1600, 200, 0, 2760);
        let window = Rect::sized(-1500, 400, 600, 300);
        assert_eq!(place(window, portrait, Part::Half, false), Rect::sized(-1500, 400, 600, 1280));
    }

    #[test]
    fn three_quarters_and_a_quarter_left_fill_the_screen() {
        let work = Rect::new(0, 0, 2559, 1400);
        let wide = place(Rect::sized(0, 0, 10, 10), work, Part::ThreeQuarters, true);
        assert_eq!((wide.left, wide.right), (0, 1919));
    }
}
