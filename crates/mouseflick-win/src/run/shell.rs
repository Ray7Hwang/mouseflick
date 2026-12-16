//! Starts programs, opens documents and web pages, and plays sounds.

use std::path::Path;

use mouseflick_core::command::ShowState;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::{
    ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, AssocQueryStringW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, SHOW_WINDOW_CMD, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE,
    SW_SHOWNORMAL,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::{keyboard, last_error, reason};

/// Run a program, or open anything else with the program it belongs to.
pub(super) fn run(target: &str, args: &str, dir: &str, show: ShowState) -> Result<(), String> {
    let target = expand(unquote(target))?;
    if target.is_empty() {
        return Err("nothing to run".into());
    }
    let dir = expand(unquote(dir))?;
    let dir = if dir.is_empty() { own_dir(&target) } else { Some(dir) };
    let show = match show {
        ShowState::Normal => SW_SHOWNORMAL,
        ShowState::Maximized => SW_SHOWMAXIMIZED,
        ShowState::Minimized => SW_SHOWMINNOACTIVE,
        ShowState::Hidden => SW_HIDE,
    };
    open(&target, &expand(args.trim())?, dir.as_deref(), show)
}

/// Start the default web browser.
pub(super) fn browser() -> Result<(), String> {
    open_default("https").map_err(|e| format!("no default web browser: {e}"))
}

/// Start the default e-mail program.
pub(super) fn mail() -> Result<(), String> {
    open_default("mailto").or_else(|_| open("mailto:", "", None, SW_SHOWNORMAL))
}

/// Play a sound file without waiting for its end.
pub(super) fn play(file: &str) -> Result<(), String> {
    let path = expand(unquote(file))?;
    if !Path::new(&path).is_file() {
        return Err(format!("no sound file at {path:?}"));
    }
    // SAFETY: the sound is loaded before the call returns, so the name may go.
    let played = unsafe { PlaySoundW(&HSTRING::from(&path), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
    if played.as_bool() { Ok(()) } else { Err(format!("could not play {path:?}")) }
}

/// Start the program that opens `protocol` links, on its own.
fn open_default(protocol: &str) -> Result<(), String> {
    let exe = default_program(protocol)?;
    open(&exe, "", own_dir(&exe).as_deref(), SW_SHOWNORMAL)
}

fn default_program(protocol: &str) -> Result<String, String> {
    use_com();
    let protocol = HSTRING::from(protocol);
    let mut buf = [0; 1024];
    let mut len = buf.len() as u32;
    let out = Some(PWSTR(buf.as_mut_ptr()));
    // SAFETY: `len` is the size of `buf`; the strings outlive the call.
    unsafe {
        AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, &protocol, w!("open"), out, &mut len)
    }
    .ok()
    .map_err(reason)?;
    let exe = buf.split(|&unit| unit == 0).next().unwrap_or_default();
    if exe.is_empty() { Err("no program is registered".into()) } else { Ok(String::from_utf16_lossy(exe)) }
}

/// Open `file` as a double-click does. `dir`: the folder to start in.
fn open(file: &str, args: &str, dir: Option<&str>, show: SHOW_WINDOW_CMD) -> Result<(), String> {
    use_com();
    let file_w = HSTRING::from(file);
    let args_w = HSTRING::from(args);
    let dir_w = dir.map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Finish before returning, as this thread handles no messages, and
        // leave it to us to report a failure.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: if args.is_empty() { PCWSTR::null() } else { PCWSTR(args_w.as_ptr()) },
        lpDirectory: dir_w.as_ref().map_or(PCWSTR::null(), |dir| PCWSTR(dir.as_ptr())),
        nShow: show.0,
        ..Default::default()
    };
    // Let the program come to the front: get the right to, and pass it on.
    keyboard::claim_foreground();
    // SAFETY: a plain call. If it fails, the program may open behind.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    // SAFETY: `info` and the strings it points to outlive the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("could not open {file:?}: {}", reason(e)))
}

/// Get COM ready on this thread, as the shell needs, for the rest of its life.
fn use_com() {
    thread_local! {
        static READY: () = {
            // SAFETY: never undone, so COM stays valid. If the thread uses
            // COM in another way already, the shell copes with that.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        };
    }
    READY.with(|_| ());
}

/// Expand `%VAR%`s. Unknown ones stay as they are.
fn expand(s: &str) -> Result<String, String> {
    if !s.contains('%') {
        return Ok(s.to_owned());
    }
    let source = HSTRING::from(s);
    // SAFETY: asks for the size only.
    let size = unsafe { ExpandEnvironmentStringsW(&source, None) };
    let mut buf = vec![0; size as usize];
    // SAFETY: writes at most the size of `buf`, with a zero at the end.
    let written = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut buf)) } as usize;
    match buf.get(..written) {
        Some([text @ .., _]) => Ok(String::from_utf16_lossy(text)),
        _ => Err(format!("could not expand {s:?}: {}", last_error())),
    }
}

/// The folder of a program or document given by its full path. `None` for a
/// bare name or a link: the shell decides.
fn own_dir(target: &str) -> Option<String> {
    let path = Path::new(target);
    let dir = path.parent().filter(|_| path.is_absolute())?;
    Some(dir.to_string_lossy().into_owned())
}

/// `s` without spaces, or a pair of quotes, around it.
fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_start_in_their_own_folder() {
        assert_eq!(own_dir(r"C:\Program Files\App\app.exe").as_deref(), Some(r"C:\Program Files\App"));
        assert_eq!(own_dir(r"\\server\share\tool.exe").as_deref(), Some(r"\\server\share\"));
        for target in
            ["notepad.exe", "https://example.com/a/b", "mailto:a@example.com", "shell:startup", "C:\\"]
        {
            assert_eq!(own_dir(target), None, "{target}");
        }
    }

    #[test]
    fn quotes_around_a_path_are_dropped() {
        assert_eq!(unquote(r#" "C:\a b\c.exe" "#), r"C:\a b\c.exe");
        assert_eq!(unquote(r#""half"#), r#""half"#);
        assert_eq!(unquote("\""), "\"");
    }

    #[test]
    fn environment_variables_expand() {
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(expand(r"%SystemRoot%\notepad.exe"), Ok(format!(r"{root}\notepad.exe")));
        assert_eq!(expand("100%"), Ok("100%".into()));
        assert_eq!(expand("%NO_SUCH_VAR_HERE%"), Ok("%NO_SUCH_VAR_HERE%".into()));
    }

    #[test]
    fn links_have_a_default_program() {
        assert!(default_program("https").is_ok_and(|exe| Path::new(&exe).is_absolute()));
        assert!(default_program("no-such-protocol-here").is_err());
    }
}
