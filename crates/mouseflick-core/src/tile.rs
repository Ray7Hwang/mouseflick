//! Windows as a share of the screen, whatever its size and scaling.
//!
//! On a landscape screen the window gets a share of the width at full
//! height. Its left side stays where it is, unless the new width would take
//! it past the right of the screen: then it moves back just enough. A
//! portrait screen is the same with width and height swapped: a share of the
//! height at full width, the top staying where it is. With
//! [`Preferences::tile_to_edge`] the window goes against the side it is
//! nearer to instead: left or right, top or bottom.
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
    if work.width() < work.height() {
        return swapped(place(swapped(window), swapped(work), part, to_edge));
    }
    let size = part.of(work.width());
    let left = if to_edge {
        // Twice the distance between the centres, to stay in whole pixels. A
        // window in the middle goes left.
        if window.left + window.right > work.left + work.right { work.right - size } else { work.left }
    } else {
        // Where it is, but all of it on the screen.
        window.left.clamp(work.left, work.right - size)
    };
    Rect::sized(left, work.top, size, work.height())
}

/// With across and down swapped: what is on the left is at the top.
fn swapped(r: Rect) -> Rect {
    Rect::new(r.top, r.left, r.bottom, r.right)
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
    fn without_the_edge_windows_keep_their_left_side() {
        let work = Rect::new(0, 0, 2560, 1560);
        let window = Rect::sized(300, 200, 500, 900);
        assert_eq!(place(window, work, Part::Third, false), Rect::new(300, 0, 1153, 1560));
        assert_eq!(place(window, work, Part::Half, false), Rect::new(300, 0, 1580, 1560));
        // Too wide to stay there: back just enough to be all on the screen.
        assert_eq!(place(window, work, Part::ThreeQuarters, false), Rect::new(300, 0, 2220, 1560));
        let late = Rect::sized(900, 200, 500, 900);
        assert_eq!(place(late, work, Part::ThreeQuarters, false), Rect::new(640, 0, 2560, 1560));
        let far_right = Rect::sized(2400, 200, 500, 900);
        assert_eq!(place(far_right, work, Part::Third, false), Rect::new(1707, 0, 2560, 1560));
        let off_left = Rect::sized(-200, 200, 500, 900);
        assert_eq!(place(off_left, work, Part::Third, false), Rect::new(0, 0, 853, 1560));
        // Maximized windows start at the left.
        assert_eq!(place(work, work, Part::Half, false), Rect::new(0, 0, 1280, 1560));
    }

    #[test]
    fn without_the_edge_portrait_windows_keep_their_top() {
        let portrait = Rect::new(-1600, -1612, 0, 908);
        let window = Rect::sized(-1500, -1000, 900, 500);
        assert_eq!(place(window, portrait, Part::Third, false), Rect::new(-1600, -1000, 0, -160));
        assert_eq!(place(window, portrait, Part::ThreeQuarters, false), Rect::new(-1600, -1000, 0, 890));
        let low = Rect::sized(-1500, 0, 900, 500);
        assert_eq!(place(low, portrait, Part::ThreeQuarters, false), Rect::new(-1600, -982, 0, 908));
    }

    #[test]
    fn portrait_is_landscape_with_width_and_height_swapped() {
        let (window, work) = (Rect::sized(1900, 300, 700, 500), Rect::new(0, 0, 2560, 1560));
        for part in Part::ALL {
            for to_edge in [true, false] {
                let upright = place(swapped(window), swapped(work), part, to_edge);
                assert_eq!(upright, swapped(place(window, work, part, to_edge)));
            }
        }
    }

    #[test]
    fn three_quarters_and_a_quarter_left_fill_the_screen() {
        let work = Rect::new(0, 0, 2559, 1400);
        let wide = place(Rect::sized(0, 0, 10, 10), work, Part::ThreeQuarters, true);
        assert_eq!((wide.left, wide.right), (0, 1919));
    }
}
