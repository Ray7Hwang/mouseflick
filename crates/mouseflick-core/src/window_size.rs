//! The size of the settings window: golden the first time, as it was left
//! after that.
//!
//! Sizes are in logical pixels (at 100 % scaling), so they look the same on
//! a screen with another scaling. Only the settings window writes the file
//! (`window.toml`); it is not part of the config, so importing, exporting
//! or restoring the defaults leaves it alone.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::store;

pub const FILE_NAME: &str = "window.toml";

/// Width over height.
pub const GOLDEN: f32 = std::f32::consts::GOLDEN_RATIO;
/// The first size, when the screen has room for it.
pub const FIRST_WIDTH: f32 = 1000.0;
/// Smaller than this, the pages do not fit.
pub const MIN: (f32, f32) = (860.0, 520.0);
/// Kept free around the window: room for the taskbar and the title bar.
const MARGIN: (f32, f32) = (40.0, 60.0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSize {
    pub width: f32,
    pub height: f32,
    /// The size above is then the one it restores to.
    pub maximized: bool,
}

impl WindowSize {
    /// Read the file in `dir`; `None` if there is none yet, or it makes no
    /// sense.
    pub fn load(dir: &Path) -> Option<WindowSize> {
        let size: WindowSize = store::read(&dir.join(FILE_NAME));
        let sane = |v: f32| v.is_finite() && v >= 100.0;
        (sane(size.width) && sane(size.height)).then_some(size)
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        store::write(&dir.join(FILE_NAME), text.as_bytes()).map_err(|e| e.to_string())
    }

    /// The size to open at on a screen with `room` (its free area), from
    /// what was saved, if anything.
    pub fn opening(saved: Option<WindowSize>, room: (f32, f32)) -> WindowSize {
        let (most_w, most_h) = (room.0 - MARGIN.0, room.1 - MARGIN.1);
        match saved {
            // Kept within the screen, which may be smaller than it was.
            Some(s) => WindowSize {
                width: s.width.min(most_w).max(MIN.0).round(),
                height: s.height.min(most_h).max(MIN.1).round(),
                maximized: s.maximized,
            },
            None => {
                let (w, h) = (FIRST_WIDTH, FIRST_WIDTH / GOLDEN);
                // Smaller screens get the same shape, smaller.
                let fit = (most_w / w).min(most_h / h).min(1.0);
                WindowSize {
                    width: (w * fit).max(MIN.0).round(),
                    height: (h * fit).max(MIN.1).round(),
                    maximized: false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_size_is_golden() {
        let s = WindowSize::opening(None, (2560.0, 1400.0));
        assert_eq!((s.width, s.height), (1000.0, 618.0));
        assert!((s.width / s.height - GOLDEN).abs() < 0.01);
    }

    #[test]
    fn a_small_screen_gets_the_same_shape_smaller() {
        // 1366 × 768 at 100 %, less the taskbar.
        let s = WindowSize::opening(None, (1366.0, 728.0));
        assert_eq!((s.width, s.height), (1000.0, 618.0));
        let s = WindowSize::opening(None, (1280.0, 640.0));
        assert_eq!(s.height, 580.0);
        assert!((s.width / s.height - GOLDEN).abs() < 0.01);
    }

    #[test]
    fn the_last_size_comes_back_within_the_screen() {
        let last = WindowSize { width: 1400.0, height: 900.0, maximized: true };
        assert_eq!(WindowSize::opening(Some(last), (2560.0, 1400.0)), last);
        let smaller = WindowSize::opening(Some(last), (1280.0, 680.0));
        assert_eq!((smaller.width, smaller.height, smaller.maximized), (1240.0, 620.0, true));
        let tiny = WindowSize { width: 300.0, height: 200.0, maximized: false };
        assert_eq!(WindowSize::opening(Some(tiny), (2560.0, 1400.0)).width, MIN.0);
    }

    #[test]
    fn the_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("mf-window-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(WindowSize::load(&dir), None);
        let size = WindowSize { width: 1111.0, height: 686.0, maximized: false };
        size.save(&dir).unwrap();
        assert_eq!(WindowSize::load(&dir), Some(size));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
