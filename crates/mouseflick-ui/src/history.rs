//! Undo and redo: whole configs, as they were before each step.

use std::time::{Duration, Instant};

use mouseflick_core::config::Config;

/// Steps kept.
const DEPTH: usize = 50;

/// Edits of one field closer together than this are one step.
const SAME_STEP: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct History {
    undo: Vec<Config>,
    redo: Vec<Config>,
    /// The field edited last, and when.
    last: Option<(String, Instant)>,
}

impl History {
    /// `before` was just changed. Edits of one `field` after another become
    /// one step.
    pub fn record(&mut self, before: Config, field: Option<String>, now: Instant) {
        self.redo.clear();
        let goes_on = matches!((&self.last, &field), (Some((last, at)), Some(field))
            if last == field && now.duration_since(*at) < SAME_STEP);
        if !goes_on || self.undo.is_empty() {
            if self.undo.len() == DEPTH {
                self.undo.remove(0);
            }
            self.undo.push(before);
        }
        self.last = field.map(|f| (f, now));
    }

    /// Go a step back from `now`.
    pub fn undo(&mut self, now: &Config) -> Option<Config> {
        let before = self.undo.pop()?;
        self.redo.push(now.clone());
        self.last = None;
        Some(before)
    }

    /// Take the last undo back.
    pub fn redo(&mut self, now: &Config) -> Option<Config> {
        let after = self.redo.pop()?;
        self.undo.push(now.clone());
        self.last = None;
        Some(after)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(version: u32) -> Config {
        Config { version, ..Config::default() }
    }

    #[test]
    fn back_and_forth() {
        let (mut h, now) = (History::default(), Instant::now());
        h.record(config(1), None, now);
        h.record(config(2), None, now);
        assert_eq!(h.undo(&config(3)), Some(config(2)));
        assert_eq!(h.undo(&config(2)), Some(config(1)));
        assert!(!h.can_undo());
        assert_eq!(h.redo(&config(1)), Some(config(2)));
        // Something new forgets what was undone.
        h.record(config(2), None, now);
        assert!(!h.can_redo());
    }

    #[test]
    fn typing_is_one_step() {
        let (mut h, now) = (History::default(), Instant::now());
        let field = |f: &str| Some(f.to_string());
        h.record(config(1), field("name"), now);
        h.record(config(2), field("name"), now + Duration::from_millis(400));
        h.record(config(3), field("other"), now + Duration::from_millis(500));
        h.record(config(4), field("other"), now + Duration::from_secs(9));
        assert_eq!(h.undo(&config(5)), Some(config(4)));
        assert_eq!(h.undo(&config(4)), Some(config(3)));
        assert_eq!(h.undo(&config(3)), Some(config(1)));
    }

    #[test]
    fn it_does_not_grow_without_end() {
        let (mut h, now) = (History::default(), Instant::now());
        for i in 0..200 {
            h.record(config(i), None, now);
        }
        assert_eq!(h.undo.len(), DEPTH);
        assert_eq!(h.undo(&config(200)), Some(config(199)));
    }
}
