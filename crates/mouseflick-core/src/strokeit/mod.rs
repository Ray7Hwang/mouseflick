//! Compatibility with StrokeIt: its way of recognizing gestures, and reading
//! its files, so that configurations and gestures taught there keep working.

mod code;
mod import;
mod library;

pub use code::{Code, encode};
pub use import::{Import, ImportError, Report, import};
pub use library::{Library, Transform};
