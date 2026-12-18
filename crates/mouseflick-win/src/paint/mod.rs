//! Everything drawn over the desktop: the gesture trail and text.
//!
//! One thread owns both windows and sleeps until there is something to draw.
//! Callers only put an instruction in a list and return. The thread takes
//! all there is, draws it, shows it once and waits for the next frame of the
//! screen, so a fast mouse costs no more than a slow one.

mod card;
mod surface;
mod trail;

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use mouseflick_core::command::{Osd, Rgb};
use mouseflick_core::geometry::Point;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    QS_ALLINPUT,
};

pub use card::{text_size_percent, watch_text_size};

use crate::journal;
use crate::signal::{Signal, millis};
use card::Place;
use surface::Layer;
use trail::Trail;

/// How long the trail and text take to fade.
const FADE: Duration = Duration::from_millis(200);
/// How long an action's name stays before it does.
const NAME: Duration = Duration::from_millis(700);

/// `unseen` below keeps the trail or a name out of screenshots and screen
/// recordings. A gesture may take a screenshot while they are still on the
/// screen; kept out, they need not hurry away.
enum Job {
    Begin(Point, Rgb, u32, bool),
    Point(Point),
    End,
    Name(String, i32, i32, bool),
    Text(Osd),
}

struct Painter {
    jobs: Mutex<Vec<Job>>,
    signal: Signal,
}

/// More than come in during any pause of a thread that works.
const MOST_JOBS: usize = 4096;

static PAINTER: OnceLock<Painter> = OnceLock::new();

/// Start the painting thread.
pub fn start() {
    let Ok(signal) = Signal::new() else { return };
    if PAINTER.set(Painter { jobs: Mutex::default(), signal }).is_err() {
        return;
    }
    let started = std::thread::Builder::new().name("paint".into()).spawn(|| {
        let mut noted = false;
        loop {
            match std::panic::catch_unwind(paint) {
                Ok(Err(e)) => {
                    if !std::mem::replace(&mut noted, true) {
                        journal::note(&format!("nothing can be drawn on the screen: {e}"));
                    }
                    std::thread::sleep(Duration::from_secs(30));
                }
                Ok(Ok(())) => return,
                Err(_) => journal::note("the painting thread was started again"),
            }
        }
    });
    if let Err(e) = started {
        journal::note(&format!("could not start the painting thread: {e}"));
    }
}

fn add(job: Job) {
    let Some(painter) = PAINTER.get() else { return };
    let mut jobs = painter.jobs.lock().unwrap_or_else(PoisonError::into_inner);
    // Nobody sees to them: the thread hangs, or cannot draw.
    if jobs.len() >= MOST_JOBS {
        return;
    }
    jobs.push(job);
    if jobs.len() == 1 {
        painter.signal.raise();
    }
}

/// Start a trail at a point. `width` is in pixels at 100 % scaling.
pub fn begin_trail(at: Point, color: Rgb, width: u32, unseen: bool) {
    add(Job::Begin(at, color, width, unseen));
}

pub fn extend_trail(to: Point) {
    add(Job::Point(to));
}

/// End the trail: it fades away.
pub fn end_trail() {
    add(Job::End);
}

/// Show the name of an action beside a point for a moment.
pub fn name(name: &str, x: i32, y: i32, unseen: bool) {
    add(Job::Name(name.to_string(), x, y, unseen));
}

/// Show text, in place of any shown.
pub fn text(osd: &Osd) {
    add(Job::Text(osd.clone()));
}

/// Something that stays, then fades.
#[derive(Default)]
struct Fading {
    /// When it starts to fade.
    since: Option<Instant>,
}

/// What to do with something fading, now.
enum Fade {
    Nothing,
    Wait(Duration),
    Opacity(u8),
    Gone,
}

impl Fading {
    fn step(&mut self, now: Instant) -> Fade {
        let Some(since) = self.since else { return Fade::Nothing };
        if now < since {
            return Fade::Wait(since - now);
        }
        let t = (now - since).as_secs_f32() / FADE.as_secs_f32();
        if t >= 1.0 {
            self.since = None;
            return Fade::Gone;
        }
        // Slow at both ends.
        Fade::Opacity(((1.0 - t * t * (3.0 - 2.0 * t)) * 255.0) as u8)
    }
}

fn paint() -> windows::core::Result<()> {
    let Some(painter) = PAINTER.get() else { return Ok(()) };
    let mut trail = Trail::new()?;
    let mut card = Layer::new()?;
    let (mut trail_fade, mut card_fade) = (Fading::default(), Fading::default());
    let mut jobs = Vec::new();
    // Before Windows 10 2004 nothing can be kept out of screenshots; said once.
    let mut told = false;
    let mut keep_out = |done: windows::core::Result<()>| {
        if let Err(e) = done
            && !std::mem::replace(&mut told, true)
        {
            journal::note(&format!("the trail and names may show in screenshots: {e}"));
        }
    };
    loop {
        std::mem::swap(&mut jobs, &mut *painter.jobs.lock().unwrap_or_else(PoisonError::into_inner));
        let drew = !jobs.is_empty();
        for job in jobs.drain(..) {
            let text = match job {
                Job::Begin(at, color, width, unseen) => {
                    keep_out(trail.keep_out_of_pictures(unseen));
                    trail.begin(at, color, width);
                    trail_fade.since = None;
                    None
                }
                Job::Point(to) => {
                    trail.point(to);
                    None
                }
                Job::End => {
                    trail.finish();
                    trail_fade.since = Some(Instant::now());
                    None
                }
                Job::Name(text, x, y, unseen) => {
                    let color = Rgb(0xF2, 0xF5, 0xF8);
                    let name = Osd { text, size: 11, color, ..Osd::default() };
                    Some((name, Place::Near(x, y), NAME, unseen))
                }
                // Text a command asked for shows like anything else.
                Job::Text(osd) => {
                    let stay = Duration::from_millis(osd.duration_ms.into());
                    Some((osd, Place::Screen, stay, false))
                }
            };
            if let Some((osd, place, stay, unseen)) = text {
                keep_out(card.keep_out_of_pictures(unseen));
                match card::show(&mut card, &osd, place) {
                    Ok(()) => card_fade.since = Some(Instant::now() + stay),
                    Err(e) => journal::note(&format!("could not show a text: {e}")),
                }
            }
        }
        // A long gesture should not keep its memory for good.
        jobs.shrink_to(64);
        trail.flush();

        let now = Instant::now();
        let mut wait: Option<Duration> = None;
        let mut within = |t: Duration| wait = Some(wait.map_or(t, |w| w.min(t)));
        match trail_fade.step(now) {
            Fade::Nothing => {}
            Fade::Wait(t) => within(t),
            Fade::Opacity(o) => {
                trail.fade(o);
                within(Duration::ZERO);
            }
            Fade::Gone => trail.clear(),
        }
        match card_fade.step(now) {
            Fade::Nothing => {}
            Fade::Wait(t) => within(t),
            Fade::Opacity(o) => {
                card.update(None, o);
                within(Duration::ZERO);
            }
            Fade::Gone => card.hide(),
        }
        if drew || wait == Some(Duration::ZERO) {
            // Until the next frame. Where there is none to wait for (a
            // remote session, the screen off), this must not spin.
            // SAFETY: no preconditions.
            if unsafe { DwmFlush() }.is_err() || now.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        sleep(&painter.signal, wait);
    }
}

/// Sleep until there are jobs, or for so long, seeing to the windows'
/// messages meanwhile.
fn sleep(signal: &Signal, timeout: Option<Duration>) {
    let mut msg = MSG::default();
    // SAFETY: a wait on our own event, and a plain message loop.
    unsafe {
        MsgWaitForMultipleObjectsEx(
            Some(&[signal.handle()]),
            millis(timeout),
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fading_goes_from_solid_to_gone() {
        let start = Instant::now();
        let mut fading = Fading { since: Some(start + NAME) };
        assert!(matches!(fading.step(start), Fade::Wait(t) if t == NAME));
        assert!(matches!(fading.step(start + NAME), Fade::Opacity(255)));
        let Fade::Opacity(half) = fading.step(start + NAME + FADE / 2) else { panic!() };
        assert!((120..=135).contains(&half));
        assert!(matches!(fading.step(start + NAME + FADE), Fade::Gone));
        assert!(matches!(fading.step(start + NAME + FADE), Fade::Nothing));
    }
}
