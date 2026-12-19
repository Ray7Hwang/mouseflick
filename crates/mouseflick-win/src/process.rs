//! Processes, files and other odds and ends of the system.

use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, WAIT_OBJECT_0,
};
use windows::Win32::Globalization::{
    CP_ACP, GetUserDefaultUILanguage, LCIDToLocaleName, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar,
};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GetProcessHeap, HEAP_FLAGS, HeapCompact};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateMutexW, GetCurrentProcess, GetCurrentThread, OpenMutexW,
    SYNCHRONIZATION_SYNCHRONIZE, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::Ime::ImmDisableIME;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, IDYES, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_USERICON, MB_YESNO, MESSAGEBOX_STYLE,
    MSGBOXPARAMSW, MessageBoxIndirectW, SM_SHUTTINGDOWN,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::signal::{Signal, millis};

/// A name only one process of the session holds at a time.
pub struct Claim(HANDLE);

impl Claim {
    /// `None` if another process holds it.
    pub fn take(name: &str) -> Option<Claim> {
        // SAFETY: creates a named mutex, or opens the one there is, which the
        // last error tells apart. The handle is closed on drop.
        unsafe {
            let handle = CreateMutexW(None, false, &HSTRING::from(name)).ok()?;
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let claim = Claim(handle);
            (!taken).then_some(claim)
        }
    }
}

/// Whether a process of the session holds this name.
pub fn is_claimed(name: &str) -> bool {
    // SAFETY: opens a mutex if there is one, and closes it again.
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(name)) } {
        Ok(handle) => {
            drop(Claim(handle));
            true
        }
        // It is there, but not for us to open.
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: our own handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Whether the original StrokeIt is running: it holds a mutex of this name.
pub fn strokeit_is_running() -> bool {
    is_claimed("StrokeIt Instance Mutex")
}

/// Keep input methods out of this process. As soon as one of its windows gets
/// the keyboard, if only for a menu, Windows loads the user's, with megabytes
/// and threads of its own. To be called before there is a window.
pub fn without_input_methods() {
    // SAFETY: no preconditions; -1 stands for every thread of the process.
    let _ = unsafe { ImmDisableIME(u32::MAX) };
}

/// Coordinates in physical pixels on every screen. Call first thing.
pub fn use_physical_pixels() {
    // SAFETY: no preconditions; fails if already set.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Put this thread before those of ordinary programs, for answering the
/// mouse on a busy computer.
pub fn raise_thread_priority() {
    // SAFETY: the current thread.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
}

/// Give back the memory that starting up took and idling does not need.
pub fn trim_memory() {
    // SAFETY: our own heap and process.
    unsafe {
        if let Ok(heap) = GetProcessHeap() {
            HeapCompact(heap, HEAP_FLAGS(0));
        }
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

/// Start this program again with other arguments.
pub fn spawn_self(args: &[&str]) -> std::io::Result<Child> {
    Command::new(std::env::current_exe()?).args(args).creation_flags(CREATE_NO_WINDOW.0).spawn()
}

/// Wait for a process to end, or for so long; whether it ended.
pub fn wait(child: &Child, timeout: Duration) -> bool {
    // SAFETY: the handle is open as long as `child`.
    unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), millis(Some(timeout))) == WAIT_OBJECT_0 }
}

/// Whether Windows is shutting down or signing the user out.
pub fn is_shutting_down() -> bool {
    // SAFETY: no preconditions.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// The name of the language Windows' interface is in, e.g. `zh-CN`.
pub fn locale() -> String {
    let mut buf = [0u16; 85];
    // SAFETY: writes at most `buf.len()` units and returns their number, the
    // closing zero included.
    let len = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage().into(), Some(&mut buf), 0) };
    String::from_utf16_lossy(&buf[..(len.max(1) as usize - 1).min(buf.len())])
}

/// Text in the encoding programs used before Unicode, which depends on the
/// computer's region.
pub fn decode_ansi(bytes: &[u8]) -> String {
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    // SAFETY: asks for the length, then fills a buffer of it.
    unsafe {
        let len = MultiByteToWideChar(CP_ACP, flags, bytes, None);
        let mut wide = vec![0u16; len.max(0) as usize];
        let written = MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut wide));
        String::from_utf16_lossy(&wide[..written.max(0) as usize])
    }
}

/// A message with the program's icon, until it is answered. With `question`,
/// "Yes" and "No" in place of "OK". Whether it was "Yes".
pub fn message(text: &str, question: bool) -> bool {
    let text = HSTRING::from(text);
    let buttons: MESSAGEBOX_STYLE = if question { MB_YESNO } else { MB_OK };
    // SAFETY: a message box owned by no window; its strings outlive the call.
    let answer = unsafe {
        MessageBoxIndirectW(&MSGBOXPARAMSW {
            cbSize: size_of::<MSGBOXPARAMSW>() as u32,
            hwndOwner: HWND::default(),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszText: PCWSTR(text.as_ptr()),
            lpszCaption: w!("MouseFlick"),
            dwStyle: buttons | MB_USERICON | MB_SETFOREGROUND | MB_TOPMOST,
            lpszIcon: PCWSTR(std::ptr::without_provenance(1)),
            ..Default::default()
        })
    };
    answer == IDYES
}

/// Notices changes to the files in a folder.
pub struct FolderWatch(HANDLE);

impl FolderWatch {
    pub fn new(dir: &Path) -> windows::core::Result<FolderWatch> {
        // Renames, which is how files are replaced, and writes in place.
        let changes = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: a plain call; the handle is closed on drop.
        unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir), false, changes) }.map(FolderWatch)
    }

    /// Wait for a change, a signal, or for so long. `false` if the folder is
    /// no longer there to be watched.
    pub fn wait(&self, signal: &Signal, timeout: Duration) -> bool {
        // SAFETY: both handles are open; after a change the watch is set up
        // again, which remembers what happens in between.
        unsafe {
            let changed = WaitForMultipleObjects(&[self.0, signal.handle()], false, millis(Some(timeout)));
            changed != WAIT_OBJECT_0 || FindNextChangeNotification(self.0).is_ok()
        }
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        // SAFETY: our own handle.
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_claimed_once() {
        let name = format!("MouseFlick test {}", std::process::id());
        let first = Claim::take(&name);
        assert!(first.is_some() && Claim::take(&name).is_none() && is_claimed(&name));
        drop(first);
        assert!(!is_claimed(&name));
        assert!(Claim::take(&name).is_some());
    }

    #[test]
    fn old_text_is_decoded() {
        assert_eq!(decode_ansi(b"Plain"), "Plain");
        assert_eq!(decode_ansi(b""), "");
        assert!(locale().len() >= 2);
    }

    #[test]
    fn a_changed_file_is_noticed() {
        let dir = std::env::temp_dir().join(format!("mouseflick-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (watch, signal) = (FolderWatch::new(&dir).unwrap(), Signal::new().unwrap());
        let waited = |ms| {
            let start = std::time::Instant::now();
            let there = watch.wait(&signal, Duration::from_millis(ms));
            (there, start.elapsed() >= Duration::from_millis(ms))
        };
        // A folder just made may be looked at by others (a virus scanner on
        // a build machine), which shows as a change: let that pass first.
        assert!((0..20).any(|_| waited(50) == (true, true)), "the folder never went quiet");
        std::fs::write(dir.join("a"), "1").unwrap();
        assert_eq!(waited(5000), (true, false));
        // Without its folder it must not say "changed" for ever.
        std::fs::remove_dir_all(&dir).unwrap();
        assert!((0..20).any(|_| !waited(100).0) || waited(100).1);
    }
}
