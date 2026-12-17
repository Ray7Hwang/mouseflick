//! Runs an action's commands, one after another.
//!
//! They act on the window the gesture was drawn over ([`Target`]). A command
//! that fails is reported and the rest still run; a cancelled
//! [`Command::Confirm`] skips the rest; [`Command::Activate`] gives the rest
//! another window.
//!
//! [`run`] may block (message boxes, delays, waiting for a window), so it
//! must not be called on a thread that handles input.

mod find;
mod guard;
mod keyboard;
mod monitor;
mod mouse;
mod plan;
mod shell;
mod window;

use std::thread;
use std::time::Duration;

use mouseflick_core::command::{Command, ControlOp, Osd};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, SendInput};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, IDCANCEL, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_OKCANCEL, MB_SETFOREGROUND,
    MB_SYSTEMMODAL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW, PostMessageW, SC_MONITORPOWER,
    WM_SYSCOMMAND,
};
use windows::core::{Error, HSTRING};

/// The longest [`Command::Delay`].
const MAX_DELAY_MS: u32 = 60_000;
/// The title of a message box whose command gives none.
const DEFAULT_TITLE: &str = "MouseFlick";

/// What a gesture's commands act on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Target {
    /// The window the gesture was drawn over; 0 = the one in front.
    pub window: isize,
    /// Where the gesture started and ended, in screen pixels.
    pub start: (i32, i32),
    pub end: (i32, i32),
}

/// Carries out the commands that concern MouseFlick itself. Called on the
/// thread that called [`run`], in order with the other commands.
pub trait Host {
    fn control(&mut self, op: ControlOp);
    /// Show text on screen, without waiting for it to go.
    fn osd(&mut self, osd: &Osd);
    /// Whether windows given a share of the screen go against the nearer
    /// side, rather than around the pointer.
    fn tile_to_edge(&self) -> bool;
}

/// What happened when an action's commands ran.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// A [`Command::Confirm`] was cancelled, or could not be asked.
    pub stopped: bool,
    /// `"<command type>: <reason>"` for each command that failed.
    pub errors: Vec<String>,
}

/// Run `commands` in order. [`Command::Activate`] changes `target`.
pub fn run(commands: &[Command], target: &mut Target, host: &mut dyn Host) -> Report {
    let _dpi = PhysicalPixels::enter();
    let mut report = Report::default();
    for command in commands {
        match execute(command, target, host) {
            Ok(go_on) => report.stopped = !go_on,
            Err(e) => {
                report.errors.push(format!("{}: {e}", command.kind()));
                // A question that could not be asked is not a yes.
                report.stopped = matches!(command, Command::Confirm { .. });
            }
        }
        if report.stopped {
            break;
        }
    }
    report
}

/// Run one command. `false`: the user said no to the rest.
fn execute(command: &Command, target: &mut Target, host: &mut dyn Host) -> Result<bool, String> {
    match command {
        Command::Keys { keys } => keyboard::press(keys, target)?,
        Command::Text { text } => keyboard::type_text(text, target)?,
        Command::Run { target, args, dir, show } => shell::run(target, args, dir, *show)?,
        Command::Browser => shell::browser()?,
        Command::Mail => shell::mail()?,
        Command::Window { op } => window::operate(*op, target, host.tile_to_edge())?,
        Command::Activate { class, title, pattern, wait_ms } => {
            find::activate(&find::Wanted::new(class, title, *pattern), *wait_ms, target)?;
        }
        Command::Message { post, class, title, pattern, msg, wparam, lparam } => {
            let message = find::Message { post: *post, msg: *msg, wparam: *wparam, lparam: *lparam };
            find::send_message(&find::Wanted::new(class, title, *pattern), &message, target)?;
        }
        Command::Osd(osd) => host.osd(osd),
        Command::MessageBox { title, text } => {
            message_box(title, text, MB_OK | MB_ICONINFORMATION)?;
        }
        Command::Confirm { title, text } => {
            return Ok(message_box(title, text, MB_OKCANCEL | MB_ICONQUESTION)? != IDCANCEL);
        }
        Command::Sound { file } => shell::play(file)?,
        Command::Delay { ms } => thread::sleep(Duration::from_millis((*ms).min(MAX_DELAY_MS).into())),
        Command::MonitorOff => monitors_off()?,
        Command::Mouse { op } => mouse::operate(*op, target)?,
        Command::Control { op } => host.control(*op),
    }
    Ok(true)
}

/// Show a message box in front of everything and return the button pressed.
fn message_box(title: &str, text: &str, style: MESSAGEBOX_STYLE) -> Result<MESSAGEBOX_RESULT, String> {
    let title = HSTRING::from(if title.is_empty() { DEFAULT_TITLE } else { title });
    let style = style | MB_SYSTEMMODAL | MB_SETFOREGROUND;
    // SAFETY: the strings outlive the call; no owner window.
    let pressed = unsafe { MessageBoxW(None, &HSTRING::from(text), &title, style) };
    if pressed.0 == 0 { Err(format!("could not show the message: {}", last_error())) } else { Ok(pressed) }
}

fn monitors_off() -> Result<(), String> {
    const OFF: LPARAM = LPARAM(2);
    // SAFETY: posts plain values.
    unsafe { PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), OFF) }
        .map_err(reason)
}

/// Physical pixels for every coordinate on this thread while alive, whatever
/// the DPI awareness of the process.
struct PhysicalPixels(DPI_AWARENESS_CONTEXT);

impl PhysicalPixels {
    fn enter() -> PhysicalPixels {
        // SAFETY: affects this thread only; gives null if it fails.
        PhysicalPixels(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: puts back what this thread had before.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// Inject keyboard or mouse events.
fn send_input(inputs: &[INPUT]) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: well-formed events and their size.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize;
    if sent == inputs.len() {
        return Ok(());
    }
    Err(format!("Windows accepted {sent} of {} input events: {}", inputs.len(), last_error()))
}

/// Why a Windows call failed, for the user.
fn reason(error: Error) -> String {
    error.message()
}

/// Why the last Windows call on this thread failed, where it does not say so
/// itself.
fn last_error() -> String {
    reason(Error::from_thread())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<String>);

    impl Host for Log {
        fn control(&mut self, op: ControlOp) {
            self.0.push(format!("{op:?}"));
        }
        fn osd(&mut self, osd: &Osd) {
            self.0.push(osd.text.clone());
        }
        fn tile_to_edge(&self) -> bool {
            false
        }
    }

    #[test]
    fn a_failed_command_does_not_stop_the_rest() {
        let mut host = Log::default();
        let commands = [
            Command::Control { op: ControlOp::Reload },
            Command::Delay { ms: 1 },
            // Fails before it touches the keyboard.
            Command::Keys { keys: "Ctrl+Nope".into() },
            Command::Osd(Osd { text: "hi".into(), ..Osd::default() }),
            Command::Control { op: ControlOp::IgnoreNext },
        ];
        let report = run(&commands, &mut Target::default(), &mut host);
        assert_eq!(host.0, ["Reload", "hi", "IgnoreNext"]);
        assert!(!report.stopped);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].starts_with("keys: "), "{:?}", report.errors);
    }
}
