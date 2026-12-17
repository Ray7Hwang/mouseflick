//! The settings window.
//!
//! A process of its own, gone when the window is closed. It is the only one
//! to write the config; the background program notices and follows. What
//! that one writes (the usage count, the mice) is read here when a message
//! says it has changed. Nothing is ever looked at on a timer.
//!
//! - `ui/*.slint`: how it looks;
//! - [`app`]: what the window is doing, and what its controls do;
//! - [`view`]: from there to what is on screen, and back;
//! - [`form`]: the rows of settings, each bound to the value it edits;
//! - [`gestures`], [`describe`], [`words`]: saying things, in three
//!   languages.

#![deny(unsafe_code)]

mod app;
mod catalog;
mod describe;
mod form;
mod gestures;
mod history;
mod lists;
mod view;
mod words;

#[allow(unsafe_code, clippy::all)]
mod generated {
    slint::include_modules!();
}
use generated::*;

use std::path::{Path, PathBuf};

use mouseflick_core::geometry::Point;
use mouseflick_core::strokes;

/// Where a stroke waits for the settings window, in the config's folder.
const STROKE_FILE: &str = "stroke.tmp";

/// Leave a stroke for the settings window to learn.
pub fn hand_over_stroke(dir: &Path, points: &[Point]) -> std::io::Result<()> {
    std::fs::write(dir.join(STROKE_FILE), strokes::format("-", "", "-", points))
}

/// Show the window until the user closes it. `dir`: the config's folder.
pub fn run(dir: PathBuf) {
    if let Err(e) = app::run(dir) {
        mouseflick_win::process::message(&format!("MouseFlick: {e}"), false);
    }
}
