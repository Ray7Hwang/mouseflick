//! A pointer speed for every mouse.
//!
//! Windows has one pointer speed for all mice, so a user with a fast mouse
//! at the desk and a slow one on the road changes it back and forth. This
//! remembers the speed last chosen with each mouse, and one for when none is
//! plugged in (a built-in touchpad or pointer). Only the background program
//! writes the file (`mice.toml`); names the user gives to mice are in the
//! config.
//!
//! Which mouse is in use cannot be told from what is plugged in: keyboards
//! and receivers report themselves as mice too. So a mouse counts once it
//! *moves* ([`Mice::moved`]).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::command::is_default;
use crate::store;

pub const FILE_NAME: &str = "mice.toml";

/// The id of "no mouse plugged in".
pub const BUILT_IN: &str = "built-in";

/// A pointer speed as Windows counts it: 1 to 20, 10 being normal.
pub type Speed = u8;

pub const SPEEDS: std::ops::RangeInclusive<Speed> = 1..=20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mouse {
    /// The device: `VID_046D&PID_C547`, or [`BUILT_IN`].
    pub id: String,
    /// What the device calls itself, if anything useful.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub product: String,
    /// `None`: seen, but no speed chosen yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<Speed>,
}

/// The file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mice {
    /// The id of the mouse in use.
    #[serde(skip_serializing_if = "is_default")]
    pub current: String,
    /// In the order they were first used.
    #[serde(rename = "mouse", skip_serializing_if = "Vec::is_empty")]
    pub mice: Vec<Mouse>,
}

impl Mice {
    /// Read the file in `dir`; a damaged one means starting over.
    pub fn load(dir: &Path) -> Mice {
        let mut mice: Mice = store::read(&dir.join(FILE_NAME));
        for m in &mut mice.mice {
            m.speed = m.speed.filter(|s| SPEEDS.contains(s));
        }
        mice
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        store::write(&dir.join(FILE_NAME), text.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn get(&self, id: &str) -> Option<&Mouse> {
        self.mice.iter().find(|m| m.id == id)
    }

    /// The mouse in use.
    pub fn current(&self) -> Option<&Mouse> {
        self.get(&self.current)
    }

    /// A mouse moved. Returns the speed to set, if another one than `now` is
    /// remembered for it; a mouse seen for the first time keeps the speed it
    /// finds.
    pub fn moved(&mut self, id: &str, product: &str, now: Speed) -> Option<Speed> {
        self.current = id.to_string();
        match self.mice.iter_mut().find(|m| m.id == id) {
            Some(mouse) => {
                if !product.is_empty() {
                    mouse.product = product.to_string();
                }
                mouse.speed.filter(|&s| s != now)
            }
            None => {
                self.mice.push(Mouse { id: id.into(), product: product.into(), speed: None });
                None
            }
        }
    }

    /// The speed was changed, by the user or in Windows' settings: the mouse
    /// in use keeps it. Returns whether that is news.
    pub fn chosen(&mut self, speed: Speed) -> bool {
        let current = self.current.clone();
        match self.mice.iter_mut().find(|m| m.id == current) {
            Some(mouse) if mouse.speed != Some(speed) && SPEEDS.contains(&speed) => {
                mouse.speed = Some(speed);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mouse_gets_its_speed_back() {
        let mut mice = Mice::default();
        // On the road, without a mouse: the speed found is kept, then chosen.
        assert_eq!(mice.moved(BUILT_IN, "", 10), None);
        assert!(mice.chosen(5) && !mice.chosen(5));
        // A new mouse starts at the speed it finds.
        assert_eq!(mice.moved("A", "Fast", 5), None);
        assert_eq!(mice.current().unwrap().speed, None);
        assert!(mice.chosen(1));
        // From then on each gets its own.
        assert_eq!(mice.moved(BUILT_IN, "", 1), Some(5));
        assert_eq!(mice.moved("A", "", 5), Some(1));
        assert_eq!(mice.moved("A", "", 1), None);
        assert_eq!(mice.get("A").unwrap().product, "Fast");
        assert!(!mice.chosen(0) && !mice.chosen(21));
    }

    #[test]
    fn nothing_is_remembered_before_a_mouse_is_known() {
        assert!(!Mice::default().chosen(7));
    }

    #[test]
    fn the_file_reads_back_and_damage_means_starting_over() {
        let dir = std::env::temp_dir().join(format!("mouseflick-mice-{}", std::process::id()));
        let mut mice = Mice::default();
        mice.moved("VID_046D&PID_C547", "USB Receiver", 10);
        mice.chosen(3);
        mice.save(&dir).unwrap();
        assert_eq!(Mice::load(&dir), mice);
        std::fs::write(dir.join(FILE_NAME), "current = \"A\"\n[[mouse]]\nid = \"A\"\nspeed = 99\n").unwrap();
        assert_eq!(Mice::load(&dir).current().unwrap().speed, None);
        std::fs::write(dir.join(FILE_NAME), "\0\0\0").unwrap();
        assert_eq!(Mice::load(&dir), Mice::default());
        assert!(dir.join("mice.toml.damaged").exists() && !dir.join(FILE_NAME).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
