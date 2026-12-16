//! Clicks, and moves of the pointer.

use mouseflick_core::command::{Anchor, ClickKind, MouseButton, MouseOp};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

use super::{Target, reason, send_input, window};
use crate::OUR_INPUT;
use crate::hook::buttons_swapped;

pub(super) fn operate(op: MouseOp, target: &Target) -> Result<(), String> {
    match op {
        MouseOp::Click { button, click } => {
            // Windows exchanges them again.
            let button = match button {
                MouseButton::Left if buttons_swapped() => MouseButton::Right,
                MouseButton::Right if buttons_swapped() => MouseButton::Left,
                other => other,
            };
            let inputs: Vec<INPUT> = events(button, click).into_iter().map(input).collect();
            send_input(&inputs)
        }
        MouseOp::Move { to, x, y } => {
            let (left, top) = origin(to, target)?;
            move_to(left.saturating_add(x), top.saturating_add(y))
        }
    }
}

pub(super) fn move_to(x: i32, y: i32) -> Result<(), String> {
    // SAFETY: a plain call.
    unsafe { SetCursorPos(x, y) }.map_err(reason)
}

/// The position a move is relative to.
fn origin(anchor: Anchor, target: &Target) -> Result<(i32, i32), String> {
    Ok(match anchor {
        Anchor::GestureStart => target.start,
        Anchor::GestureEnd => target.end,
        Anchor::Window => {
            let window = window::Bounds::of(window::of(target)?)?.window;
            (window.left, window.top)
        }
        Anchor::Screen => (0, 0),
    })
}

/// The button events that make a click.
fn events(button: MouseButton, click: ClickKind) -> Vec<MOUSE_EVENT_FLAGS> {
    let (down, up) = match button {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
    };
    match click {
        ClickKind::Single => vec![down, up],
        ClickKind::Double => vec![down, up, down, up],
        ClickKind::Down => vec![down],
        ClickKind::Up => vec![up],
    }
}

fn input(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    // Marked as ours, so that the hook can tell.
    let mi = MOUSEINPUT { dwFlags: flags, dwExtraInfo: OUR_INPUT, ..Default::default() };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_become_button_events() {
        let (down, up) = (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
        assert_eq!(events(MouseButton::Left, ClickKind::Single), [down, up]);
        assert_eq!(events(MouseButton::Left, ClickKind::Double), [down, up, down, up]);
        assert_eq!(events(MouseButton::Right, ClickKind::Down), [MOUSEEVENTF_RIGHTDOWN]);
        assert_eq!(events(MouseButton::Middle, ClickKind::Up), [MOUSEEVENTF_MIDDLEUP]);
    }

    #[test]
    fn injected_events_are_marked_as_ours() {
        // SAFETY: a mouse event, so `mi` is what is set.
        assert_eq!(unsafe { input(MOUSEEVENTF_LEFTUP).Anonymous.mi }.dwExtraInfo, OUR_INPUT);
    }

    #[test]
    fn moves_start_from_their_anchor() {
        let target = Target { window: 0, start: (100, 200), end: (-50, 60) };
        assert_eq!(origin(Anchor::GestureStart, &target), Ok((100, 200)));
        assert_eq!(origin(Anchor::GestureEnd, &target), Ok((-50, 60)));
        assert_eq!(origin(Anchor::Screen, &target), Ok((0, 0)));
    }
}
