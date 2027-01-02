//! From mouse events to actions.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use mouseflick_core::config::{Button, Config, Preferences};
use mouseflick_core::engine::{Engine, Fired, Outcome};
use mouseflick_core::geometry::Point;
use mouseflick_core::i18n::fill;
use mouseflick_core::press::{End, Press};
use mouseflick_core::strokes::{self, Abandoned};
use mouseflick_win::hook::{self, Event, Events, Kind, PressWatch};
use mouseflick_win::run::Target;
use mouseflick_win::{desktop, journal, menus, paint, process};

use super::actions::Job;
use super::{Shared, lock, open_settings, problem};

/// How often to look up while a press is open: its release may never come
/// (see [`PressWatch`]).
const LOOK_EVERY: Duration = Duration::from_millis(150);

/// The press being followed.
#[derive(Default)]
struct Current {
    window: isize,
    exe: String,
    start: (i32, i32),
    /// Names it to the hook.
    time: u32,
    /// Its trail shows on the screen.
    shown: bool,
    /// Given up while it was still a plain click: should its release turn up
    /// after all, the click is given back.
    click_owed: bool,
}

struct Gestures<'a> {
    shared: &'static Shared,
    jobs: &'a Sender<Job>,
    prefs: Preferences,
    press: Press,
    current: Current,
    watch: PressWatch,
    rival: Rival,
}

/// Follow the events for good.
pub fn run(shared: &'static Shared, events: &Events, jobs: &Sender<Job>) {
    process::raise_thread_priority();
    let mut version = shared.version.load(Ordering::Acquire);
    let config = shared.config();
    let mut gestures = Gestures {
        shared,
        jobs,
        prefs: config.preferences.clone(),
        press: Press::new(compile(&config)),
        current: Current::default(),
        watch: PressWatch::default(),
        rival: Rival::default(),
    };
    drop(config);
    // If this is a restart after a panic, its trail may still be there.
    paint::end_trail();
    let mut last_event = Instant::now();
    loop {
        let timeout = gestures.press.is_open().then(|| gestures.patience(last_event.elapsed()));
        let Some(event) = events.next(timeout) else {
            gestures.look_up(last_event.elapsed());
            continue;
        };
        last_event = Instant::now();
        let newest = shared.version.load(Ordering::Acquire);
        if version != newest {
            version = newest;
            let config = shared.config();
            gestures.prefs = config.preferences.clone();
            gestures.press.set_engine(compile(&config));
        }
        gestures.event(event);
    }
}

fn compile(config: &Config) -> Engine {
    let engine = Engine::new(config);
    let unknown: Vec<&str> = engine.unknown().collect();
    if !unknown.is_empty() {
        journal::note(&format!("no shape is known for these gestures: {}", unknown.join(", ")));
    }
    engine
}

impl Gestures<'_> {
    /// How long holding still while drawing is allowed.
    fn timeout(&self) -> Option<Duration> {
        let ms = self.prefs.gesture_timeout_ms;
        (ms > 0 && self.press.is_drawing()).then(|| Duration::from_millis(ms.into()))
    }

    /// How long to wait for the next event.
    fn patience(&self, quiet: Duration) -> Duration {
        self.timeout().map_or(LOOK_EVERY, |t| t.saturating_sub(quiet).min(LOOK_EVERY))
    }

    /// No event for a while, with a press open.
    fn look_up(&mut self, quiet: Duration) {
        let still = self.timeout().is_some_and(|t| quiet >= t);
        if !still && !self.watch.is_lost(self.current.time) {
            return;
        }
        if self.press.is_drawing() {
            self.log(if still { Abandoned::HeldStill } else { Abandoned::CutOff }.label());
        }
        self.current.click_owed = !still && self.press.is_click_so_far();
        self.press.cancel();
        self.give_up();
    }

    /// The press is over as far as gestures go, but its button may be down.
    fn give_up(&mut self) {
        hook::abandon(self.current.time);
        self.end_trail();
    }

    fn end_trail(&mut self) {
        if std::mem::take(&mut self.current.shown) {
            paint::end_trail();
        }
    }

    fn event(&mut self, event: Event) {
        let at = Point::new(event.x.into(), event.y.into());
        match event.kind {
            Kind::Down => self.down(event, at),
            Kind::Move => {
                if self.press.moved(at) && self.current.shown {
                    paint::extend_trail(at);
                }
            }
            Kind::QuickClick => hook::click(Button::Left),
            Kind::Wheel(delta) => {
                for fired in self.press.wheel(delta) {
                    self.fire(fired, event);
                }
            }
            Kind::Click(button) => {
                if let Some(fired) = self.press.click(button) {
                    self.fire(fired, event);
                }
            }
            Kind::Cancel => {
                if let Some(End::Cancelled { drawing: true }) = self.press.cancel() {
                    self.log(Abandoned::Cancelled.label());
                }
                self.give_up();
            }
            Kind::Up => match self.press.release(at) {
                Some(End::Released(outcome)) => self.released(outcome, event),
                Some(_) => self.end_trail(),
                // A press given up earlier.
                None if std::mem::take(&mut self.current.click_owed) => {
                    hook::click(self.prefs.trigger_button)
                }
                None => {}
            },
        }
    }

    fn down(&mut self, event: Event, at: Point) {
        let window = desktop::window_at(event.x, event.y);
        let info = desktop::window_info(window);
        self.end_trail();
        self.current = Current {
            window,
            exe: info.exe.clone(),
            start: (event.x, event.y),
            time: event.time,
            shown: self.prefs.show_trail,
            click_owed: false,
        };
        if !self.press.begin(at, info) {
            // Gestures are off here, which the hook did not know.
            self.current.shown = false;
            hook::hand_back(event.time, self.prefs.trigger_button);
            if !self.press.depends_on_title() {
                hook::refuse(window);
            }
            return;
        }
        self.watch = PressWatch::default();
        if self.current.shown {
            let p = &self.prefs;
            paint::begin_trail(at, p.trail_color, p.trail_width, p.hide_from_capture);
        }
        self.rival.look(self.shared);
        menus::menu_expected();
    }

    fn released(&mut self, outcome: Outcome, event: Event) {
        self.end_trail();
        if let Some(label) = strokes::label(&outcome) {
            self.log(&label);
            if self.shared.learn_next.swap(false, Ordering::AcqRel) {
                return open_settings(self.shared, Some(self.press.trail()));
            }
        }
        match outcome {
            Outcome::Click => hook::click(self.prefs.trigger_button),
            Outcome::Matched(fired) => {
                if self.prefs.show_action_name && !fired.commands.is_empty() {
                    paint::name(&fired.action, event.x, event.y, self.prefs.hide_from_capture);
                }
                self.fire(fired, event);
            }
            Outcome::Unrecognized(reading) => {
                *lock(&self.shared.unrecognized) = self.press.trail().to_vec();
                if self.prefs.learn_prompt {
                    offer_to_learn(self.shared, self.press.trail().to_vec(), &reading);
                }
            }
        }
    }

    fn fire(&self, fired: Fired, event: Event) {
        let target =
            Target { window: self.current.window, start: self.current.start, end: (event.x, event.y) };
        // The other end lives as long as the program.
        let _ = self.jobs.send(Job { made: Instant::now(), fired, target });
    }

    /// Add the stroke to the stroke log, if one is kept.
    fn log(&self, label: &str) {
        if !self.prefs.log_strokes {
            return;
        }
        let line = strokes::format(&journal::local_time(), &self.current.exe, label, self.press.trail());
        if let Err(e) = strokes::append(&self.shared.dir, &line) {
            journal::note(&format!("could not write the stroke log: {e}"));
        }
    }
}

/// Ask, without holding anything up, whether to learn a stroke.
fn offer_to_learn(shared: &'static Shared, trail: Vec<Point>, reading: &str) {
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let question = fill(shared.texts().learn_question, &[reading]);
    let asking = std::thread::Builder::new().spawn(move || {
        if process::message(&question, true) {
            open_settings(shared, Some(&trail));
        }
        ASKING.store(false, Ordering::Release);
    });
    if asking.is_err() {
        ASKING.store(false, Ordering::Release);
    }
}

/// Notices the original StrokeIt running at the same time, and says so once:
/// both act on the same button, and which of the two answers depends on
/// things nobody sees. Looked for when a press begins, a minute apart.
#[derive(Default)]
struct Rival {
    told: bool,
    looked: Option<Instant>,
}

impl Rival {
    fn look(&mut self, shared: &Shared) {
        if self.told || self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.looked = Some(Instant::now());
        if process::strokeit_is_running() {
            self.told = true;
            journal::note("StrokeIt is running as well");
            problem(shared.texts().strokeit_running);
        }
    }
}
