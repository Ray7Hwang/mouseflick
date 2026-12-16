//! Following one press of the trigger button, event by event.

use crate::config::Button;
use crate::engine::{Engine, Fired, Outcome, Scope, WindowInfo};
use crate::geometry::Point;
use crate::gesture::ButtonGesture;

/// Wheel travel per notch; one wheel gesture runs per notch.
const WHEEL_NOTCH: i32 = 120;

/// The longest trail kept, in points. A mouse reports up to 8,000 a second;
/// past this, every other point is dropped, which does not change the shape.
const MAX_TRAIL: usize = 16 * 1024;

/// How a press ended.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// Something was drawn, or it was a click.
    Released(Outcome),
    /// It was used for button gestures; its release means nothing more.
    Consumed,
    /// Given up; `drawing` if a gesture was half drawn.
    Cancelled { drawing: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    /// Held, and a plain click if it were released now.
    Held,
    Drawing,
    /// A button gesture ran.
    Consumed,
}

/// The state of the trigger button, and the trail since it went down.
pub struct Press {
    engine: Engine,
    state: State,
    trail: Vec<Point>,
    /// The window the trigger went down in.
    window: WindowInfo,
    scope: Scope,
    /// Wheel travel not yet turned into a gesture: high-resolution wheels
    /// report fractions of a notch.
    wheel: i32,
}

impl Press {
    pub fn new(engine: Engine) -> Press {
        Press {
            engine,
            state: State::Idle,
            trail: Vec::new(),
            window: WindowInfo::default(),
            scope: Scope::global(),
            wheel: 0,
        }
    }

    /// The trail of this press, or of the last one once it is over.
    pub fn trail(&self) -> &[Point] {
        &self.trail
    }

    /// Use another engine (the config changed). A press under way goes on
    /// with it, so a reload never loses a click.
    pub fn set_engine(&mut self, engine: Engine) {
        self.scope = engine.scope(&self.window);
        self.engine = engine;
    }

    /// Whether the answer of [`Press::begin`] for a window may change during
    /// its life, as it goes by window titles.
    pub fn depends_on_title(&self) -> bool {
        self.engine.apps().depends_on_title()
    }

    /// Whether a press is being followed.
    pub fn is_open(&self) -> bool {
        self.state != State::Idle
    }

    /// Whether the press, if released now, would be a plain click.
    pub fn is_click_so_far(&self) -> bool {
        self.state == State::Held
    }

    /// Whether a gesture is being drawn.
    pub fn is_drawing(&self) -> bool {
        self.state == State::Drawing
    }

    /// The trigger went down in `window`. Returns `false`, and follows
    /// nothing, if gestures are off there.
    pub fn begin(&mut self, at: Point, window: WindowInfo) -> bool {
        self.scope = self.engine.scope(&window);
        if !self.scope.capture {
            self.state = State::Idle;
            return false;
        }
        self.state = State::Held;
        self.window = window;
        self.wheel = 0;
        self.trail.clear();
        self.trail.push(at);
        true
    }

    /// The pointer moved. Returns whether a gesture is being drawn.
    pub fn moved(&mut self, to: Point) -> bool {
        if self.is_open() {
            self.push(to);
            if self.state == State::Held && self.trail[0].distance(to) >= self.engine.move_threshold_px() {
                self.state = State::Drawing;
            }
        }
        self.is_drawing()
    }

    /// The wheel turned: one gesture per whole notch.
    pub fn wheel(&mut self, delta: i16) -> Vec<Fired> {
        let mut fired = Vec::new();
        if !self.is_open() {
            return fired;
        }
        self.state = State::Consumed;
        let delta = i32::from(delta);
        // Turning back discards travel in the old direction.
        if self.wheel.signum() == -delta.signum() {
            self.wheel = 0;
        }
        self.wheel += delta;
        while self.wheel.abs() >= WHEEL_NOTCH {
            let up = self.wheel > 0;
            let gesture = if up { ButtonGesture::WheelUp } else { ButtonGesture::WheelDown };
            fired.extend(self.engine.button(gesture, &self.scope));
            self.wheel -= WHEEL_NOTCH * self.wheel.signum();
        }
        fired
    }

    /// Another button went down.
    pub fn click(&mut self, button: Button) -> Option<Fired> {
        if !self.is_open() {
            return None;
        }
        self.state = State::Consumed;
        self.engine.button(ButtonGesture::Click(button), &self.scope)
    }

    /// Give the press up: its release will do nothing.
    pub fn cancel(&mut self) -> Option<End> {
        let drawing = self.is_drawing();
        (std::mem::replace(&mut self.state, State::Idle) != State::Idle).then_some(End::Cancelled { drawing })
    }

    /// The trigger came up. `None` if no press was open.
    pub fn release(&mut self, at: Point) -> Option<End> {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => None,
            State::Consumed => Some(End::Consumed),
            State::Held | State::Drawing => {
                self.push(at);
                Some(End::Released(self.engine.evaluate(&self.trail, &self.scope)))
            }
        }
    }

    fn push(&mut self, p: Point) {
        if self.trail.len() >= MAX_TRAIL {
            let mut keep = false;
            self.trail.retain(|_| {
                keep = !keep;
                keep
            });
        }
        self.trail.push(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::i18n::Language;

    fn press() -> Press {
        let mut press = Press::new(Engine::new(&Config::starter(Language::English)));
        assert!(press.begin(Point::new(100.0, 100.0), WindowInfo::default()));
        press
    }

    fn action(end: Option<End>) -> String {
        match end {
            Some(End::Released(Outcome::Matched(fired))) => fired.action,
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn a_click_stays_a_click() {
        let mut p = press();
        assert!(!p.moved(Point::new(103.0, 102.0)) && p.is_click_so_far());
        assert_eq!(p.release(Point::new(103.0, 102.0)), Some(End::Released(Outcome::Click)));
        assert_eq!(p.release(Point::default()), None);
    }

    #[test]
    fn drawing_up_copies() {
        let mut p = press();
        for i in 1..50 {
            assert_eq!(p.moved(Point::new(100.0, 100.0 - f64::from(i) * 4.0)), i >= 3);
        }
        assert_eq!(action(p.release(Point::new(100.0, -100.0))), "Copy");
    }

    #[test]
    fn the_wheel_runs_once_per_notch() {
        let mut p = press();
        assert!(p.wheel(60).is_empty());
        assert_eq!(p.wheel(60).len(), 1);
        assert_eq!(p.wheel(240).len(), 2);
        // Turning back starts over.
        p.wheel(100);
        assert!(p.wheel(-100).is_empty());
        assert_eq!(p.wheel(-20)[0].action, "Page down");
        assert_eq!(p.release(Point::default()), Some(End::Consumed));
    }

    #[test]
    fn a_cancelled_press_does_nothing() {
        let mut p = press();
        p.moved(Point::new(100.0, 0.0));
        assert_eq!(p.cancel(), Some(End::Cancelled { drawing: true }));
        assert_eq!((p.cancel(), p.release(Point::default())), (None, None));
        assert!(p.wheel(120).is_empty() && p.click(Button::Left).is_none());
    }

    #[test]
    fn an_endless_press_takes_bounded_memory() {
        let mut p = press();
        for i in 0..200_000 {
            p.moved(Point::new(100.0, 100.0 - f64::from(i) * 0.01));
        }
        assert!(p.trail().len() <= MAX_TRAIL);
        assert_eq!(p.trail()[0], Point::new(100.0, 100.0));
        assert_eq!(action(p.release(Point::new(100.0, -1900.0))), "Copy");
    }
}
