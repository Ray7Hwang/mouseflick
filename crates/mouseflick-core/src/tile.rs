//! Windows as a share of the screen, whatever its size and scaling.
//!
//! The window goes against the side it is nearer to: on a landscape screen
//! left or right, at full height; on a portrait screen top or bottom, at
//! full width.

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
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Third, Part::Half, Part::TwoThirds];

    /// As written in the config.
    pub fn label(self) -> &'static str {
        match self {
            Part::Third => "1/3",
            Part::Half => "1/2",
            Part::TwoThirds => "2/3",
        }
    }

    fn of(self, length: i32) -> i32 {
        let (n, d) = match self {
            Part::Third => (1, 3),
            Part::Half => (1, 2),
            Part::TwoThirds => (2, 3),
        };
        // Rounded so that two complementary parts fill the screen exactly.
        (length * n + d / 2) / d
    }
}

/// Where a window at `window` goes on a screen whose free area is `work`.
pub fn place(window: Rect, work: Rect, part: Part) -> Rect {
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
        assert_eq!(place(on_left, work, Part::Third), Rect::new(0, 0, 1280, 2100));
        assert_eq!(place(on_right, work, Part::TwoThirds), Rect::new(1280, 0, 3840, 2100));
        assert_eq!(place(on_right, work, Part::Half), Rect::new(1920, 0, 3840, 2100));
        // Maximized: the middle counts as left.
        assert_eq!(place(work, work, Part::Half).left, 0);
    }

    #[test]
    fn portrait_screens_split_top_and_bottom() {
        let work = Rect::new(-1600, 200, 0, 2760);
        let low = Rect::sized(-1500, 2000, 500, 600);
        let placed = place(low, work, Part::Third);
        assert_eq!((placed.left, placed.right, placed.bottom), (-1600, 0, 2760));
        assert_eq!(placed.height(), 853);
    }

    #[test]
    fn complementary_parts_fill_any_screen() {
        for width in 1000..1100 {
            let work = Rect::new(7, 0, 7 + width, 600);
            let left = place(Rect::sized(7, 0, 10, 10), work, Part::Third);
            let right = place(Rect::sized(width, 0, 7, 10), work, Part::TwoThirds);
            assert_eq!(left.right, right.left, "{width}");
        }
    }

    #[test]
    fn placing_twice_changes_nothing() {
        let work = Rect::new(0, 0, 2560, 1552);
        for part in Part::ALL {
            let once = place(Rect::sized(1800, 10, 500, 500), work, part);
            assert_eq!(place(once, work, part), once);
        }
    }
}
