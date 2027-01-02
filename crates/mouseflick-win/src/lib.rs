//! The Windows side of MouseFlick. All unsafe code of the program is here,
//! behind functions that are safe to call.
//!
//! - [`hook`]: sees the mouse, takes the trigger button, and stays installed;
//! - [`quick`]: which left clicks are made when the button goes down;
//! - [`menus`]: keeps what Explorer's right-click menu waits for loaded;
//! - [`desktop`]: windows, monitors and the pointer, asked without messages;
//! - [`run`]: carries out an action's commands;
//! - [`paint`]: the gesture trail and on-screen text;
//! - [`pointer`]: the pointer speed, and which mouse is in use;
//! - [`main_window`], [`tray`], [`link`]: what Windows, the user and the
//!   settings window have to do with the background program;
//! - [`window`], [`record`]: what the settings window needs beyond its toolkit;
//! - [`startup`], [`integrity`]: administrator rights, starting with Windows;
//! - [`journal`], [`signal`], [`process`], [`web`]: small helpers.

#![warn(clippy::undocumented_unsafe_blocks)]

pub mod desktop;
pub mod hook;
pub mod integrity;
pub mod journal;
pub mod link;
pub mod main_window;
pub mod menus;
pub mod paint;
pub mod pointer;
pub mod process;
pub mod quick;
pub mod record;
pub mod run;
pub mod signal;
pub mod startup;
pub mod tray;
pub mod web;
pub mod window;

/// Marks the mouse input this program makes itself (`dwExtraInfo`), so that
/// the hook can tell it from input other programs inject.
pub const OUR_INPUT: usize = 0x4D46_4C4B;
