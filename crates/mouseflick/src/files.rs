//! Where the program keeps its files.

use std::path::{Path, PathBuf};

use mouseflick_core::config::FILE_NAME;

/// The folder of the config and everything beside it: `config` next to the
/// executable, so the program can be carried around, or
/// `%APPDATA%\MouseFlick` where that cannot be written.
pub fn dir() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let beside = exe.as_deref().and_then(Path::parent).map(|dir| dir.join("config"));
    let per_user = || PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MouseFlick");
    beside.filter(|dir| dir.join(FILE_NAME).exists() || is_writable(dir)).unwrap_or_else(per_user)
}

fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(".write-test");
    let written = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&probe, "").is_ok();
    let _ = std::fs::remove_file(&probe);
    written
}
