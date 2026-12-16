//! Writing files so that a crash or power cut never leaves half of one.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::de::DeserializeOwned;

/// Replace the file at `path` with `bytes`: written to a sibling file, put
/// on the disk, and only then renamed over the old one. Whatever happens,
/// `path` holds either the old contents or the new. Creates the folder.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let written = File::create(&tmp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let replaced = written.and_then(|()| replace(&tmp, path));
    if replaced.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    replaced
}

/// Read a file the program keeps for itself, with nothing in it if there is
/// none. One that is damaged is put aside as `….damaged`, so that it is not
/// written over.
pub fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    let mut wait_ms = 10;
    let text = loop {
        match fs::read_to_string(path) {
            // A backup or sync program may have it open.
            Err(e) if is_in_use(&e) && wait_ms <= 640 => {
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                wait_ms *= 2;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return T::default(),
            result => break result,
        }
    };
    match text.map_err(|_| ()).and_then(|text| toml::from_str(&text).map_err(|_| ())) {
        Ok(value) => value,
        Err(()) => {
            let mut aside = path.as_os_str().to_os_string();
            aside.push(".damaged");
            let _ = fs::rename(path, aside);
            T::default()
        }
    }
}

/// Whether somebody else has the file open. Rust has no name for the second,
/// `ERROR_SHARING_VIOLATION`.
fn is_in_use(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32)
}

/// Rename `from` over `to`. An antivirus or indexer may hold either file
/// open for a moment, so a refusal is tried again a few times.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut wait_ms = 10;
    loop {
        match fs::rename(from, to) {
            Err(e) if is_in_use(&e) && wait_ms <= 320 => {
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                wait_ms *= 2;
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("mouseflick-store-{}", std::process::id()));
        let path = dir.join("sub").join("file.toml");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
