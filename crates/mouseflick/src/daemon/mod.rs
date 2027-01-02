//! The background program.
//!
//! Its threads, each asleep until it has something to do:
//!
//! | thread | does | talks to it |
//! |---|---|---|
//! | main | tray icon, requests, what Windows announces | [`order`] |
//! | hook | passes mouse events on, see [`mouseflick_win::hook`] | Windows |
//! | [`gestures`] | turns events into gestures and finds their action | the hook |
//! | [`actions`] | runs the commands, which may take their time | `gestures` |
//! | paint | the trail and text, see [`mouseflick_win::paint`] | all |
//! | pointer | looks at what the pointer rests on, see [`mouseflick_win::quick`] | the hook |
//! | menus | keeps Explorer's menu quick, see [`mouseflick_win::menus`] | main, `gestures` |
//! | [`keeper`] | watches the hook and the config, writes files | [`Shared::tend`] |
//!
//! A panic in one of them is written down and that thread starts over; the
//! others go on. Should the whole program die, the guard starts it again.

mod actions;
mod gestures;
mod keeper;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use mouseflick_core::command::{ControlOp, Osd, Rgb, VAlign};
use mouseflick_core::config::{self, Config, Opened};
use mouseflick_core::geometry::Point;
use mouseflick_core::i18n::{Language, Texts, fill};
use mouseflick_core::mice::Mice;
use mouseflick_core::quick::QuickClicks;
use mouseflick_core::usage::Usage;
use mouseflick_win::link::{self, News};
use mouseflick_win::main_window::{self, Notice, Request, Window};
use mouseflick_win::signal::Signal;
use mouseflick_win::startup::{self, SetUp};
use mouseflick_win::tray::{Item, Tray};
use mouseflick_win::{desktop, hook, journal, menus, paint, pointer, process, quick};

use crate::files;

/// Lock, whatever happened to a thread that held it before: what is kept
/// behind these locks is whole at every moment.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the threads share.
struct Shared {
    /// The folder of the config and the files beside it.
    dir: PathBuf,
    config: Mutex<Arc<Config>>,
    /// Goes up with every new config.
    version: AtomicU32,
    usage: Mutex<Usage>,
    mice: Mutex<Mice>,
    /// Those two have changed since they were written.
    unsaved: AtomicBool,
    /// The last try to write them failed.
    cannot_save: AtomicBool,
    /// Why the hook may have been dropped, for the keeper.
    unsettled: Mutex<Vec<&'static str>>,
    /// The next stroke is to be learned, not run.
    learn_next: AtomicBool,
    /// The last stroke that was no gesture.
    unrecognized: Mutex<Vec<Point>>,
    orders: Mutex<VecDeque<Order>>,
    keeper: Signal,
}

impl Shared {
    fn config(&self) -> Arc<Config> {
        Arc::clone(&lock(&self.config))
    }

    fn texts(&self) -> &'static Texts {
        language(&self.config()).texts()
    }

    /// Have the keeper look around.
    fn tend(&self) {
        self.keeper.raise();
    }

    /// Have the usage count and the mice written, soon.
    fn save_soon(&self) {
        self.unsaved.store(true, Ordering::Release);
        self.tend();
    }

    /// Write them now, if they changed. `false` if that failed; they are
    /// still to be written then.
    fn save(&self) -> bool {
        if !self.unsaved.swap(false, Ordering::AcqRel) {
            return true;
        }
        // Not under the lock: writing to the disk takes a while.
        let (usage, mice) = (lock(&self.usage).clone(), lock(&self.mice).clone());
        let saved = usage.save(&self.dir).and(mice.save(&self.dir));
        link::tell(News::Changed);
        match &saved {
            Ok(()) => self.cannot_save.store(false, Ordering::Release),
            Err(e) => {
                self.unsaved.store(true, Ordering::Release);
                // It will be tried for as long as it takes; said once.
                if !self.cannot_save.swap(true, Ordering::AcqRel) {
                    journal::note(&format!("could not write to {}: {e}", self.dir.display()));
                }
            }
        }
        saved.is_ok()
    }
}

static SHARED: OnceLock<Shared> = OnceLock::new();

/// Something for the main thread to do.
enum Order {
    Control(ControlOp),
    /// The config file changed: this is what it says now.
    Config(Result<Config, String>),
}

fn order(shared: &Shared, order: Order) {
    lock(&shared.orders).push_back(order);
    main_window::wake();
}

/// The language set, or the one Windows is in.
fn language(config: &Config) -> Language {
    config.preferences.language.unwrap_or_else(|| Language::from_locale(&process::locale()))
}

/// Run `work` on a thread of its own, over and over should it panic.
fn keep_running(name: &'static str, mut work: impl FnMut() + Send + 'static) {
    let started = std::thread::Builder::new().name(name.into()).spawn(move || {
        while std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut work)).is_err() {
            journal::note(&format!("the {name} thread is started again"));
            // Should it panic every time, it must not do so all the time.
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    if let Err(e) = started {
        journal::note(&format!("could not start the {name} thread: {e}"));
    }
}

/// A short notice near the bottom of the screen.
fn notice(text: &str) {
    paint::text(&Osd { text: text.into(), duration_ms: 1500, color: NOTICE, ..small() });
}

/// One about something that went wrong.
fn problem(text: &str) {
    paint::text(&Osd { text: text.into(), duration_ms: 4000, color: Rgb(0xFF, 0x8A, 0x8A), ..small() });
}

const NOTICE: Rgb = Rgb(0xF2, 0xF5, 0xF8);

fn small() -> Osd {
    Osd { size: 13, v_align: VAlign::Bottom, ..Osd::default() }
}

/// Open the settings window, with a stroke to learn if there is one.
fn open_settings(shared: &Shared, stroke: Option<&[Point]>) {
    if let Some(points) = stroke
        && let Err(e) = mouseflick_ui::hand_over_stroke(&shared.dir, points)
    {
        journal::note(&format!("could not hand the stroke over: {e}"));
    }
    if !link::tell(News::Show)
        && let Err(e) = process::spawn_self(&[crate::SETTINGS_FLAG])
    {
        journal::note(&format!("could not open the settings window: {e}"));
    }
}

/// Run until told to quit. Returning means that; anything else ends the
/// process with a code the guard takes for a failure.
pub fn run() {
    let Some(_claim) = process::Claim::take("MouseFlick background") else {
        fail("another one is running, without a guard")
    };
    process::use_physical_pixels();
    process::without_input_methods();
    let dir = files::dir();
    journal::open(&dir);
    journal::note(&format!("started: MouseFlick {}", env!("CARGO_PKG_VERSION")));
    paint::start();

    let path = dir.join(config::FILE_NAME);
    let system_language = Language::from_locale(&process::locale());
    let config = match config::open(&path, system_language) {
        Opened::Read(config) => config,
        Opened::New(config) => {
            if let Err(e) = config.save(&path) {
                journal::note(&format!("could not write the first config: {e}"));
            }
            config
        }
        Opened::Damaged(config, why) => {
            journal::note(&format!("the config is damaged, using the last good one: {why}"));
            problem(&fill(language(&config).texts().config_damaged, &[&why]));
            config
        }
    };
    let Ok(keeper) = Signal::new() else { fail("Windows is out of handles") };
    let (usage, mice) = (Usage::load(&dir), Mice::load(&dir));
    let shared = SHARED.get_or_init(|| Shared {
        dir,
        config: Mutex::new(Arc::new(config)),
        version: AtomicU32::new(0),
        usage: Mutex::new(usage),
        mice: Mutex::new(mice),
        unsaved: AtomicBool::new(false),
        cannot_save: AtomicBool::new(false),
        unsettled: Mutex::default(),
        learn_next: AtomicBool::new(false),
        unrecognized: Mutex::default(),
        orders: Mutex::default(),
        keeper,
    });
    let mut main = Main { shared, tray: None, paused: false };
    main.apply();
    let Some(events) = hook::start() else { fail("the hook was started twice") };
    let jobs = actions::start(shared);
    keep_running("gestures", move || gestures::run(shared, &events, &jobs));
    keep_running("keeper", move || keeper::run(shared));
    keep_running("pointer", quick::watch);
    keep_running("menus", menus::run);
    match startup::set_up() {
        SetUp::Ready => {}
        SetUp::Created => {
            let text = shared.texts().first_run.into();
            paint::text(&Osd { text, duration_ms: 8000, color: NOTICE, ..small() });
        }
        SetUp::Failed => problem(shared.texts().no_task),
    }

    let run = main_window::run(
        |window| {
            window.watch_mice(main_watches_mice(shared));
        },
        {
            let mut first = true;
            move |window, notice| {
                if std::mem::take(&mut first) {
                    main.show_tray(window);
                    process::trim_memory();
                }
                main.handle(window, notice);
            }
        },
    );
    if let Err(e) = run {
        fail(&format!("the main window failed: {e}"));
    }
    hook::stop();
    shared.save();
    let (by_hand, injected) = hook::presses();
    journal::note(&format!(
        "quit: {} gestures in all; {by_hand} presses by hand and {injected} by programs since the start",
        lock(&shared.usage).fired
    ));
}

fn fail(why: &str) -> ! {
    journal::open(&files::dir());
    journal::note(&format!("could not start: {why}"));
    std::process::exit(1);
}

/// Whether the mouse in use matters: its speed is to be remembered, and it
/// is at this computer. In a remote session the speed that counts is that of
/// the computer the user sits at.
fn main_watches_mice(shared: &Shared) -> bool {
    shared.config().preferences.remember_pointer_speed && !desktop::is_remote()
}

/// The entries of the tray menu.
#[derive(Debug, Clone, Copy)]
enum Choice {
    Enabled,
    Ignore,
    Settings,
    Reload,
    Autostart,
    Quit,
}

/// What the main thread keeps.
struct Main {
    shared: &'static Shared,
    tray: Option<Tray>,
    paused: bool,
}

impl Main {
    fn handle(&mut self, window: &Window, notice: Notice) {
        let shared = self.shared;
        match notice {
            Notice::Wake => {
                while let Some(order) = { lock(&shared.orders).pop_front() } {
                    self.carry_out(window, order);
                }
            }
            Notice::Request(Request::Open) if self.paused => {
                self.set_paused(false);
                self::notice(shared.texts().resumed);
            }
            Notice::Request(Request::Open) | Notice::TrayOpen => open_settings(shared, None),
            Notice::Request(Request::Quit) => window.close(),
            Notice::Request(Request::Pause) => self.set_paused(true),
            Notice::Request(Request::Resume) => self.set_paused(false),
            Notice::TrayMenu => self.menu(window),
            Notice::TaskbarCreated => {
                menus::refresh();
                if self.tray.take().is_some() {
                    self.show_tray(window);
                }
            }
            Notice::TrayMissing => {
                if let Some(tray) = &self.tray {
                    tray.add();
                }
            }
            Notice::Unsettled(what) => {
                lock(&shared.unsettled).push(what);
                shared.tend();
                window.watch_mice(main_watches_mice(shared));
            }
            Notice::Mouse(found) => {
                let speed = lock(&shared.mice).moved(&found.id, &found.product, pointer::speed());
                if let Some(speed) = speed {
                    pointer::set_speed(speed);
                }
                shared.save_soon();
            }
            Notice::SpeedChanged => {
                if main_watches_mice(shared) && lock(&shared.mice).chosen(pointer::speed()) {
                    shared.save_soon();
                }
                link::tell(News::Changed);
            }
            Notice::EndSession => {
                shared.save();
                journal::note("Windows is shutting down or signing out");
            }
        }
    }

    fn carry_out(&mut self, window: &Window, order: Order) {
        let shared = self.shared;
        match order {
            Order::Control(ControlOp::Settings) => open_settings(shared, None),
            Order::Control(ControlOp::Learn) => {
                let last = lock(&shared.unrecognized).clone();
                if last.is_empty() {
                    shared.learn_next.store(true, Ordering::Release);
                    notice(shared.texts().draw_to_learn);
                } else {
                    open_settings(shared, Some(&last));
                }
            }
            Order::Control(ControlOp::Pause) => {
                self.set_paused(true);
                let texts = shared.texts();
                notice(if self.tray.is_some() { texts.paused } else { texts.paused_no_tray });
            }
            Order::Control(ControlOp::IgnoreNext) => hook::ignore_next(),
            Order::Control(ControlOp::Reload) => self.reload(window),
            Order::Control(ControlOp::Quit) => window.close(),
            Order::Config(Ok(config)) => {
                *lock(&shared.config) = Arc::new(config);
                self.apply();
                // The language may be another, too.
                self.tray = None;
                self.show_tray(window);
                window.watch_mice(main_watches_mice(shared));
                link::tell(News::Changed);
            }
            Order::Config(Err(why)) => {
                journal::note(&format!("the config has an error, keeping the one before: {why}"));
                problem(&fill(shared.texts().config_rejected, &[&why]));
            }
        }
    }

    fn reload(&mut self, window: &Window) {
        let config = Config::load(&self.shared.dir.join(config::FILE_NAME));
        self.carry_out(window, Order::Config(config));
    }

    /// Have the hook and the gesture thread go by the config as it is now.
    fn apply(&self) {
        let config = self.shared.config();
        let p = &config.preferences;
        hook::configure(p.trigger_button, p.ignore_key, &config.button_gestures());
        quick::configure(p.quick_clicks.then(|| {
            let clicks = QuickClicks::new(&config);
            Box::new(move |window: &_| clicks.wanted(window)) as quick::Rule
        }));
        menus::keep_ready(p.ready_menus);
        self.shared.version.fetch_add(1, Ordering::AcqRel);
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        hook::set_enabled(!paused);
        main_window::set_paused(paused);
        if let Some(tray) = &mut self.tray {
            tray.change(tip(self.shared, paused), paused);
        }
        link::tell(News::Changed);
    }

    fn show_tray(&mut self, window: &Window) {
        if self.shared.config().preferences.show_tray_icon {
            self.tray = Some(window.tray(tip(self.shared, self.paused), self.paused));
        }
    }

    fn menu(&mut self, window: &Window) {
        let t = self.shared.texts();
        let autostart = startup::is_on();
        let choice = window.menu(&[
            Item::Check(Choice::Enabled, t.tray_enabled, !self.paused),
            Item::Plain(Choice::Ignore, t.tray_ignore),
            Item::Line,
            Item::Plain(Choice::Settings, t.tray_settings),
            Item::Plain(Choice::Reload, t.tray_reload),
            Item::Check(Choice::Autostart, t.tray_autostart, autostart),
            Item::Line,
            Item::Plain(Choice::Quit, t.tray_quit),
        ]);
        match choice {
            None => {}
            Some(Choice::Enabled) => self.set_paused(!self.paused),
            Some(Choice::Ignore) => hook::ignore_next(),
            Some(Choice::Settings) => open_settings(self.shared, None),
            Some(Choice::Reload) => self.reload(window),
            Some(Choice::Autostart) => {
                if !startup::set_on(!autostart) {
                    problem(t.no_task);
                }
            }
            Some(Choice::Quit) => window.close(),
        }
    }
}

fn tip(shared: &Shared, paused: bool) -> &'static str {
    if paused { shared.texts().tray_paused } else { "MouseFlick" }
}
