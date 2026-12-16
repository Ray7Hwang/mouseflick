//! MouseFlick: draw with the mouse, and the computer does it.
//!
//! One executable, three roles:
//!
//! - started plainly it is the [`guard`], which does nothing but keep the
//!   background program alive;
//! - `--daemon`, started by the guard, is the [background program](daemon):
//!   the mouse hook, recognition, actions, the tray icon;
//! - `--settings` is the settings window, in a process of its own, so that
//!   its memory is gone when it closes.
//!
//! Started again while it runs, the program opens the settings window (or
//! resumes gestures, if they are paused). `--quit` ends the running one and
//! waits until it is gone, for putting a new version in its place.

#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod daemon;
mod files;
mod guard;

use std::time::{Duration, Instant};

use mouseflick_core::i18n::{Language, fill};
use mouseflick_win::link::News;
use mouseflick_win::main_window::{self, Request};
use mouseflick_win::startup::{self, ELEVATED_FLAG, Refusal};
use mouseflick_win::{integrity, link, process};

const DAEMON_FLAG: &str = "--daemon";
const SETTINGS_FLAG: &str = "--settings";
const QUIT_FLAG: &str = "--quit";

/// The name the settings window holds while it is open.
const SETTINGS: &str = "MouseFlick settings";
/// The name `--quit` holds while it waits; the guard starts nothing then.
const QUITTING: &str = "MouseFlick quitting";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has(QUIT_FLAG) {
        std::process::exit(i32::from(!quit()));
    }
    let plain = !has(DAEMON_FLAG) && !has(SETTINGS_FLAG);
    // Already running: it only has to be told, which takes no rights.
    if plain && main_window::request(Request::Open) {
        return;
    }
    if !integrity::is_elevated() {
        return get_rights(&args, plain);
    }
    if has(SETTINGS_FLAG) {
        settings();
    } else if has(DAEMON_FLAG) {
        daemon::run();
    } else {
        guard::run();
    }
}

/// End the running program, all of it, and wait until it is gone. Takes no
/// rights.
fn quit() -> bool {
    let _quitting = process::Claim::take(QUITTING);
    let start = Instant::now();
    let mut asked = false;
    link::tell(News::Quit);
    while process::is_claimed(guard::NAME) || process::is_claimed(SETTINGS) || main_window::is_there() {
        if start.elapsed() > Duration::from_secs(10) {
            return false;
        }
        // It may be starting just now.
        asked = asked || main_window::request(Request::Quit);
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Start again with administrator rights: through the scheduled task, or
/// failing that after asking the user.
fn get_rights(args: &[String], plain: bool) {
    let texts = Language::from_locale(&process::locale()).texts();
    if args.iter().any(|a| a == ELEVATED_FLAG) {
        // This is the copy that should have had them.
        process::message(texts.rights_missing, false);
        return;
    }
    if plain && startup::run_task() {
        return;
    }
    match startup::ask_for_rights(args) {
        Ok(()) => {}
        Err(Refusal::Declined) => {
            process::message(texts.rights_declined, false);
        }
        Err(Refusal::Failed(why)) => {
            process::message(&fill(texts.rights_failed, &[&why]), false);
        }
    }
}

/// The settings window; or the one that is open, brought to the front.
fn settings() {
    let Some(_claim) = process::Claim::take(SETTINGS) else {
        link::tell(News::Show);
        return;
    };
    mouseflick_ui::run(files::dir());
}
