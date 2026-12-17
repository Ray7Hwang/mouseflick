//! Running actions, one after another, away from the mouse: a command may
//! wait for a window, a delay, or an answer.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use mouseflick_core::command::{ControlOp, Osd};
use mouseflick_core::engine::Fired;
use mouseflick_core::i18n::fill;
use mouseflick_win::run::{self, Host, Target};
use mouseflick_win::{journal, paint};

use super::{Order, Shared, keep_running, lock, order, problem};

/// An action to run, and where.
pub struct Job {
    /// When the gesture was made.
    pub made: Instant,
    pub fired: Fired,
    pub target: Target,
}

/// An action that had to wait longer than this for the one before is dropped:
/// by now it would come as a surprise, perhaps to another window.
const STALE: Duration = Duration::from_secs(3);

/// Start the thread; jobs go in at the returned end.
pub fn start(shared: &'static Shared) -> Sender<Job> {
    let (tx, rx) = channel();
    keep_running("actions", move || work(shared, &rx));
    tx
}

/// What commands need from the rest of the program.
struct Desk(&'static Shared);

impl Host for Desk {
    fn control(&mut self, op: ControlOp) {
        order(self.0, Order::Control(op));
    }

    fn osd(&mut self, osd: &Osd) {
        paint::text(osd);
    }

    fn tile_to_edge(&self) -> bool {
        self.0.config().preferences.tile_to_edge
    }
}

fn work(shared: &'static Shared, jobs: &Receiver<Job>) {
    for Job { made, fired, mut target } in jobs {
        if made.elapsed() > STALE {
            journal::note(&format!("“{}” was dropped: the action before it took too long", fired.action));
            continue;
        }
        // Counted first: a command may end the program.
        lock(&shared.usage).count(&fired.gesture);
        shared.save_soon();
        let report = run::run(&fired.commands, &mut target, &mut Desk(shared));
        if let Some(first) = report.errors.first() {
            journal::note(&format!(
                "“{}” did not run completely: {}",
                fired.action,
                report.errors.join("; ")
            ));
            problem(&fill(shared.texts().action_failed, &[&fired.action, first]));
        }
    }
}
