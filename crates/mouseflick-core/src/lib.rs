//! The core of MouseFlick: everything that does not need an operating system.
//!
//! - [`config`], [`command`]: what the user set up, as plain data;
//! - [`gesture`], [`fit`], [`letters`], [`tolerance`]: names, shapes and how
//!   a drawn stroke is compared with them;
//! - [`engine`], [`press`]: from the events of one press to an action;
//! - [`quick`]: where left clicks need not wait for the release;
//! - [`teach`]: naming, learning and picturing gestures;
//! - [`mice`], [`usage`], [`strokes`], [`window_size`]: the files kept beside the config;
//! - [`strokeit`]: gestures and settings from StrokeIt.
//!
//! There is no unsafe code here and nothing Windows-specific, so all of it
//! is tested without touching a mouse.

#![forbid(unsafe_code)]

pub mod command;
pub mod config;
pub mod direction;
pub mod engine;
pub mod fit;
pub mod geometry;
pub mod gesture;
pub mod glob;
pub mod i18n;
pub mod keys;
pub mod letters;
pub mod mice;
pub mod press;
pub mod quick;
pub mod release;
pub mod store;
pub mod strokeit;
pub mod strokes;
pub mod teach;
pub mod tile;
pub mod tolerance;
pub mod usage;
pub mod window_size;

#[cfg(test)]
mod testing;
