//! Looking after things: that the hook is installed, that a changed config
//! is read, that counts reach the disk.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use mouseflick_core::config::{self, Config};
use mouseflick_win::hook::Watchdog;
use mouseflick_win::process::FolderWatch;
use mouseflick_win::{journal, link};

use super::{Order, Shared, lock, order};

/// How long counts may wait to be written; not long while somebody looks.
const SAVE_WITHIN: Duration = Duration::from_secs(30);
const SAVE_WITHIN_OPEN: Duration = Duration::from_millis(300);

/// Tells versions of a file apart.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

pub fn run(shared: &'static Shared) {
    let path = shared.dir.join(config::FILE_NAME);
    let mut folder = FolderWatch::new(&shared.dir);
    if let Err(e) = &folder {
        journal::note(&format!("the config folder cannot be watched: {e}"));
    }
    let mut watchdog = Watchdog::default();
    let mut last = stamp(&path);
    let mut save_at: Option<Instant> = None;
    let mut saved = true;
    loop {
        for reason in std::mem::take(&mut *lock(&shared.unsettled)) {
            watchdog.unsettled(reason);
        }
        let mut wait = watchdog.poll();

        let now = Instant::now();
        if shared.unsaved.load(Ordering::Acquire) {
            let within = if saved && link::is_open() { SAVE_WITHIN_OPEN } else { SAVE_WITHIN };
            let at = save_at.map_or(now + within, |at| at.min(now + within));
            save_at = Some(at);
            if at <= now {
                saved = shared.save();
                save_at = None;
            } else {
                wait = wait.min(at - now);
            }
        }

        match &folder {
            // Deleted, and perhaps made again by now.
            Ok(watched) if !watched.wait(&shared.keeper, wait) => folder = FolderWatch::new(&shared.dir),
            Ok(_) => {}
            Err(_) => {
                shared.keeper.wait(Some(wait));
                folder = FolderWatch::new(&shared.dir);
            }
        }
        // Whatever it was that ended the wait.
        if stamp(&path) != last {
            // An editor may still be writing.
            std::thread::sleep(Duration::from_millis(50));
            let now = stamp(&path);
            if now.is_some() && now != last {
                last = now;
                order(shared, Order::Config(Config::load(&path)));
            }
        }
    }
}
