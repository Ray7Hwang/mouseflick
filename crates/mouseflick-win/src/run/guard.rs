//! Makes sure every key we press comes back up.
//!
//! Windows silently drops injected input while the window in front belongs to
//! a process above ours (see [`crate::integrity`]), or while the lock screen
//! or an administrator prompt is up. A shortcut can bring up such a window
//! itself. If that happens between a press and its release, the release is
//! lost and the key stays down for the whole session: with Ctrl or Alt stuck,
//! typing turns into shortcuts and the lock screen takes no password.
//!
//! So after sending, [`settle`] looks at the keys that were pressed. One that
//! still reads as down missed its release. One that reads as up while such a
//! window is in front cannot be trusted either, because Windows hides that
//! window's keyboard from us. A short-lived thread watches both kinds and
//! sends the release again as soon as Windows takes it.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, INPUT};

use super::send_input;
use crate::integrity;

/// How long a key we are unsure about must read as down before we release
/// it: longer than anyone holds a modifier to switch windows, so that we
/// hardly ever release a key the user is holding.
const HOLD: Duration = Duration::from_secs(1);
/// Releases to send for a key that surely missed its own. If it still reads
/// as down after these, the user is holding it.
const SURE_RELEASES: u8 = 3;
/// Releases to send for a key we are unsure about.
const UNSURE_RELEASES: u8 = 1;

/// What to do about a watched key.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Look again later.
    Wait,
    Release,
    /// It is up, or the user is holding it.
    Done,
}

/// A key whose release may be lost.
struct Owed {
    vk: u16,
    /// The release to send.
    up: INPUT,
    /// It read as down right after its release was sent.
    sure: bool,
    /// How long it has read as down without a break.
    held: Duration,
    /// Releases sent so far.
    sent: u8,
}

impl Owed {
    fn new(vk: u16, up: INPUT, sure: bool) -> Owed {
        Owed { vk, up, sure, held: Duration::ZERO, sent: 0 }
    }

    /// Decide what to do, `elapsed` after the last look. `down`: whether the
    /// key reads as down; `None` if the window in front hides that from us.
    fn look(&mut self, down: Option<bool>, elapsed: Duration) -> Verdict {
        let limit = if self.sure { SURE_RELEASES } else { UNSURE_RELEASES };
        match down {
            None => {
                self.held = Duration::ZERO;
                Verdict::Wait
            }
            Some(false) => Verdict::Done,
            Some(true) if self.sent >= limit => Verdict::Done,
            Some(true) => {
                self.held += elapsed;
                if !self.sure && self.held < HOLD {
                    return Verdict::Wait;
                }
                self.sent += 1;
                self.held = Duration::ZERO;
                Verdict::Release
            }
        }
    }
}

/// The keys being watched.
struct Watch {
    owed: Vec<Owed>,
    /// Whether the watching thread is alive.
    running: bool,
    /// When a key was last added.
    since: Option<Instant>,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch { owed: Vec::new(), running: false, since: None });

fn lock() -> MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Call right after sending keys, with each key pressed and its release.
/// Returns at once.
pub(super) fn settle(pressed: impl Iterator<Item = (u16, INPUT)>) {
    let hidden = integrity::out_of_reach(integrity::foreground());
    let owed: Vec<Owed> =
        pressed.map(|(vk, up)| Owed::new(vk, up, is_down(vk))).filter(|key| key.sure || hidden).collect();
    if owed.is_empty() {
        return;
    }
    let mut watch = lock();
    watch.owed.retain(|old| owed.iter().all(|new| new.vk != old.vk));
    watch.owed.extend(owed);
    watch.since = Some(Instant::now());
    if !watch.running {
        // Without a thread the keys stay on the list for the next one.
        watch.running = thread::Builder::new().name("key guard".into()).spawn(watch_keys).is_ok();
    }
}

/// The watching thread. Ends once there is nothing left to watch.
fn watch_keys() {
    let mut last = Instant::now();
    let mut pause = pause_after(Duration::ZERO);
    loop {
        thread::sleep(pause);
        let elapsed = last.elapsed();
        last = Instant::now();
        let readable = is_readable();
        let mut due = Vec::new();
        let mut watch = lock();
        watch.owed.retain_mut(|key| match key.look(readable.then(|| is_down(key.vk)), elapsed) {
            Verdict::Wait => true,
            Verdict::Done => false,
            Verdict::Release => {
                due.push(key.up);
                true
            }
        });
        if watch.owed.is_empty() {
            watch.running = false;
            return;
        }
        pause = pause_after(watch.since.map_or(Duration::ZERO, |since| since.elapsed()));
        // Sending may wait for other programs' keyboard hooks.
        drop(watch);
        // If it fails, the next look tries again.
        let _ = send_input(&due);
    }
}

/// How long to wait between looks, `age` after a key was added: a lost
/// release should be made good before the next keystroke, but the window in
/// the way may stay for minutes.
fn pause_after(age: Duration) -> Duration {
    Duration::from_millis(match age.as_secs() {
        0 => 25,
        1..10 => 100,
        _ => 500,
    })
}

fn is_down(vk: u16) -> bool {
    // SAFETY: a plain query. The top bit says whether the key is down.
    unsafe { GetAsyncKeyState(vk.into()) < 0 }
}

/// Whether we can read and send keys now: there is a window in front (there
/// is none while the session is locked) and it is not above us.
fn is_readable() -> bool {
    let front = integrity::foreground();
    front != 0 && !integrity::out_of_reach(front)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(25);
    const HIDDEN: Option<bool> = None;
    const UP: Option<bool> = Some(false);
    const DOWN: Option<bool> = Some(true);

    fn key(sure: bool) -> Owed {
        Owed::new(0x12, INPUT::default(), sure)
    }

    #[test]
    fn a_lost_release_is_sent_again_at_once() {
        let mut key = key(true);
        assert_eq!(key.look(DOWN, TICK), Verdict::Release);
        assert_eq!(key.look(UP, TICK), Verdict::Done);
    }

    #[test]
    fn nothing_is_sent_while_the_keyboard_is_hidden() {
        let mut key = key(true);
        for _ in 0..1000 {
            assert_eq!(key.look(HIDDEN, TICK), Verdict::Wait);
        }
        assert_eq!(key.look(DOWN, TICK), Verdict::Release);
    }

    #[test]
    fn a_key_the_user_holds_is_given_up_on() {
        let mut key = key(true);
        for _ in 0..SURE_RELEASES {
            assert_eq!(key.look(DOWN, TICK), Verdict::Release);
        }
        assert_eq!(key.look(DOWN, TICK), Verdict::Done);
    }

    #[test]
    fn an_unsure_key_is_released_once_after_a_while() {
        let mut key = key(false);
        assert_eq!(key.look(HIDDEN, TICK), Verdict::Wait);
        assert_eq!(key.look(DOWN, HOLD / 2), Verdict::Wait);
        // Time out of sight does not count as held.
        assert_eq!(key.look(HIDDEN, HOLD), Verdict::Wait);
        assert_eq!(key.look(DOWN, HOLD / 2), Verdict::Wait);
        assert_eq!(key.look(DOWN, HOLD / 2), Verdict::Release);
        assert_eq!(key.look(DOWN, TICK), Verdict::Done);
    }

    #[test]
    fn an_unsure_key_that_was_fine_gets_nothing() {
        let mut key = key(false);
        assert_eq!(key.look(HIDDEN, TICK), Verdict::Wait);
        assert_eq!(key.look(UP, TICK), Verdict::Done);
        assert_eq!(key.sent, 0);
    }

    /// Leaves out a release for real. No program reads this key, so it is
    /// safe to run while working: `cargo test guard -- --ignored`.
    #[test]
    #[ignore = "presses a key; needs an unlocked session with an ordinary window in front"]
    fn a_key_left_down_is_released() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        };
        const VK: u16 = 0xE8;
        let event = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(VK), dwFlags: flags, ..Default::default() },
            },
        };
        assert!(is_readable(), "needs an ordinary window in front");
        send_input(&[event(KEYBD_EVENT_FLAGS(0))]).unwrap();
        assert!(is_down(VK));
        settle([(VK, event(KEYEVENTF_KEYUP))].into_iter());
        thread::sleep(Duration::from_millis(300));
        assert!(!is_down(VK), "still down");
        assert!(!lock().running, "still watching");
    }
}
