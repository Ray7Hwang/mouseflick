//! Which windows this process may send input to.
//!
//! Windows gives every process an integrity level: medium for an ordinary
//! program, high for one run as administrator. While the window in front
//! belongs to a process above ours, Windows silently drops the input we
//! inject (`SendInput` still reports success) and keeps that window's input
//! from us: the mouse hook is not called, and a key that reads as up may not
//! be.
//!
//! So MouseFlick runs as administrator ([`is_elevated`]), which puts nearly
//! every window within reach. For what is still above it (system processes),
//! the keyboard commands and the mouse hook ask [`out_of_reach`].

use std::sync::OnceLock;

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TokenIntegrityLevel,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::Owned;

/// The level of an ordinary process, assumed for ourselves if our own token
/// cannot be read.
const MEDIUM: u32 = 0x2000;
/// The level of a process run as administrator.
const HIGH: u32 = 0x3000;

/// The integrity level of a process we hold a query handle to.
fn level_of(process: HANDLE) -> Option<u32> {
    // `u64`s, so that the pointers in the answer are aligned.
    let mut answer = [0u64; 16];
    let (mut token, mut len) = (HANDLE::default(), 0);
    // SAFETY: opens a handle that is ours to close, and writes at most the
    // given size into `answer`.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned::new(token);
        let (into, size) = (answer.as_mut_ptr().cast(), size_of_val(&answer) as u32);
        GetTokenInformation(*token, TokenIntegrityLevel, Some(into), size, &mut len).ok()?;
    }
    // SAFETY: the call above wrote a label, and its SID into the rest of
    // `answer`. The level is the SID's last part.
    unsafe {
        let sid = (*answer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = (*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last.into()))
    }
}

/// Whether this process runs with administrator rights.
pub fn is_elevated() -> bool {
    own_level() >= HIGH
}

/// This process's integrity level.
pub fn own_level() -> u32 {
    static LEVEL: OnceLock<u32> = OnceLock::new();
    // SAFETY: the pseudo-handle of this process needs no closing.
    *LEVEL.get_or_init(|| level_of(unsafe { GetCurrentProcess() }).unwrap_or(MEDIUM))
}

/// The integrity level of process `pid`, if it can be read.
pub fn process_level(pid: u32) -> Option<u32> {
    // SAFETY: opens a handle that is ours to close.
    let process = unsafe { Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?) };
    level_of(*process)
}

/// Whether a process at level `ours` is kept from sending input to one at
/// `theirs`. A level that cannot be read counts as above ours: that is the
/// usual reason why it cannot.
pub fn blocks(ours: u32, theirs: Option<u32>) -> bool {
    theirs.is_none_or(|theirs| theirs > ours)
}

/// Whether window `hwnd` belongs to a process above ours, so that Windows
/// drops what we send while it is in front. `false` for no window.
pub fn out_of_reach(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut pid = 0;
    // SAFETY: a plain query; for a window that is gone `pid` stays 0.
    unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
    pid != 0 && pid != std::process::id() && blocks(own_level(), process_level(pid))
}

/// The window in front; 0 if there is none, as while the session is locked
/// or shows an administrator prompt.
pub fn foreground() -> isize {
    // SAFETY: no preconditions.
    unsafe { GetForegroundWindow() }.0 as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: u32 = 0x1000;
    #[test]
    fn only_higher_levels_block() {
        assert!(!blocks(MEDIUM, Some(MEDIUM)) && !blocks(MEDIUM, Some(LOW)));
        assert!(blocks(MEDIUM, Some(HIGH)));
        // A medium program with UI access is above a plain one.
        assert!(blocks(MEDIUM, Some(MEDIUM + 0x10)));
        assert!(!blocks(HIGH, Some(HIGH)));
        assert!(blocks(MEDIUM, None), "unreadable counts as above");
    }

    #[test]
    fn we_are_within_our_own_reach() {
        let ours = own_level();
        assert_eq!(process_level(std::process::id()), Some(ours));
        assert!(!out_of_reach(0));
    }
}
