//! What the window is doing, and what happens when something in it is used.
//! How all this looks is worked out in [`crate::view`].

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use mouseflick_core::command::{Anchor, ClickKind, Command, MouseButton, MouseOp, WindowOp};
use mouseflick_core::config::{self, Action, App, Config, GestureDef, IdKind, Identifier, Opened};
use mouseflick_core::engine::{Engine, Outcome, Scope};
use mouseflick_core::geometry::Point;
use mouseflick_core::gesture::{self, ButtonGesture};
use mouseflick_core::i18n::{Language, fill};
use mouseflick_core::mice::{Mice, Speed};
use mouseflick_core::release::{self, Version};
use mouseflick_core::tile::Part;
use mouseflick_core::usage::Usage;
use mouseflick_core::window_size::WindowSize;
use mouseflick_core::{strokeit, strokes, teach};
use mouseflick_win::link::News;
use mouseflick_win::main_window::{self, Request, Running};
use mouseflick_win::record::{self, Pressed};
use mouseflick_win::{desktop, pointer, process, startup, web, window};
use slint::{ComponentHandle, Timer, TimerMode};

use crate::form::{self, Around, Deed, Group, Input};
use crate::gestures::{self, numbered};
use crate::history::History;
use crate::view::Shown;
use crate::words::{Words, words};
use crate::{Form, Pad, Page, SettingsWindow, Side};
use crate::{catalog, describe};

/// Changes are saved this long after the last one.
const SAVE_AFTER: Duration = Duration::from_millis(400);
const TOAST: Duration = Duration::from_secs(5);

/// What drawing on the right of the actions page is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redraw {
    No,
    Replace,
    Add,
}

/// What an entry of the open menu does.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    None,
    Scope(Option<usize>),
    AddProgram,
    Option(usize),
    AddCommand(Command),
    Bind(String),
    Rename,
    Record,
    Redraw,
    AddGesture,
    Unbind,
    Commands,
    Cut,
    Copy,
    Paste,
    Move(isize),
    Toggle,
    Delete,
}

/// The question a dialog asks.
pub enum Question {
    Import { from: String, found: Box<Config>, skipped: usize },
    Restore,
}

pub struct Toast {
    pub text: String,
    pub undo: bool,
    pub shown: bool,
}

/// Keys being recorded for a command of an action.
pub struct Recording {
    pub action: usize,
    pub command: usize,
    pub held: String,
}

/// What became of asking for updates.
pub enum Update {
    Unasked,
    Asking,
    Newest,
    /// Nothing has been published yet.
    Unpublished,
    Found(String),
    Failed(String),
}

pub struct Ui {
    pub window: SettingsWindow,
    pub shown: Shown,

    dir: PathBuf,
    pub config: Config,
    /// The file as it was last read or written.
    on_disk: String,
    /// The file was damaged, and has not been written since.
    damaged: bool,
    unsaved: bool,
    pub history: History,
    pub language: Language,
    pub w: &'static Words,

    pub usage: Usage,
    pub mice: Mice,
    pub speed: Speed,
    pub running: Running,
    pub autostart: bool,
    pub is_remote: bool,

    pub page: Page,
    /// Whose actions are shown: everybody's, or a program's.
    pub scope: Option<usize>,
    pub current: Option<usize>,
    /// Which of the action's gestures is shown.
    pub gesture: usize,
    pub side: Side,
    /// The drawer over the actions is open; [`Ui::side`] says what it shows.
    pub drawer: bool,
    pub query: String,
    /// The search of the command library, and the entry picked there.
    pub command_query: String,
    pub command_pick: usize,
    pub renaming: Option<usize>,
    pub recording: Option<Recording>,
    pub redraw: Redraw,
    pub replay: i32,
    clipboard: Option<Action>,

    pub tile: String,
    pub tile_query: String,
    /// The stroke on the library's pad, and what it reads as.
    pub stroke: Option<(Vec<Point>, Option<String>)>,
    typed_name: Option<String>,

    pub pad: Pad,
    points: Vec<Point>,
    pub pad_note: String,

    /// A text that will not do, where, and why.
    pub wrong: Option<(Form, usize, usize, String)>,
    /// The row a menu of choices was opened for.
    pub asked: Option<(Form, usize, usize)>,
    pub menu: Vec<Act>,
    pub question: Option<Question>,
    pub toast: Toast,
    pub update: Update,

    save_timer: Timer,
    toast_timer: Timer,
    pick_timer: Timer,
}

thread_local! {
    static UI: RefCell<Option<Rc<RefCell<Ui>>>> = const { RefCell::new(None) };
}

/// Do something to the window's state and show the result. Nothing happens
/// if the state is in use: Windows may deliver messages while one is being
/// handled.
pub fn with(f: impl FnOnce(&mut Ui)) {
    let Some(ui) = UI.with_borrow(Clone::clone) else { return };
    if let Ok(mut ui) = ui.try_borrow_mut() {
        f(&mut ui);
        ui.show();
    }
}

/// Do something once the current event is over and the state is free: what
/// runs a message loop of its own, like a file dialog, has to wait for that.
fn afterwards(f: impl FnOnce() + 'static) {
    Timer::single_shot(Duration::ZERO, f);
}

/// Open the window and stay until it is closed.
pub fn run(dir: PathBuf) -> Result<(), slint::PlatformError> {
    let window = SettingsWindow::new()?;
    let ui = Rc::new(RefCell::new(Ui::new(window.clone_strong(), dir)));
    UI.set(Some(ui.clone()));
    crate::view::connect(&window);
    let _ = mouseflick_win::link::listen(|news| {
        if news == News::Quit {
            let _ = slint::quit_event_loop();
            return;
        }
        with(Ui::refresh);
        if news == News::Show {
            window::come_forward();
            with(Ui::take_stroke);
        }
    });
    with(Ui::take_stroke);
    // Changed in Windows' settings while the window is open, the text size
    // applies at once.
    let weak = window.as_weak();
    mouseflick_win::paint::watch_text_size(move |percent| {
        let _ = weak.upgrade_in_event_loop(move |window| {
            window.global::<crate::Theme>().set_scale(crate::view::text_scale(percent));
        });
    });
    let dir = ui.borrow().dir.clone();
    let size = WindowSize::opening(WindowSize::load(&dir), window::room());
    window.set_wanted_width(size.width);
    window.set_wanted_height(size.height);
    window.show()?;
    if size.maximized {
        window.window().set_maximized(true);
    }
    settle(100);
    let result = slint::run_event_loop();
    record::stop();
    remember_size(&window, size, &dir);
    ui.borrow_mut().save();
    UI.set(None);
    result
}

/// Keep the size the window was left at, for next time. Maximized, it keeps
/// the size it had before.
fn remember_size(window: &SettingsWindow, opened: WindowSize, dir: &Path) {
    let w = window.window();
    if w.is_minimized() {
        return;
    }
    let maximized = w.is_maximized();
    let size = if maximized {
        WindowSize { maximized, ..opened }
    } else {
        let logical = w.size().to_logical(w.scale_factor());
        WindowSize { width: logical.width.round(), height: logical.height.round(), maximized }
    };
    if size != opened
        && let Err(e) = size.save(dir)
    {
        mouseflick_win::journal::note(&format!("the window size was not kept: {e}"));
    }
}

/// The window only comes to be once the event loop runs: wait for it.
fn settle(tries: u32) {
    Timer::single_shot(Duration::from_millis(5), move || {
        let mut done = false;
        with(|ui| done = ui.dress());
        if done {
            window::without_raw_input();
            window::come_forward();
        } else if tries > 0 {
            settle(tries - 1);
        }
    });
}

impl Ui {
    fn new(window: SettingsWindow, dir: PathBuf) -> Ui {
        let system = Language::from_locale(&process::locale());
        let path = dir.join(config::FILE_NAME);
        let (config, damaged) = match config::open(&path, system) {
            Opened::Read(config) | Opened::New(config) => (config, false),
            Opened::Damaged(config, _) => (config, true),
        };
        let language = config.preferences.language.unwrap_or(system);
        let w = words(language);
        let current = (!config.actions.is_empty()).then_some(0);
        let mut ui = Ui {
            shown: Shown::new(&window),
            window,
            on_disk: std::fs::read_to_string(&path).unwrap_or_default(),
            usage: Usage::load(&dir),
            mice: Mice::load(&dir),
            dir,
            config,
            damaged,
            unsaved: false,
            history: History::default(),
            language,
            w,
            speed: pointer::speed(),
            running: main_window::state(),
            autostart: false,
            is_remote: desktop::is_remote(),
            page: Page::Overview,
            scope: None,
            current,
            gesture: 0,
            side: Side::Gesture,
            drawer: false,
            query: String::new(),
            command_query: String::new(),
            command_pick: 0,
            renaming: None,
            recording: None,
            redraw: Redraw::No,
            replay: 0,
            clipboard: None,
            tile: "Up".into(),
            tile_query: String::new(),
            stroke: None,
            typed_name: None,
            pad: Pad::None,
            points: Vec::new(),
            pad_note: String::new(),
            wrong: None,
            asked: None,
            menu: Vec::new(),
            question: None,
            toast: Toast { text: String::new(), undo: false, shown: false },
            update: Update::Unasked,
            save_timer: Timer::default(),
            toast_timer: Timer::default(),
            pick_timer: Timer::default(),
        };
        if damaged {
            ui.say(w.damaged, false);
        }
        ui
    }

    /// The title bar in the window's colour.
    pub fn dress(&self) -> bool {
        let theme = self.window.global::<crate::Theme>();
        let back = theme.get_back().to_argb_u8();
        window::dress(mouseflick_core::command::Rgb(back.red, back.green, back.blue), theme.get_dark())
    }

    // Saving and reading.

    fn path(&self) -> PathBuf {
        self.dir.join(config::FILE_NAME)
    }

    /// The config was `before` until just now: make that a step to undo, and
    /// save soon.
    fn changed(&mut self, before: Config, field: Option<String>) {
        if before == self.config {
            return;
        }
        self.history.record(before, field, Instant::now());
        // Its undo would now undo something else.
        self.toast.shown &= !self.toast.undo;
        self.save_soon();
    }

    /// Change the config as one step.
    fn change(&mut self, f: impl FnOnce(&mut Config)) {
        let before = self.config.clone();
        f(&mut self.config);
        self.changed(before, None);
    }

    fn save_soon(&mut self) {
        self.unsaved = true;
        self.read_language();
        self.save_timer.start(TimerMode::SingleShot, SAVE_AFTER, || with(Ui::save));
    }

    fn save(&mut self) {
        if !std::mem::take(&mut self.unsaved) {
            return;
        }
        self.save_timer.stop();
        let path = self.path();
        if std::mem::take(&mut self.damaged) {
            // Whatever is in there, the user may still want it.
            let _ = std::fs::copy(&path, path.with_extension("damaged.toml"));
        }
        match self.config.save(&path) {
            Ok(()) => self.on_disk = std::fs::read_to_string(&path).unwrap_or_default(),
            Err(e) => {
                self.unsaved = true;
                self.say(&fill(self.w.save_failed, &[&e]), false);
            }
        }
    }

    /// Keep the file as it is before replacing everything in it.
    fn back_up(&mut self) -> bool {
        self.save();
        let path = self.path();
        let done = !path.exists() || std::fs::copy(&path, path.with_extension("toml.bak")).is_ok();
        if !done {
            self.say(self.w.failed, false);
        }
        done
    }

    fn read_language(&mut self) {
        let system = || Language::from_locale(&process::locale());
        self.language = self.config.preferences.language.unwrap_or_else(system);
        self.w = words(self.language);
    }

    /// Something changed outside: read it all again.
    fn refresh(&mut self) {
        self.usage = Usage::load(&self.dir);
        self.mice = Mice::load(&self.dir);
        self.speed = pointer::speed();
        self.running = main_window::state();
        self.is_remote = desktop::is_remote();
        if self.unsaved {
            return;
        }
        let Ok(text) = std::fs::read_to_string(self.path()) else { return };
        if text == self.on_disk {
            return;
        }
        self.on_disk = text;
        if let Ok(config) = Config::parse(&self.on_disk)
            && config != self.config
        {
            let before = std::mem::replace(&mut self.config, config);
            self.history.record(before, None, Instant::now());
            self.read_language();
            self.say(self.w.reloaded, false);
        }
    }

    pub fn undo(&mut self) {
        if let Some(config) = self.history.undo(&self.config) {
            self.config = config;
            self.toast.shown = false;
            self.save_soon();
        }
    }

    pub fn redo(&mut self) {
        if let Some(config) = self.history.redo(&self.config) {
            self.config = config;
            self.save_soon();
        }
    }

    /// Show a line at the bottom for a while.
    fn say(&mut self, text: &str, undo: bool) {
        self.toast = Toast { text: text.to_string(), undo, shown: true };
        self.toast_timer.start(TimerMode::SingleShot, TOAST, || with(|ui| ui.toast.shown = false));
    }

    // Pages.

    pub fn go(&mut self, page: Page) {
        self.stop_recording();
        if page != self.page {
            self.clear_pad();
            self.query.clear();
            self.tile_query.clear();
            self.command_query.clear();
            self.close_drawer();
            self.renaming = None;
            self.stop_recording();
        }
        if page == Page::Preferences {
            self.autostart = startup::is_on();
        }
        self.page = page;
        self.rest_focus();
    }

    fn rest_focus(&self) {
        self.window.invoke_rest_focus();
    }

    pub fn toggle_pause(&mut self) {
        let (request, then) = match self.running {
            Running::On => (Request::Pause, Running::Paused),
            _ => (Request::Resume, Running::On),
        };
        if main_window::request(request) {
            self.running = then;
        }
    }

    pub fn set_speed(&mut self, speed: i32) {
        let speed = speed.clamp(1, 20) as Speed;
        if speed != self.speed && !self.is_remote && pointer::set_speed(speed) {
            self.speed = speed;
        }
    }

    /// Show an action on the actions page.
    pub fn open_action(&mut self, scope: Option<usize>, index: usize) {
        self.go(Page::Actions);
        self.scope = scope;
        self.pick(index);
    }

    // The list of actions.

    pub fn actions(&self) -> &[Action] {
        match self.scope {
            None => &self.config.actions,
            Some(i) => self.config.apps.get(i).map_or(&[], |a| &a.actions),
        }
    }

    pub fn action(&self) -> Option<&Action> {
        self.actions().get(self.current?)
    }

    /// The gesture shown on the right.
    pub fn shown_gesture(&self) -> Option<&str> {
        self.action()?.gestures.get(self.gesture).map(String::as_str)
    }

    /// Change the list as one step.
    fn change_list<T>(&mut self, f: impl FnOnce(&mut Vec<Action>) -> T) -> Option<T> {
        let before = self.config.clone();
        let list = match self.scope {
            _ if self.page == Page::Commands => &mut self.config.library,
            None => &mut self.config.actions,
            Some(i) => &mut self.config.apps.get_mut(i)?.actions,
        };
        let result = f(list);
        self.changed(before, None);
        Some(result)
    }

    /// Whose commands the commands form edits: on the library's page one of
    /// the user's own commands, elsewhere the action picked.
    fn edited(&self) -> Option<usize> {
        if self.page == Page::Commands {
            self.command_pick.checked_sub(MINE).filter(|&i| i < self.config.library.len())
        } else {
            self.current
        }
    }

    /// One of the user's own commands is picked on the library's page.
    pub fn edited_mine(&self) -> bool {
        self.page == Page::Commands && self.edited().is_some()
    }

    /// Change one action as one step.
    fn change_action(&mut self, index: usize, f: impl FnOnce(&mut Action)) {
        self.change_list(|list| list.get_mut(index).map(f));
    }

    pub fn pick(&mut self, index: usize) {
        self.stop_recording();
        if self.current != Some(index) || self.side == Side::Program {
            self.side = Side::Gesture;
            self.gesture = 0;
            self.stop_redraw();
            self.replay += 1;
        }
        self.current = Some(index);
        self.rest_focus();
    }

    /// Pick the row above or below.
    pub fn step(&mut self, by: isize) {
        let rows = self.found();
        let at = rows.iter().position(|&i| Some(i) == self.current);
        let to = at.map_or(0, |at| at.saturating_add_signed(by).min(rows.len().saturating_sub(1)));
        if let Some(&index) = rows.get(to) {
            self.pick(index);
        }
    }

    /// The actions that fit the search.
    pub fn found(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let fits = |a: &Action| {
            query.is_empty()
                || a.name.to_lowercase().contains(&query)
                || describe::brief(&a.commands, self.language).to_lowercase().contains(&query)
                || a.gestures.iter().any(|g| gestures::fits(g, &query, self.w))
        };
        self.actions().iter().enumerate().filter(|(_, a)| fits(a)).map(|(i, _)| i).collect()
    }

    pub fn toggle_action(&mut self, index: usize) {
        self.change_action(index, |a| a.enabled = !a.enabled);
    }

    pub fn renamed(&mut self, index: usize, name: &str) {
        if self.renaming.take().is_some() && !name.trim().is_empty() {
            self.change_action(index, |a| a.name = name.trim().to_string());
        }
        self.rest_focus();
    }

    pub fn new_action(&mut self) {
        let name = self.w.new_action;
        self.query.clear();
        self.change_list(|list| {
            let name = numbered(name, |n| list.iter().any(|a| a.name == n));
            let commands = vec![Command::Keys { keys: String::new() }];
            list.push(Action { name, enabled: true, gestures: Vec::new(), commands });
        });
        self.pick(self.actions().len().saturating_sub(1));
        self.command_query.clear();
        self.side = Side::Library;
        self.drawer = true;
    }

    // The drawer.

    /// Change the gesture (`which` 0) or the command (1) of an action.
    pub fn open_drawer(&mut self, index: usize, which: i32) {
        self.pick(index);
        self.stop_redraw();
        self.command_query.clear();
        self.side = if which == 0 { Side::Gesture } else { Side::Library };
        self.drawer = true;
    }

    pub fn close_drawer(&mut self) {
        self.stop_redraw();
        self.drawer = false;
        self.side = Side::Gesture;
        self.rest_focus();
    }

    /// Give the action this gesture, taking it from any other action in the
    /// same list.
    pub fn choose_gesture(&mut self, name: &str) {
        let Some(index) = self.current else { return };
        let gesture = gesture::canonical(name);
        let key = gestures::same_as(&self.config, &gesture);
        let holders: Vec<(usize, String)> = self
            .actions()
            .iter()
            .enumerate()
            .filter(|&(i, a)| {
                i != index && a.gestures.iter().any(|g| gestures::same_as(&self.config, g) == key)
            })
            .map(|(i, a)| (i, a.name.clone()))
            .collect();
        if !holders.is_empty() {
            let config = self.config.clone();
            self.change_list(|list| {
                for (i, _) in &holders {
                    list[*i].gestures.retain(|g| gestures::same_as(&config, g) != key);
                }
            });
        }
        self.stop_redraw();
        self.bind(&gesture);
        if let Some((_, from)) = holders.first() {
            let text = fill(self.w.taken_from, &[&gestures::name(&gesture, self.w), from]);
            self.say(&text, true);
        }
    }

    /// Have the action run this entry of the command library.
    pub fn choose_command(&mut self, id: usize) {
        let Some(index) = self.current else { return };
        let Some((name, commands)) = catalog_entry(&self.config, self.language, id) else { return };
        let mut given = String::new();
        self.change_list(|list| {
            given = numbered(&name, |n| list.iter().enumerate().any(|(i, a)| i != index && a.name == n));
            if let Some(a) = list.get_mut(index) {
                a.commands = commands;
                a.name.clone_from(&given);
            }
        });
        let gesture = self.action().and_then(|a| a.gestures.first().cloned());
        match gesture {
            // A new one: on to its gesture.
            None => {
                self.stop_redraw();
                self.side = Side::Gesture;
            }
            Some(g) => {
                self.say(&fill(self.w.command_set, &[&gestures::name(&g, self.w), &given]), true);
                self.close_drawer();
            }
        }
    }

    // The user's own commands, on the library's page.

    /// A new command of one's own, or a copy of the one picked.
    pub fn new_command(&mut self, copy: bool) {
        let picked = catalog_entry(&self.config, self.language, self.command_pick).filter(|_| copy);
        let (name, commands) = picked
            .unwrap_or_else(|| (self.w.new_command.to_string(), vec![Command::Keys { keys: String::new() }]));
        let library = &self.config.library;
        let name = numbered(&name, |n| library.iter().any(|a| a.name == n));
        let action = Action { name, enabled: true, gestures: Vec::new(), commands };
        self.stop_recording();
        self.command_query.clear();
        let index = self.config.library.len();
        self.change_list(|list| list.push(action));
        self.command_pick = MINE + index;
        self.renaming = Some(index);
    }

    pub fn rename_command(&mut self, name: &str) {
        self.renaming = None;
        let Some(index) = self.edited() else { return };
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        self.change_action(index, |a| a.name = name.to_string());
    }

    pub fn delete_command(&mut self) {
        let Some(index) = self.edited() else { return };
        self.stop_recording();
        let text = fill(self.w.deleted, &[&self.config.library[index].name]);
        self.change_list(|list| list.remove(index));
        self.command_pick = 0;
        self.say(&text, true);
    }

    /// Edit the commands step by step, in the drawer.
    pub fn custom_commands(&mut self) {
        self.stop_redraw();
        self.side = Side::Commands;
        self.drawer = true;
    }

    /// Back from a form in the drawer.
    pub fn stop_editing(&mut self) {
        self.stop_recording();
        if self.side == Side::Commands {
            self.side = Side::Library;
        } else {
            self.close_drawer();
        }
    }

    fn copy(&mut self) {
        if let Some(action) = self.action().cloned() {
            self.say(&fill(self.w.copied, &[&action.name]), false);
            self.clipboard = Some(action);
        }
    }

    fn paste(&mut self) {
        let Some(mut action) = self.clipboard.clone() else { return };
        let at = self.current.map_or(self.actions().len(), |c| c + 1);
        self.change_list(|list| {
            action.name = numbered(&action.name, |n| list.iter().any(|a| a.name == n));
            list.insert(at.min(list.len()), action);
        });
        self.pick(at);
    }

    fn delete(&mut self) {
        let (Some(index), Some(action)) = (self.current, self.action()) else { return };
        let text = fill(self.w.deleted, &[&action.name]);
        self.change_list(|list| list.remove(index));
        let left = self.actions().len();
        self.current = None;
        if left > 0 {
            self.pick(index.min(left - 1));
        }
        self.say(&text, true);
    }

    fn move_by(&mut self, by: isize) {
        let Some(index) = self.current else { return };
        let Some(to) = index.checked_add_signed(by).filter(|&to| to < self.actions().len()) else { return };
        self.change_list(|list| {
            let action = list.remove(index);
            list.insert(to, action);
        });
        self.current = Some(to);
    }

    pub fn set_part(&mut self, index: usize, part: usize) {
        let Some(&new) = Part::ALL.get(part) else { return };
        self.change_action(index, |a| {
            if let [Command::Window { op: WindowOp::Tile { part } }] = a.commands.as_mut_slice() {
                *part = new;
            }
        });
    }

    // Recording keys.

    /// Record the keys of an action that only presses keys. Doing so again
    /// stops it.
    pub fn record(&mut self, index: usize) {
        if self.recording.is_some() {
            return self.stop_recording();
        }
        // The keys show in the row: out of the way.
        self.drawer = false;
        self.side = Side::Gesture;
        if self.current != Some(index) {
            self.pick(index);
        }
        self.start_recording(index, 0);
    }

    fn start_recording(&mut self, action: usize, command: usize) {
        self.rest_focus();
        let started = record::start(|pressed| with(|ui| ui.keys_pressed(pressed)));
        self.recording = started.then(|| Recording { action, command, held: String::new() });
    }

    pub fn stop_recording(&mut self) {
        if self.recording.take().is_some() {
            record::stop();
        }
    }

    fn keys_pressed(&mut self, pressed: Pressed) {
        match pressed {
            Pressed::Held(held) => {
                if let Some(recording) = &mut self.recording {
                    recording.held = held;
                }
            }
            Pressed::Cancelled => self.recording = None,
            Pressed::Chord(chord) => {
                let Some(Recording { action, command, .. }) = self.recording.take() else { return };
                self.change_action(action, |a| {
                    let new = Command::Keys { keys: chord };
                    match a.commands.get_mut(command) {
                        Some(old @ Command::Keys { .. }) => *old = new,
                        // Asked for from the menu: from now on it presses keys.
                        _ => a.commands = vec![new],
                    }
                });
            }
        }
    }

    // Gestures of an action.

    fn start_redraw(&mut self, redraw: Redraw) {
        self.side = Side::Gesture;
        self.drawer = true;
        self.clear_pad();
        self.redraw = redraw;
    }

    fn stop_redraw(&mut self) {
        if self.redraw != Redraw::No {
            self.redraw = Redraw::No;
            self.clear_pad();
        }
    }

    /// The button: draw another gesture, or leave that.
    pub fn toggle_redraw(&mut self) {
        if self.redraw == Redraw::No {
            self.start_redraw(Redraw::Replace);
        } else {
            self.stop_redraw();
        }
    }

    /// Give the action a gesture.
    fn bind(&mut self, gesture: &str) {
        let Some(index) = self.current else { return };
        let gesture = gesture::canonical(gesture);
        let (at, add) = (self.gesture, self.redraw == Redraw::Add);
        self.change_action(index, |a| {
            if a.has_gesture(&gesture) {
            } else if add || at >= a.gestures.len() {
                a.gestures.push(gesture.clone());
            } else {
                a.gestures[at].clone_from(&gesture);
            }
        });
        self.gesture = self.action().and_then(|a| a.gestures.iter().position(|g| *g == gesture)).unwrap_or(0);
        self.stop_redraw();
        self.replay += 1;
        self.drawer = false;
        self.say(&fill(self.w.rebound, &[&gestures::name(&gesture, self.w)]), true);
    }

    // Drawing.

    fn clear_pad(&mut self) {
        self.pad = Pad::None;
        self.points.clear();
        self.pad_note.clear();
        self.stroke = None;
        self.show_stroke();
    }

    fn show_stroke(&self) {
        self.window.global::<crate::App>().set_stroke(gestures::commands(&self.points).into());
    }

    pub fn pen_down(&mut self, pad: Pad, x: f32, y: f32) {
        self.clear_pad();
        self.pad = pad;
        self.points.push(Point::new(x.into(), y.into()));
    }

    /// Called for every movement; shows nothing but the line.
    pub fn pen_move(x: f32, y: f32) {
        let Some(ui) = UI.with_borrow(Clone::clone) else { return };
        let Ok(mut ui) = ui.try_borrow_mut() else { return };
        let at = Point::new(x.into(), y.into());
        if ui.pad != Pad::None
            && ui.points.last() != Some(&at)
            && ui.stroke.is_none()
            && !ui.points.is_empty()
        {
            ui.points.push(at);
            ui.show_stroke();
        }
    }

    pub fn pen_up(&mut self) {
        // As the mouse hook would have seen it: in physical pixels.
        let scale = f64::from(self.window.window().scale_factor());
        let points: Vec<Point> = self.points.iter().map(|p| Point::new(p.x * scale, p.y * scale)).collect();
        match self.pad {
            Pad::None => {}
            Pad::TryIt => {
                let w = self.w;
                self.pad_note = match Engine::new(&self.config).evaluate(&points, &Scope::global()) {
                    Outcome::Matched(f) => fill(w.try_match, &[&gestures::name(&f.gesture, w), &f.action]),
                    Outcome::Unrecognized(reading) => fill(w.try_none, &[&gestures::name(&reading, w)]),
                    Outcome::Click => w.try_click.into(),
                };
            }
            Pad::Redraw => match teach::identify(&self.config, &points) {
                Some(gesture) => self.bind(&gesture),
                None => {
                    self.clear_pad();
                    self.pad_note = self.w.too_short.into();
                }
            },
            Pad::Learn => self.read_stroke(points),
        }
    }

    fn read_stroke(&mut self, points: Vec<Point>) {
        let reading = teach::identify(&self.config, &points);
        if reading.is_none() {
            self.clear_pad();
            self.pad_note = self.w.too_short.into();
            return;
        }
        self.stroke = Some((points, reading));
    }

    /// A stroke the background program wants taught.
    fn take_stroke(&mut self) {
        let path = self.dir.join(crate::STROKE_FILE);
        let Ok(line) = std::fs::read_to_string(&path) else { return };
        let _ = std::fs::remove_file(&path);
        let Some(entry) = strokes::parse(&line).filter(|e| e.points.len() > 1) else { return };
        self.go(Page::Library);
        self.clear_pad();
        // On the pad it is as large as fits.
        let (width, height) = (300.0, 170.0);
        let size = height - 40.0;
        self.points = teach::fit_unit(&entry.points)
            .iter()
            .map(|p| Point::new((width - size) / 2.0 + p.x * size, 20.0 + p.y * size))
            .collect();
        self.pad = Pad::Learn;
        self.show_stroke();
        self.read_stroke(entry.points);
        if let Some((_, Some(reading))) = &self.stroke {
            self.tile.clone_from(reading);
        }
    }

    // The library.

    pub fn pick_tile(&mut self, name: &str) {
        self.commit_name();
        self.tile = name.to_string();
        self.rest_focus();
    }

    pub fn new_gesture(&mut self) {
        let name = gestures::free_name(&self.config, self.w.l_new);
        self.tile_query.clear();
        self.change(|c| c.gestures.push(GestureDef::new(name.clone())));
        self.tile = name;
    }

    /// Whether the gesture shown can be taught the stroke on the pad.
    pub fn can_learn(&self) -> bool {
        self.stroke.is_some()
            && ButtonGesture::parse(&self.tile).is_none()
            && !gestures::is_lines(&self.config, &self.tile)
    }

    pub fn learn(&mut self) {
        let Some((points, _)) = self.stroke.take().filter(|_| !self.tile.is_empty()) else { return };
        let before = self.config.clone();
        let name = teach::learn(&mut self.config, &self.tile, &points);
        self.changed(before, None);
        self.say(&fill(self.w.l_learned, &[&gestures::name(&name, self.w)]), true);
        self.tile = name;
        self.clear_pad();
    }

    pub fn remove_sample(&mut self, index: usize) {
        let name = self.tile.clone();
        self.change(|c| {
            if let Some(entry) = c.gesture_mut(&name)
                && index < entry.samples.len()
            {
                entry.samples.remove(index);
            }
        });
    }

    /// Give the gesture the name that was typed, everywhere it is used.
    fn commit_name(&mut self) {
        let Some(name) = self.typed_name.take() else { return };
        let (old, new) = (self.tile.clone(), name.split_whitespace().collect::<Vec<_>>().join(" "));
        if new.is_empty() || new == old {
            return;
        }
        let is_respelling = gesture::key(&new) == gesture::key(&old);
        if !is_respelling && self.config.gesture(&new).is_some() {
            return self.say(self.w.l_taken, false);
        }
        self.change(|c| {
            let key = gesture::key(&old);
            let rename = |n: &mut String| {
                if gesture::key(n) == key {
                    n.clone_from(&new);
                }
            };
            for g in &mut c.gestures {
                rename(&mut g.name);
                g.alias.iter_mut().for_each(rename);
            }
            let in_apps = c.apps.iter_mut().flat_map(|a| &mut a.actions);
            c.actions.iter_mut().chain(in_apps).flat_map(|a| &mut a.gestures).for_each(rename);
        });
        self.tile = new;
    }

    // Programs.

    fn set_scope(&mut self, scope: Option<usize>) {
        self.stop_recording();
        self.scope = scope;
        self.current = None;
        self.side = Side::Gesture;
        self.query.clear();
        if !self.actions().is_empty() {
            self.pick(0);
        } else if scope.is_some() {
            self.side = Side::Program;
            self.drawer = true;
        }
    }

    fn add_program(&mut self) {
        let name = self.w.new_program;
        self.change(|c| {
            let name = numbered(name, |n| c.apps.iter().any(|a| a.name == n));
            c.apps.push(App::new(name, Vec::new()));
        });
        self.set_scope(Some(self.config.apps.len() - 1));
    }

    pub fn toggle_program(&mut self) {
        if self.drawer && self.side == Side::Program {
            return self.close_drawer();
        }
        self.stop_redraw();
        self.side = Side::Program;
        self.drawer = true;
    }

    /// Give the user a moment to point at a window, then take its program.
    fn pick_window(&mut self) {
        let mut left = 3;
        self.say(&fill(self.w.picking, &[&left.to_string()]), false);
        self.pick_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            left -= 1;
            with(|ui| {
                if left > 0 {
                    return ui.say(&fill(ui.w.picking, &[&left.to_string()]), false);
                }
                ui.pick_timer.stop();
                let found = desktop::pointer().map(|(x, y)| desktop::window_info(desktop::window_at(x, y)));
                let exe = found.unwrap_or_default().exe;
                let own = std::env::current_exe().is_ok_and(|own| own.ends_with(&exe));
                ui.picked(if own { "" } else { &exe });
            });
        });
    }

    fn picked(&mut self, exe: &str) {
        let Some(scope) = self.scope else { return };
        if exe.is_empty() {
            return self.say(self.w.picked_none, false);
        }
        let placeholder = self.w.new_program;
        self.change(|c| {
            let Some(app) = c.apps.get_mut(scope) else { return };
            if !app.matchers.iter().any(|m| m.kind == IdKind::Exe && m.value.eq_ignore_ascii_case(exe)) {
                app.matchers.retain(|m| !m.value.trim().is_empty());
                app.matchers.push(Identifier::exe(exe));
            }
            if app.name.trim().is_empty() || app.name.starts_with(placeholder) {
                let mut name = exe.trim_end_matches(".exe").chars();
                app.name = name.next().map(|c| c.to_uppercase().chain(name).collect()).unwrap_or_default();
            }
        });
        self.say(&fill(self.w.picked, &[exe]), false);
        window::come_forward();
    }

    // Forms.

    /// A form over the values it edits.
    fn form(&mut self, form: Form) -> Vec<Group<'_>> {
        let w = self.w;
        match form {
            Form::Commands => {
                let edited = self.edited();
                let list = match self.scope {
                    _ if self.page == Page::Commands => Some(&mut self.config.library),
                    None => Some(&mut self.config.actions),
                    Some(i) => self.config.apps.get_mut(i).map(|a| &mut a.actions),
                };
                let action = list.zip(edited).and_then(|(list, i)| list.get_mut(i));
                action.map_or(Vec::new(), |a| form::commands(&mut a.commands, w))
            }
            Form::Program => {
                let is_first = self.scope == Some(0);
                let app = self.scope.and_then(|i| self.config.apps.get_mut(i));
                app.map_or(Vec::new(), |a| form::program(a, is_first, w))
            }
            Form::Gesture => form::library_entry(&mut self.config, &self.tile, w),
            Form::Preferences => form::preferences(
                &mut self.config,
                &Around { mice: &self.mice, autostart: self.autostart },
                w,
            ),
        }
    }

    /// A form as rows to show.
    pub fn rows(&mut self, which: Form) -> Vec<(form::Head, Vec<form::Row>)> {
        let mut rows: Vec<_> = self
            .form(which)
            .iter()
            .map(|g| {
                (
                    (g.title.clone(), g.movable, g.removable),
                    g.lines.iter().map(form::Line::row).collect::<Vec<_>>(),
                )
            })
            .collect();
        if let Some((form, group, row, why)) = &self.wrong
            && *form == which
            && let Some(row) = rows.get_mut(*group).and_then(|(_, rows)| rows.get_mut(*row))
        {
            row.error.clone_from(why);
        }
        if let Some(recording) = &self.recording
            && which == Form::Commands
            && let Some((_, rows)) = rows.get_mut(recording.command)
        {
            for row in rows.iter_mut().filter(|r| r.control == crate::Control::Keys) {
                (row.on, row.value) = (true, recording.held.clone());
            }
        }
        rows
    }

    /// Something was done to a row of a form.
    pub fn apply(&mut self, which: Form, group: usize, row: usize, input: Input) {
        let before = self.config.clone();
        let lines = self.form(which).into_iter().nth(group).map(|g| g.lines);
        let Some(line) = lines.and_then(|lines| lines.into_iter().nth(row)) else { return };
        let result = line.apply(input);
        self.wrong = None;
        match result {
            Ok(None) => {
                let field = matches!(input, Input::Text(_)).then(|| {
                    format!("{which:?} {group} {row} {:?} {:?} {}", self.scope, self.current, self.tile)
                });
                self.changed(before, field);
            }
            Ok(Some(deed)) => self.carry_out(deed, input),
            Err(why) => self.wrong = Some((which, group, row, why)),
        }
    }

    /// The user is done with a text field.
    pub fn left(&mut self, which: Form, group: usize) {
        self.wrong = None;
        self.commit_name();
        match which {
            Form::Commands => {
                let Some(index) = self.edited() else { return };
                self.change_action(index, |a| {
                    if let Some(Command::Keys { keys }) = a.commands.get_mut(group) {
                        *keys = describe::tidy_keys(keys);
                    }
                });
            }
            Form::Program => {
                let (Some(i), name) = (self.scope, self.w.new_program) else { return };
                self.change(|c| {
                    let Some(app) = c.apps.get_mut(i) else { return };
                    let trimmed = app.name.trim();
                    app.name = if trimmed.is_empty() { name.to_string() } else { trimmed.to_string() };
                });
            }
            _ => {}
        }
    }

    /// Move a step up or down, or remove it (`by` 0); the same for rules.
    pub fn move_group(&mut self, which: Form, group: usize, by: isize) {
        fn shift<T>(list: &mut Vec<T>, i: usize, by: isize) {
            match i.checked_add_signed(by) {
                _ if i >= list.len() => {}
                _ if by == 0 => drop(list.remove(i)),
                Some(to) if to < list.len() => list.swap(i, to),
                _ => {}
            }
        }
        self.wrong = None;
        self.stop_recording();
        match (which, self.edited(), self.scope) {
            (Form::Commands, Some(index), _) => {
                self.change_action(index, |a| shift(&mut a.commands, group, by))
            }
            // The first group is about the program itself.
            (Form::Program, _, Some(i)) if group > 0 => {
                self.change(|c| {
                    c.apps.get_mut(i).into_iter().for_each(|a| shift(&mut a.matchers, group - 1, by))
                });
            }
            _ => {}
        }
    }

    fn carry_out(&mut self, deed: Deed, input: Input) {
        match (deed, input) {
            (Deed::Autostart, Input::Switch(on)) => {
                if startup::set_on(on) {
                    self.autostart = on;
                } else {
                    self.say(self.w.failed, false);
                }
            }
            (Deed::Keys(command), _) => {
                let was = self.recording.as_ref().map(|r| r.command);
                self.stop_recording();
                if let Some(index) = self.edited().filter(|_| was != Some(command)) {
                    self.start_recording(index, command);
                }
            }
            (Deed::Kind(command), Input::Pick(kind)) => {
                let kinds = describe::kinds(self.w).into_iter().flat_map(|(_, kinds)| kinds);
                let (Some((_, new)), Some(index)) = (kinds.into_iter().nth(kind), self.edited()) else {
                    return;
                };
                self.change_action(index, |a| {
                    if let Some(old) = a.commands.get_mut(command) {
                        *old = describe::turned_into(old, new);
                    }
                });
            }
            (Deed::MouseOp(command), Input::Pick(which)) => {
                let Some(index) = self.edited() else { return };
                let op = match which {
                    0 => MouseOp::Click { button: MouseButton::Left, click: ClickKind::Single },
                    _ => MouseOp::Move { to: Anchor::GestureStart, x: 0, y: 0 },
                };
                self.change_action(index, |a| {
                    if let Some(Command::Mouse { op: old }) = a.commands.get_mut(command)
                        && std::mem::discriminant(old) != std::mem::discriminant(&op)
                    {
                        *old = op;
                    }
                });
            }
            (Deed::PickWindow, _) => self.pick_window(),
            (Deed::AddRule, Input::Pick(kind)) => {
                let Some(i) = self.scope else { return };
                let kind = [IdKind::Exe, IdKind::Class, IdKind::Title][kind.min(2)];
                let rule = Identifier { kind, value: String::new(), pattern: false };
                self.change(|c| c.apps.get_mut(i).into_iter().for_each(|a| a.matchers.push(rule.clone())));
            }
            (Deed::File(command), _) => {
                let Some(index) = self.edited() else { return };
                afterwards(move || {
                    if let Some(path) = window::ask_open(&[]) {
                        with(|ui| ui.file_chosen(index, command, &path));
                    }
                });
            }
            (Deed::GestureName, Input::Text(name)) => self.typed_name = Some(name.to_string()),
            (Deed::GestureDelete, _) => {
                let (name, key) = (self.tile.clone(), gesture::key(&self.tile));
                self.typed_name = None;
                self.change(|c| c.gestures.retain(|g| gesture::key(&g.name) != key));
                self.say(&fill(self.w.deleted, &[&name]), true);
            }
            (Deed::ProgramUp, _) => {
                if let Some(i) = self.scope.filter(|&i| i > 0) {
                    self.change(|c| c.apps.swap(i, i - 1));
                    self.scope = Some(i - 1);
                }
            }
            (Deed::ProgramDelete, _) => {
                let Some(app) = self.scope.and_then(|i| self.config.apps.get(i)) else { return };
                let (i, text) = (self.scope.unwrap_or(0), fill(self.w.deleted, &[&app.name]));
                self.change(|c| drop(c.apps.remove(i)));
                self.set_scope(None);
                self.say(&text, true);
            }
            (Deed::Import, _) => afterwards(|| {
                let kinds = [("StrokeIt, MouseFlick", "*.sxp;*.cfg;*.bin;*.toml")];
                if let Some(path) = window::ask_open(&kinds) {
                    with(|ui| ui.import(&path));
                }
            }),
            (Deed::Export, _) => {
                self.save();
                afterwards(|| {
                    if let Some(path) =
                        window::ask_save("mouseflick.toml", "toml", &[("MouseFlick", "*.toml")])
                    {
                        with(|ui| ui.export(&path));
                    }
                });
            }
            (Deed::OpenFolder, _) => {
                window::open(&self.dir.to_string_lossy());
            }
            (Deed::Restore, _) => self.question = Some(Question::Restore),
            _ => {}
        }
    }

    fn file_chosen(&mut self, action: usize, command: usize, path: &Path) {
        let path = path.to_string_lossy().into_owned();
        self.change_action(action, |a| match a.commands.get_mut(command) {
            Some(Command::Run { target, .. }) => *target = path,
            Some(Command::Sound { file }) => *file = path,
            _ => {}
        });
    }

    // Import, export, starting over.

    fn import(&mut self, path: &Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let is_own = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml"));
        let found = if is_own {
            Config::load(path).map(|config| (config, 0))
        } else {
            std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| {
                let import =
                    strokeit::import(&name, &bytes, process::decode_ansi).map_err(|e| e.to_string())?;
                Ok((import.config, import.report.skipped.len()))
            })
        };
        match found {
            Ok((config, skipped)) => {
                self.question = Some(Question::Import { from: name, found: Box::new(config), skipped });
            }
            Err(e) => self.say(&fill(self.w.import_failed, &[&e]), false),
        }
    }

    fn export(&mut self, path: &Path) {
        let written =
            self.config.to_toml().and_then(|text| std::fs::write(path, text).map_err(|e| e.to_string()));
        match written {
            Ok(()) => self.say(&fill(self.w.exported, &[&path.to_string_lossy()]), false),
            Err(e) => self.say(&fill(self.w.save_failed, &[&e]), false),
        }
    }

    /// The dialog was answered with one of its buttons.
    pub fn answer(&mut self, button: usize) {
        self.rest_focus();
        match (self.question.take(), button) {
            (Some(Question::Import { found, .. }), 0) => {
                self.change(|c| merge(c, *found));
                self.say(self.w.imported, true);
            }
            (Some(Question::Import { found, .. }), 1) => {
                if self.back_up() {
                    self.change(|c| {
                        *c = Config { preferences: c.preferences.clone(), mice: c.mice.clone(), ..*found }
                    });
                    self.say(self.w.imported, true);
                }
            }
            (Some(Question::Restore), 0) => {
                if self.back_up() {
                    let language = self.language;
                    self.change(|c| *c = Config::starter(language));
                    self.say(self.w.restored, true);
                }
            }
            _ => return,
        }
        self.scope = None;
        self.current = (!self.config.actions.is_empty()).then_some(0);
        self.side = Side::Gesture;
    }

    // Menus.

    pub fn menu_chosen(&mut self, index: usize) {
        let act = self.menu.get(index).cloned().unwrap_or(Act::None);
        self.close_menu();
        match act {
            Act::None => {}
            Act::Scope(scope) => self.set_scope(scope),
            Act::AddProgram => self.add_program(),
            Act::Option(i) => {
                if let Some((form, group, row)) = self.asked {
                    self.apply(form, group, row, Input::Pick(i));
                }
            }
            Act::AddCommand(command) => {
                if let Some(index) = self.edited() {
                    self.change_action(index, |a| a.commands.push(command));
                }
            }
            Act::Bind(gesture) => self.bind(&gesture),
            Act::Rename => self.renaming = self.current,
            Act::Record => self.start_recording(self.current.unwrap_or(0), 0),
            Act::Redraw => self.start_redraw(Redraw::Replace),
            Act::AddGesture => self.start_redraw(Redraw::Add),
            Act::Unbind => {
                let (Some(index), at) = (self.current, self.gesture) else { return };
                self.change_action(index, |a| {
                    if at < a.gestures.len() {
                        a.gestures.remove(at);
                    }
                });
                self.gesture = 0;
            }
            Act::Commands => {
                self.stop_redraw();
                self.side = Side::Commands;
                self.drawer = true;
            }
            Act::Cut => {
                self.copy();
                self.delete();
            }
            Act::Copy => self.copy(),
            Act::Paste => self.paste(),
            Act::Move(by) => self.move_by(by),
            Act::Toggle => self.toggle_action(self.current.unwrap_or(0)),
            Act::Delete => self.delete(),
        }
    }

    pub fn close_menu(&mut self) {
        self.menu.clear();
        self.rest_focus();
    }

    pub fn has_clipboard(&self) -> bool {
        self.clipboard.is_some()
    }

    /// A key no field took. Returns whether it meant something.
    pub fn shortcut(&mut self, key: &str, control: bool, shift: bool, alt: bool) -> bool {
        use slint::platform::Key;
        let is = |k: Key| key == slint::SharedString::from(k).as_str();
        let letter = key.to_lowercase();
        if control && !alt {
            match letter.as_str() {
                "z" if shift => self.redo(),
                "z" => self.undo(),
                "y" => self.redo(),
                "1" => self.go(Page::Overview),
                "2" => self.go(Page::Actions),
                "3" => self.go(Page::Library),
                "4" => self.go(Page::Commands),
                "5" => self.go(Page::Preferences),
                "n" if self.page == Page::Actions => self.new_action(),
                "n" if self.page == Page::Library => self.new_gesture(),
                "c" if self.page == Page::Actions => self.copy(),
                "v" if self.page == Page::Actions => self.paste(),
                "x" if self.page == Page::Actions && self.current.is_some() => {
                    self.copy();
                    self.delete();
                }
                _ => return false,
            }
            return true;
        }
        if self.page != Page::Actions {
            return false;
        }
        match () {
            () if is(Key::UpArrow) && alt => self.move_by(-1),
            () if is(Key::DownArrow) && alt => self.move_by(1),
            () if is(Key::UpArrow) => self.step(-1),
            () if is(Key::DownArrow) => self.step(1),
            () if is(Key::F2) => self.renaming = self.current,
            () if is(Key::Delete) => self.delete(),
            () if is(Key::Escape) && self.redraw != Redraw::No => self.stop_redraw(),
            () if is(Key::Escape) => self.close_drawer(),
            () if key == " " && self.current.is_some() => self.toggle_action(self.current.unwrap_or(0)),
            () => return false,
        }
        true
    }

    // About.

    pub fn check_updates(&mut self) {
        self.update = Update::Asking;
        std::thread::spawn(|| {
            let answer = web::latest_version();
            let _ = slint::invoke_from_event_loop(move || {
                with(|ui| {
                    let own = Version::parse(env!("CARGO_PKG_VERSION"));
                    ui.update = match answer {
                        Ok(Some(version)) if Version::parse(&version) > own => Update::Found(version),
                        Ok(Some(_)) => Update::Newest,
                        Ok(None) => Update::Unpublished,
                        Err(e) => Update::Failed(e),
                    };
                });
            });
        });
    }

    pub fn open_release_page(&self) {
        window::open(release::PAGE);
    }
}

/// Take over what was imported; what has the same name is replaced.
/// Where the user's own commands start among the ids: those kept in the
/// library, then from [`USED`] those only some action has.
pub const MINE: usize = 1000;
pub const USED: usize = 2000;

/// An entry of the command library by its id: the built-in ones first,
/// then from [`MINE`] the user's own, then from [`USED`] the actions'.
pub fn catalog_entry(config: &Config, language: Language, id: usize) -> Option<(String, Vec<Command>)> {
    if id >= USED {
        return used_commands(config).into_iter().nth(id - USED);
    }
    match id.checked_sub(MINE) {
        None => catalog::all().into_iter().nth(id).map(|e| (e.name(language).to_string(), e.commands)),
        Some(i) => config.library.get(i).map(|a| (a.name.clone(), a.commands.clone())),
    }
}

/// The commands of actions that are in neither library, once each.
pub fn used_commands(config: &Config) -> Vec<(String, Vec<Command>)> {
    let mut built_in: Vec<Vec<Command>> = catalog::all().into_iter().map(|e| e.commands).collect();
    built_in.extend(config.library.iter().map(|a| a.commands.clone()));
    let blank = |c: &Command| matches!(c, Command::Keys { keys } if keys.trim().is_empty());
    let mut out: Vec<(String, Vec<Command>)> = Vec::new();
    for a in config.actions.iter().chain(config.apps.iter().flat_map(|p| &p.actions)) {
        if a.commands.iter().all(blank)
            || built_in.contains(&a.commands)
            || out.iter().any(|(_, c)| *c == a.commands)
        {
            continue;
        }
        out.push((a.name.clone(), a.commands.clone()));
    }
    out
}

fn merge(config: &mut Config, other: Config) {
    fn take<T>(mine: &mut Vec<T>, theirs: Vec<T>, name: fn(&T) -> String) {
        for new in theirs {
            match mine.iter_mut().find(|m| name(m) == name(&new)) {
                Some(old) => *old = new,
                None => mine.push(new),
            }
        }
    }
    take(&mut config.actions, other.actions, |a| a.name.clone());
    take(&mut config.apps, other.apps, |a| a.name.clone());
    take(&mut config.gestures, other.gestures, |g| gesture::key(&g.name));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merging_replaces_by_name() {
        let action = |name: &str, gesture: &str| Action::new(name, gesture, Vec::new());
        let mut mine =
            Config { actions: vec![action("Copy", "Up"), action("Paste", "Down")], ..Config::default() };
        let theirs = Config { actions: vec![action("Copy", "C"), action("Save", "S")], ..Config::default() };
        merge(&mut mine, theirs);
        let names: Vec<(&str, &str)> =
            mine.actions.iter().map(|a| (a.name.as_str(), a.gestures[0].as_str())).collect();
        assert_eq!(names, [("Copy", "C"), ("Paste", "Down"), ("Save", "S")]);
    }
}
