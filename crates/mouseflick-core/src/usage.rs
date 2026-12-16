//! How often gestures were used: in all, and each of them.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{gesture, store};

pub const FILE_NAME: &str = "usage.toml";

/// The file, written by the background program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// Actions run in all.
    pub fired: u64,
    /// …and by gesture, under its canonical name. Counted later than
    /// `fired`, so these may add up to less.
    pub gestures: BTreeMap<String, u64>,
}

impl Usage {
    /// Read the file in `dir`; a damaged one means starting over.
    pub fn load(dir: &Path) -> Usage {
        store::read(&dir.join(FILE_NAME))
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        store::write(&dir.join(FILE_NAME), text.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn count(&mut self, gesture: &str) {
        self.fired += 1;
        match self.gestures.get_mut(gesture) {
            Some(n) => *n += 1,
            None => {
                self.gestures.insert(gesture.to_string(), 1);
            }
        }
    }

    /// How often a gesture was used.
    pub fn of(&self, name: &str) -> u64 {
        self.gestures.get(&gesture::canonical(name)).copied().unwrap_or(0)
    }

    /// The gestures used most, most first.
    pub fn top(&self) -> Vec<(&str, u64)> {
        let mut all: Vec<(&str, u64)> = self.gestures.iter().map(|(g, &n)| (g.as_str(), n)).collect();
        all.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("mouseflick-usage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A file from before gestures were counted one by one.
        std::fs::write(dir.join(FILE_NAME), "fired = 14484\n").unwrap();
        let mut usage = Usage::load(&dir);
        for g in ["Up", "\\ Down", "\\ Down"] {
            usage.count(g);
        }
        usage.save(&dir).unwrap();
        let usage = Usage::load(&dir);
        assert_eq!((usage.fired, usage.of("DR"), usage.of("C")), (14487, 2, 0));
        assert_eq!(usage.top(), [("\\ Down", 2), ("Up", 1)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
