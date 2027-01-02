//! The low-level mouse hook.
//!
//! Every movement of the mouse anywhere waits for this hook to return, so
//! the rules are strict:
//!
//! - **It only decides.** The hook thread runs at the highest priority and
//!   does nothing but look at atomics, pass an [`Event`] on and return. No
//!   locks, no allocation, no files, no questions to other programs.
//! - **It only keeps what is its own.** The trigger's press is held back
//!   until the engine thread knows what it was; a plain click is given back
//!   ([`click`]), a press where gestures are off too ([`hand_back`]), and a
//!   left click that need not wait for its release at once ([`quick`]). A
//!   release is kept only if its press was. Input made by programs is left
//!   alone.
//! - **Nothing grows.** Events go through a queue of fixed size. Should the
//!   engine fall behind, moves are dropped (the next one tells the same);
//!   presses and releases have room reserved.
//!
//! **A press never outlives its button.** Windows does not call the hook for
//! input that goes to a process above ours, at a UAC prompt or on the lock
//! screen, so a release can go by unseen. While a press is open the engine
//! asks [`PressWatch`], and gives the press up ([`abandon`]) if need be.
//!
//! **The hook stays installed.** Windows removes a low-level hook without a
//! word when it was slow to answer, and may while a remote desktop takes the
//! session over. [`Watchdog`], on another thread, notices and has it put
//! back; if the hook thread itself hangs, a new one takes its place.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use mouseflick_core::config::{Button, IgnoreKey};
use mouseflick_core::gesture::ButtonGesture;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, SendInput,
    VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, GetSystemMetrics, HHOOK, LLMHF_INJECTED, MSG,
    MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SM_SWAPBUTTON, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

use crate::{OUR_INPUT, desktop, integrity, journal, quick};

/// What the hook saw, and where the pointer was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    /// When, on Windows' millisecond clock. For a [`Kind::Down`], this names
    /// the press.
    pub time: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The trigger button went down.
    Down,
    /// The pointer moved while it is held.
    Move,
    /// The trigger button came up.
    Up,
    /// The wheel turned while it is held; positive is away from the user,
    /// 120 to a notch.
    Wheel(i16),
    /// Another button, with a gesture bound to it, went down while it is
    /// held.
    Click(Button),
    /// The press is void: the left button went down with no gesture bound to
    /// it, or the trigger went down again without its release seen.
    Cancel,
    /// The left button went down where a click need not wait for it to come
    /// up (see [`quick`]): make the whole click now.
    QuickClick,
}

// ---------------------------------------------------------------------------
// The queue to the engine
// ---------------------------------------------------------------------------

const QUEUE_LEN: usize = 1024;
/// Moves may fill the queue this far; the rest is for buttons.
const QUEUE_FOR_MOVES: usize = QUEUE_LEN - 64;

static QUEUE: OnceLock<SyncSender<Event>> = OnceLock::new();
static QUEUED: AtomicUsize = AtomicUsize::new(0);

/// The engine's end of the queue.
pub struct Events(Receiver<Event>);

impl Events {
    /// The next event; `None` if none came in time.
    pub fn next(&self, timeout: Option<Duration>) -> Option<Event> {
        let event = match timeout {
            Some(t) => match self.0.recv_timeout(t) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            },
            // The sender is never dropped.
            None => self.0.recv().ok()?,
        };
        QUEUED.fetch_sub(1, AcqRel);
        Some(event)
    }
}

/// Pass an event on; `false` if there is no room.
fn send(event: Event) -> bool {
    let Some(queue) = QUEUE.get() else { return false };
    if event.kind == Kind::Move && QUEUED.load(Relaxed) >= QUEUE_FOR_MOVES {
        return true;
    }
    QUEUED.fetch_add(1, AcqRel);
    let sent = queue.try_send(event).is_ok();
    if !sent {
        QUEUED.fetch_sub(1, AcqRel);
    }
    sent
}

// ---------------------------------------------------------------------------
// The press
// ---------------------------------------------------------------------------

/// No press of the trigger is open.
const IDLE: u64 = 0;
/// Its press was kept, and the engine is following it.
const LIVE: u64 = 1;
/// Its press was kept, but the engine gave it up: its release is ours to
/// keep, nothing else is.
const ABANDONED: u64 = 2;
/// Its press is being given back to the window (see [`hand_back`]).
const HANDING: u64 = 3;

/// The state, in the low two bits, and above them the time of the press,
/// which tells presses apart.
static PRESS: AtomicU64 = AtomicU64::new(IDLE);

fn pack(state: u64, time: u32) -> u64 {
    u64::from(time) << 2 | state
}

fn state_of(press: u64) -> u64 {
    press & 3
}

fn change(time: u32, from: u64, to: u64) -> bool {
    PRESS.compare_exchange(pack(from, time), pack(to, time), AcqRel, Acquire).is_ok()
}

/// Give up the press that began at `time`: its release, if it comes, will be
/// kept, but the wheel and the other buttons are left alone from now on.
pub fn abandon(time: u32) {
    change(time, LIVE, ABANDONED);
}

/// Let the window have the press that began at `time`: gestures are off
/// there. The press is made again in the hook's place, and the real release
/// goes through, unless it came already.
pub fn hand_back(time: u32, trigger: Button) {
    if !change(time, LIVE, HANDING) {
        // Already released, which the hook kept as well.
        return click(trigger);
    }
    inject(&[button_input(trigger, true)]);
    if PRESS.compare_exchange(pack(HANDING, time), IDLE, AcqRel, Acquire).is_err() {
        // Released just now, and kept.
        inject(&[button_input(trigger, false)]);
    }
}

/// Press and release a button where the pointer is: the click the hook held
/// back was a plain one.
pub fn click(button: Button) {
    inject(&[button_input(button, true), button_input(button, false)]);
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS, dx: i32, data: u32) -> INPUT {
    let mi = MOUSEINPUT { dx, dy: 0, mouseData: data, dwFlags: flags, time: 0, dwExtraInfo: OUR_INPUT };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

/// Whether the left and right buttons are exchanged in Windows' settings. The
/// hook is told which button was meant, but input is made with the one that
/// is pressed, and Windows exchanges them again.
pub(crate) fn buttons_swapped() -> bool {
    // SAFETY: a plain query.
    unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 }
}

fn button_input(button: Button, down: bool) -> INPUT {
    let button = match button {
        Button::Left if buttons_swapped() => Button::Right,
        Button::Right if buttons_swapped() => Button::Left,
        other => other,
    };
    let (press, release, data) = match button {
        Button::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        Button::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        Button::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        Button::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    mouse_input(if down { press } else { release }, 0, data)
}

fn inject(inputs: &[INPUT]) {
    // SAFETY: well-formed inputs and their size.
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}

// ---------------------------------------------------------------------------
// What the hook goes by
// ---------------------------------------------------------------------------

static ENABLED: AtomicBool = AtomicBool::new(true);
static IGNORE_NEXT: AtomicBool = AtomicBool::new(false);
static TRIGGER: AtomicU8 = AtomicU8::new(1);
/// The virtual key that keeps gestures off while held; 0 for none.
static IGNORE_VK: AtomicU16 = AtomicU16::new(0);
/// The button gestures bound to something (see [`gesture_bit`]).
static BOUND: AtomicU8 = AtomicU8::new(0);
/// Buttons whose press was kept: their release is too.
static KEPT: AtomicU8 = AtomicU8::new(0);

fn button_index(button: Button) -> u8 {
    Button::ALL.iter().position(|&b| b == button).unwrap_or(1) as u8
}

fn trigger() -> Button {
    Button::ALL.get(usize::from(TRIGGER.load(Relaxed))).copied().unwrap_or_default()
}

fn gesture_bit(gesture: ButtonGesture) -> u8 {
    match gesture {
        ButtonGesture::WheelUp => 1,
        ButtonGesture::WheelDown => 2,
        ButtonGesture::Click(b) => 4 << button_index(b),
    }
}

/// Set the button that draws gestures, the key that keeps them off, and the
/// button gestures in use: the wheel and the other buttons are taken only for
/// those. All windows count as capturing again until [`refuse`]d.
pub fn configure(trigger: Button, ignore: IgnoreKey, bound: &[ButtonGesture]) {
    let vk = match ignore {
        IgnoreKey::None => 0,
        IgnoreKey::Ctrl => VK_CONTROL.0,
        IgnoreKey::Shift => VK_SHIFT.0,
        IgnoreKey::Alt => VK_MENU.0,
    };
    TRIGGER.store(button_index(trigger), Relaxed);
    IGNORE_VK.store(vk, Relaxed);
    BOUND.store(bound.iter().fold(0, |bits, &g| bits | gesture_bit(g)), Relaxed);
    for slot in &REFUSING {
        slot.store(0, Relaxed);
    }
    ANY_REFUSING.store(false, Release);
}

/// Pause or resume. While paused everything passes straight through, except
/// the releases of presses kept before.
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Release);
    if !enabled {
        // A press that is open is given up; its release is still ours. The
        // engine notices through `PressWatch`.
        let press = PRESS.load(Acquire);
        if state_of(press) == LIVE {
            let _ = PRESS.compare_exchange(press, press - LIVE + ABANDONED, AcqRel, Acquire);
        }
    }
}

pub fn is_enabled() -> bool {
    ENABLED.load(Acquire)
}

/// Leave the next press of the trigger alone.
pub fn ignore_next() {
    IGNORE_NEXT.store(true, Release);
}

/// Windows known to have gestures off, each as handle and process id, so that
/// a press there is let through at once. A press in a window not listed is
/// kept; the engine looks the window up, hands the press back if it must,
/// and lists the window here.
static REFUSING: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static ANY_REFUSING: AtomicBool = AtomicBool::new(false);

fn refusal(window: isize) -> (usize, u64) {
    // Handles fit 32 bits, the low ones counting windows in steps of two.
    let window = window as u32;
    (
        window as usize / 2 % REFUSING.len(),
        u64::from(window) << 32 | u64::from(desktop::process_of(window as isize)),
    )
}

/// Gestures are off in this window for good (until [`configure`]).
pub fn refuse(window: isize) {
    let (slot, entry) = refusal(window);
    REFUSING[slot].store(entry, Relaxed);
    ANY_REFUSING.store(true, Release);
}

fn refuses_at(x: i32, y: i32) -> bool {
    if !ANY_REFUSING.load(Acquire) {
        return false;
    }
    let window = desktop::window_at(x, y);
    let (slot, entry) = refusal(window);
    window != 0 && REFUSING[slot].load(Relaxed) == entry
}

fn ignore_key_held() -> bool {
    let vk = IGNORE_VK.load(Relaxed);
    // SAFETY: a plain query; the high bit means "down".
    vk != 0 && unsafe { GetAsyncKeyState(vk.into()) } < 0
}

// ---------------------------------------------------------------------------
// The hook
// ---------------------------------------------------------------------------

/// Presses of the trigger seen: made by hand, and injected by other programs.
static BY_HAND: AtomicU64 = AtomicU64::new(0);
static INJECTED: AtomicU64 = AtomicU64::new(0);

/// How many presses of the trigger there were since the start: by hand, and
/// injected by other programs, which are left alone. For the journal: if
/// gestures stop working while the second number climbs, the mouse is being
/// moved by a program.
pub fn presses() -> (u64, u64) {
    (BY_HAND.load(Relaxed), INJECTED.load(Relaxed))
}

/// When the hook was last called, and how many times in all.
static SEEN_AT: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    // SAFETY: no preconditions.
    unsafe { GetTickCount64() }
}

/// The hook thread in charge: calls on an earlier one, hung and replaced,
/// are passed through.
static GENERATION: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static MINE: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && MINE.get() == GENERATION.load(Acquire) {
        // SAFETY: for these codes `lparam` points at this structure, which
        // lives as long as the call.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if keeps(wparam.0 as u32, info) {
            return LRESULT(1);
        }
    }
    // SAFETY: exactly what Windows passed us.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The button a message is about, and whether it went down.
fn button_of(msg: u32, data: u32) -> Option<(Button, bool)> {
    let side = if data >> 16 == 2 { Button::X2 } else { Button::X1 };
    Some(match msg {
        WM_LBUTTONDOWN => (Button::Left, true),
        WM_LBUTTONUP => (Button::Left, false),
        WM_RBUTTONDOWN => (Button::Right, true),
        WM_RBUTTONUP => (Button::Right, false),
        WM_MBUTTONDOWN => (Button::Middle, true),
        WM_MBUTTONUP => (Button::Middle, false),
        WM_XBUTTONDOWN => (side, true),
        WM_XBUTTONUP => (side, false),
        _ => return None,
    })
}

/// Look at one piece of mouse input; `true` keeps it from everyone else.
fn keeps(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
    SEEN_AT.store(now(), Relaxed);
    CALLS.fetch_add(1, Relaxed);
    let trigger = trigger();
    let button = button_of(msg, info.mouseData);
    if info.flags & LLMHF_INJECTED != 0 {
        let ours = info.dwExtraInfo == OUR_INPUT;
        if !ours && button == Some((trigger, true)) {
            INJECTED.fetch_add(1, Relaxed);
        }
        // A test build takes the input test tools make for a hand's.
        if ours || !cfg!(feature = "accept-injected") {
            return false;
        }
    }
    let pass_on = |kind| send(Event { kind, x: info.pt.x, y: info.pt.y, time: info.time });
    if let Some((b, true)) = button {
        // If its last press was kept, that release went by unseen; this
        // press decides about the next.
        KEPT.fetch_and(!gesture_bit(ButtonGesture::Click(b)), AcqRel);
    }
    let state = state_of(PRESS.load(Acquire));
    let live = state == LIVE;
    if !live && matches!(msg, WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_LBUTTONUP) {
        quick::stir();
    }
    match button {
        Some((b, true)) if b == trigger => {
            BY_HAND.fetch_add(1, Relaxed);
            // A button cannot go down twice: the release went by unseen.
            if state_of(PRESS.swap(IDLE, AcqRel)) == LIVE {
                pass_on(Kind::Cancel);
            }
            let passes = !ENABLED.load(Acquire)
                || IGNORE_NEXT.swap(false, AcqRel)
                || ignore_key_held()
                || refuses_at(info.pt.x, info.pt.y);
            if passes {
                return false;
            }
            PRESS.store(pack(LIVE, info.time), Release);
            let sent = pass_on(Kind::Down);
            if !sent {
                // The engine is dead: better a button that just clicks.
                PRESS.store(IDLE, Release);
            }
            sent
        }
        Some((b, false)) if b == trigger => {
            let ours = state_of(PRESS.load(Acquire)) != IDLE;
            if ours {
                // In this order: once the press is closed, the engine may
                // take a release it has not heard of for lost.
                pass_on(Kind::Up);
                PRESS.store(IDLE, Release);
            }
            ours
        }
        Some((b @ Button::Left, true))
            if state == IDLE && ENABLED.load(Acquire) && quick::fits(info.pt.x, info.pt.y) =>
        {
            let sent = pass_on(Kind::QuickClick);
            if sent {
                KEPT.fetch_or(gesture_bit(ButtonGesture::Click(b)), AcqRel);
            }
            sent
        }
        Some((b, true)) if live => {
            let bit = gesture_bit(ButtonGesture::Click(b));
            let kind = match BOUND.load(Relaxed) & bit != 0 {
                true => Kind::Click(b),
                false if b == Button::Left => Kind::Cancel,
                false => return false,
            };
            KEPT.fetch_or(bit, AcqRel);
            pass_on(kind);
            true
        }
        Some((_, true)) => false,
        Some((b, false)) => {
            let bit = gesture_bit(ButtonGesture::Click(b));
            KEPT.fetch_and(!bit, AcqRel) & bit != 0
        }
        None if live && msg == WM_MOUSEMOVE => {
            pass_on(Kind::Move);
            false
        }
        None if live && msg == WM_MOUSEWHEEL => {
            let delta = (info.mouseData >> 16) as i16;
            let gesture = if delta > 0 { ButtonGesture::WheelUp } else { ButtonGesture::WheelDown };
            let bound = BOUND.load(Relaxed) & gesture_bit(gesture) != 0;
            if bound {
                pass_on(Kind::Wheel(delta));
            }
            bound
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// The hook thread
// ---------------------------------------------------------------------------

/// The id of the hook thread in charge.
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Times installing the hook was tried, and done.
static TRIES: AtomicU32 = AtomicU32::new(0);
static INSTALLS: AtomicU32 = AtomicU32::new(0);
/// Thread message: install the hook again.
const WM_INSTALL: u32 = WM_APP + 1;

/// Start the hook thread. Returns where its events come out, the first time.
pub fn start() -> Option<Events> {
    let (tx, rx) = sync_channel(QUEUE_LEN);
    QUEUE.set(tx).ok()?;
    spawn();
    Some(Events(rx))
}

fn spawn() {
    let generation = GENERATION.fetch_add(1, AcqRel) + 1;
    let started = std::thread::Builder::new().name("hook".into()).spawn(move || hook_thread(generation));
    if let Err(e) = started {
        journal::note(&format!("could not start the hook thread: {e}"));
    }
}

/// An installed hook; taken out when dropped.
struct Hook(HHOOK);

impl Hook {
    fn install() -> Option<Hook> {
        // SAFETY: the procedure lives as long as the program.
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) };
        TRIES.fetch_add(1, AcqRel);
        let hook = hook.ok()?;
        SEEN_AT.store(now(), Relaxed);
        INSTALLS.fetch_add(1, AcqRel);
        Some(Hook(hook))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: our hook; if Windows dropped it already, this just fails.
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

/// A low-level hook is called on the thread that installed it, through its
/// message loop.
fn hook_thread(generation: u32) {
    MINE.set(generation);
    let mut msg = MSG::default();
    // SAFETY: plain calls on the current thread. Peeking creates its message
    // queue, so that messages posted from now on arrive.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Release);
    }
    let mut hook = Hook::install();
    // SAFETY: a plain message loop.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 && GENERATION.load(Acquire) == generation {
        if msg.hwnd.is_invalid() && msg.message == WM_INSTALL {
            drop(hook.take());
            hook = Hook::install();
        } else {
            // SAFETY: a message just received.
            unsafe { DispatchMessageW(&msg) };
        }
    }
}

fn post(msg: u32) {
    // SAFETY: a plain message to one of our threads, or to none.
    let _ = unsafe { PostThreadMessageW(THREAD.load(Acquire), msg, WPARAM(0), LPARAM(0)) };
}

/// Take the hook out, when the program ends.
pub fn stop() {
    PRESS.store(IDLE, Release);
    post(WM_QUIT);
}

// ---------------------------------------------------------------------------
// Watching over a press
// ---------------------------------------------------------------------------

/// Where the pointer was at some time.
type Look = ((i32, i32), u64);

/// Pointer travel between two looks that the hook cannot have missed.
const UNSEEN_PX: i32 = 8;

/// Whether the pointer went from `last` to `pointer` without the hook, last
/// called at `seen`, being told.
fn moved_unseen(last: Option<Look>, pointer: (i32, i32), seen: u64) -> bool {
    last.is_some_and(|((x, y), at)| {
        seen < at && pointer.0.abs_diff(x).max(pointer.1.abs_diff(y)) >= UNSEEN_PX.unsigned_abs()
    })
}

/// How long the hook must have heard nothing before a window that is out of
/// our reach explains it.
const QUIET_MS: u64 = 300;

/// Notices that an open press will never see its release. The engine asks
/// every so often while one is open.
#[derive(Default)]
pub struct PressWatch {
    last: Option<Look>,
}

impl PressWatch {
    /// Whether the press that began at `time` is lost.
    pub fn is_lost(&mut self, time: u32) -> bool {
        // Closed, with nothing on its way to say how: gestures were paused,
        // or the queue was full.
        if PRESS.load(Acquire) != pack(LIVE, time) {
            return QUEUED.load(Acquire) == 0;
        }
        let (now, seen) = (now(), SEEN_AT.load(Relaxed));
        // Not allowed to ask: the lock screen or a UAC prompt is up.
        let Some(pointer) = desktop::pointer() else { return true };
        let last = self.last.replace((pointer, now));
        if moved_unseen(last, pointer, seen) {
            return true;
        }
        now.saturating_sub(seen) >= QUIET_MS
            && (integrity::out_of_reach(integrity::foreground())
                || integrity::out_of_reach(desktop::window_at(pointer.0, pointer.1)))
    }
}

// ---------------------------------------------------------------------------
// Watching over the hook
// ---------------------------------------------------------------------------

/// How often the watchdog looks at the pointer.
const LOOK_EVERY: Duration = Duration::from_secs(10);
/// How long a hook that is tried has to answer; one that is in takes a
/// millisecond or two.
const TRIAL: Duration = Duration::from_millis(250);
/// How long the hook thread has to install the hook.
const INSTALL: Duration = Duration::from_secs(1);
/// After the session changed hands, the hook is installed again this much
/// later: by then the new session's screens and devices are in place, and a
/// lock and the disconnect that follows it count as one.
const SETTLE: Duration = Duration::from_secs(2);
/// After so many times in a row, putting the hook back is no longer noted.
const NOTED: u32 = 3;

/// Whether the screen is off, or the computer is going to sleep. Then the
/// watchdog leaves everything alone: on a computer with modern standby the
/// screen going off is the computer going to sleep, and input made then (the
/// trial's one-pixel move) would wake it again halfway.
static SCREEN_OFF: AtomicBool = AtomicBool::new(false);

/// The screen went off or came back on; whether it was off before.
pub fn set_screen_off(off: bool) -> bool {
    SCREEN_OFF.swap(off, AcqRel)
}

/// What the watchdog is waiting for.
enum Stage {
    /// Nothing: the hook is taken to work.
    Watching,
    /// An answer from the hook, which had been called so many times.
    Trial { calls: u64 },
    /// The hook thread to install the hook, with these counts before.
    Installing { tries: u32, installs: u32 },
}

/// Keeps the hook installed. Driven by [`Watchdog::poll`] from a thread of
/// its own, so that it works when the hook thread does not.
///
/// A pointer that moved between two looks while the hook heard nothing may
/// mean the hook is gone, or that a program moved the pointer, which hooks
/// are not told. So the hook is tried first: the pointer is moved one pixel
/// and back, which an installed hook is called for.
pub struct Watchdog {
    stage: Stage,
    /// When to act next.
    due: Instant,
    last: Option<Look>,
    /// Why the hook is about to be installed again.
    reasons: Vec<String>,
    /// Failures in a row.
    streak: u32,
}

impl Default for Watchdog {
    fn default() -> Watchdog {
        // The first install is checked like any other.
        let stage = Stage::Installing { tries: 0, installs: 0 };
        Watchdog { stage, due: Instant::now() + INSTALL, last: None, reasons: Vec::new(), streak: 0 }
    }
}

impl Watchdog {
    /// Something happened after which Windows may have dropped the hook:
    /// install it again once things have settled.
    pub fn unsettled(&mut self, reason: &str) {
        if !self.reasons.iter().any(|r| r == reason) {
            self.reasons.push(reason.to_string());
        }
        self.stage = Stage::Watching;
        self.due = Instant::now() + SETTLE;
    }

    /// Do what is due, and say how long until something is again.
    pub fn poll(&mut self) -> Duration {
        let now = Instant::now();
        if now >= self.due {
            let wait = self.act();
            self.due = now + wait;
        }
        self.due.saturating_duration_since(now)
    }

    fn act(&mut self) -> Duration {
        if SCREEN_OFF.load(Acquire) {
            // Nothing to try, install or start until it is back on; then
            // `unsettled` has the hook put back.
            self.last = None;
            return LOOK_EVERY;
        }
        match self.stage {
            Stage::Watching if !self.reasons.is_empty() => self.install(),
            Stage::Watching => {
                let seen = SEEN_AT.load(Relaxed);
                let pointer = desktop::pointer();
                let last = std::mem::replace(&mut self.last, pointer.map(|p| (p, now())));
                if pointer.is_some_and(|p| moved_unseen(last, p, seen)) {
                    self.stage = Stage::Trial { calls: CALLS.load(Relaxed) };
                    inject(&[mouse_input(MOUSEEVENTF_MOVE, 1, 0), mouse_input(MOUSEEVENTF_MOVE, -1, 0)]);
                    return TRIAL;
                }
                if last.is_some_and(|(_, at)| seen >= at) {
                    self.streak = 0;
                }
                LOOK_EVERY
            }
            Stage::Trial { calls } if CALLS.load(Relaxed) == calls => {
                self.streak = self.streak.saturating_add(1);
                self.reasons.push("Windows had dropped it".into());
                self.install()
            }
            Stage::Trial { .. } => self.rest(),
            Stage::Installing { installs, .. } if INSTALLS.load(Acquire) != installs => {
                if !self.reasons.is_empty() && self.streak <= NOTED {
                    journal::note(&format!("mouse hook installed again: {}", self.reasons.join(", ")));
                }
                self.reasons.clear();
                self.rest()
            }
            Stage::Installing { tries, installs } => {
                self.streak = self.streak.saturating_add(1);
                let hung = TRIES.load(Acquire) == tries;
                if self.streak <= NOTED {
                    journal::note(match hung {
                        true => "the hook thread does not answer; starting another",
                        false => "Windows would not install the mouse hook; trying again",
                    });
                }
                if self.reasons.is_empty() {
                    self.reasons.push("it was missing".into());
                }
                let (tries, calls) = (TRIES.load(Acquire), installs);
                self.stage = Stage::Installing { tries, installs: calls };
                if hung {
                    spawn()
                } else {
                    post(WM_INSTALL)
                }
                // 1, 2, 4… seconds, half a minute at most.
                INSTALL * (1 << self.streak.min(5)).min(30)
            }
        }
    }

    fn install(&mut self) -> Duration {
        self.stage = Stage::Installing { tries: TRIES.load(Acquire), installs: INSTALLS.load(Acquire) };
        post(WM_INSTALL);
        INSTALL
    }

    fn rest(&mut self) -> Duration {
        self.stage = Stage::Watching;
        self.last = None;
        LOOK_EVERY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_the_hook_missed() {
        let last = Some(((100, 100), 1000));
        assert!(moved_unseen(last, (100, 110), 900));
        // Told since the last look; hardly moved; nothing to compare with.
        assert!(!moved_unseen(last, (100, 110), 1000));
        assert!(!moved_unseen(last, (104, 97), 900));
        assert!(!moved_unseen(None, (100, 110), 900));
    }

    #[test]
    fn every_button_gesture_has_its_own_bit() {
        let clicks = Button::ALL.map(ButtonGesture::Click);
        let all = [ButtonGesture::WheelUp, ButtonGesture::WheelDown].into_iter().chain(clicks);
        assert_eq!(
            all.map(gesture_bit).fold((0u8, 0), |(bits, n), b| (bits | b, n + b.count_ones())),
            (0x7F, 7)
        );
    }

    #[test]
    fn messages_name_their_button() {
        assert_eq!(button_of(WM_XBUTTONDOWN, 2 << 16), Some((Button::X2, true)));
        assert_eq!(button_of(WM_XBUTTONUP, 1 << 16), Some((Button::X1, false)));
        assert_eq!(button_of(WM_MOUSEMOVE, 0), None);
    }

    /// One press at a time goes through the statics, so this is one test.
    #[test]
    fn a_press_from_start_to_end() {
        let (tx, rx) = sync_channel(QUEUE_LEN);
        QUEUE.set(tx).unwrap();
        let events = Events(rx);
        let next = || events.next(Some(Duration::ZERO)).map(|e| e.kind);
        let input =
            |msg, time, data| keeps(msg, &MSLLHOOKSTRUCT { time, mouseData: data, ..Default::default() });
        configure(Button::Right, IgnoreKey::None, &[ButtonGesture::WheelUp]);

        // Moves count only while the trigger is held, and are never kept.
        assert!(!input(WM_MOUSEMOVE, 1, 0) && next().is_none());
        assert!(input(WM_RBUTTONDOWN, 2, 0) && !input(WM_MOUSEMOVE, 3, 0));
        // A bound wheel turn is taken, an unbound one is not.
        assert!(input(WM_MOUSEWHEEL, 4, 120 << 16) && !input(WM_MOUSEWHEEL, 4, (-120i32 as u32) << 16));
        assert!(input(WM_RBUTTONUP, 5, 0));
        assert_eq!(
            [next(), next(), next(), next()],
            [Some(Kind::Down), Some(Kind::Move), Some(Kind::Wheel(120)), Some(Kind::Up)]
        );
        // A release whose press was not kept is let through.
        assert!(!input(WM_RBUTTONUP, 6, 0) && next().is_none());

        // An unbound left click cancels; its release is kept with it, and
        // after the engine gave up only the trigger's release still is.
        assert!(input(WM_RBUTTONDOWN, 10, 0) && input(WM_LBUTTONDOWN, 11, 0));
        abandon(10);
        assert!(input(WM_LBUTTONUP, 12, 0) && !input(WM_LBUTTONDOWN, 13, 0) && input(WM_RBUTTONUP, 14, 0));
        assert_eq!(
            [next(), next(), next(), next()],
            [Some(Kind::Down), Some(Kind::Cancel), Some(Kind::Up), None]
        );

        // Down twice: the first press is cancelled.
        input(WM_RBUTTONDOWN, 20, 0);
        input(WM_RBUTTONDOWN, 21, 0);
        assert_eq!([next(), next(), next()], [Some(Kind::Down), Some(Kind::Cancel), Some(Kind::Down)]);
        // Pausing closes the press. What was kept before is kept to its
        // end, and nothing is taken any more.
        assert!(input(WM_LBUTTONDOWN, 22, 0) && next() == Some(Kind::Cancel));
        set_enabled(false);
        assert!(PressWatch::default().is_lost(21));
        assert!(input(WM_LBUTTONUP, 23, 0) && input(WM_RBUTTONUP, 24, 0) && next() == Some(Kind::Up));
        for msg in [WM_RBUTTONDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONUP] {
            assert!(!input(msg, 25, 0) && next().is_none());
        }
        set_enabled(true);

        // Releases that go by unseen, on the lock screen say, do not cost
        // the next press its own.
        assert!(input(WM_RBUTTONDOWN, 26, 0) && input(WM_LBUTTONDOWN, 27, 0));
        abandon(26);
        assert!(!input(WM_LBUTTONDOWN, 28, 0) && !input(WM_LBUTTONUP, 29, 0));
        assert!(input(WM_RBUTTONDOWN, 29, 0) && input(WM_RBUTTONUP, 29, 0));
        while next().is_some() {}

        // The engine asleep: moves are dropped, the release is not.
        assert!(input(WM_RBUTTONDOWN, 30, 0));
        for t in 0..5000 {
            input(WM_MOUSEMOVE, 31 + t, 0);
        }
        assert!(input(WM_RBUTTONUP, 9000, 0));
        let mut kinds = Vec::new();
        while let Some(kind) = next() {
            kinds.push(kind);
        }
        assert_eq!(
            (kinds.len(), kinds[0], *kinds.last().unwrap()),
            (QUEUE_FOR_MOVES + 1, Kind::Down, Kind::Up)
        );

        // Programs' input is left alone, except in a test build.
        let made = MSLLHOOKSTRUCT { flags: LLMHF_INJECTED, dwExtraInfo: OUR_INPUT, ..Default::default() };
        assert!(!keeps(WM_RBUTTONDOWN, &made));
        let other = MSLLHOOKSTRUCT { flags: LLMHF_INJECTED, ..Default::default() };
        assert_eq!(keeps(WM_RBUTTONDOWN, &other), cfg!(feature = "accept-injected"));
    }
}
