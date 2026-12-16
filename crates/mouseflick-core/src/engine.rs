//! From a trail to an action.
//!
//! [`Engine`] is a compiled [`Config`]: which applications a window belongs
//! to, the gestures in use there, and the actions bound to them. A drawn
//! stroke is first *recognized* as one of the gestures in use over the
//! window, then the action is *looked up*: the matching applications in
//! config order, then the global actions.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::command::Command;
use crate::config::{Action, Config, IdKind};
use crate::direction::Direction;
use crate::fit::{CLEAN_COST, Fit, Stroke};
use crate::geometry::{Point, reach, trim_ends};
use crate::gesture::{self, ButtonGesture, HOOK_PX, Shape};
use crate::glob::Pattern;
use crate::letters::{self, CONFIDENT, DECISIVE, Template};
use crate::strokeit::{self, Library};
use crate::tolerance::Tolerance;

/// What identifies a window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowInfo {
    /// Executable file name, e.g. `firefox.exe`.
    pub exe: String,
    pub class: String,
    pub title: String,
}

/// A compiled identifier value.
#[derive(Debug)]
enum Text {
    /// Lowercase; compared whole, ignoring case.
    Plain(String),
    Pattern(Pattern),
}

impl Text {
    fn matches(&self, s: &str) -> bool {
        match self {
            Text::Plain(p) => s.chars().flat_map(char::to_lowercase).eq(p.chars()),
            Text::Pattern(p) => p.matches(s),
        }
    }
}

#[derive(Debug)]
struct AppRule {
    ids: Vec<(IdKind, Text)>,
    exclude: bool,
    use_defaults: bool,
}

impl AppRule {
    fn matches(&self, w: &WindowInfo) -> bool {
        self.ids.iter().any(|(kind, text)| {
            text.matches(match kind {
                IdKind::Exe => &w.exe,
                IdKind::Class => &w.class,
                IdKind::Title => &w.title,
            })
        })
    }
}

/// Which applications a window belongs to, and whether gestures work there.
#[derive(Debug)]
pub struct Apps {
    rules: Vec<AppRule>,
    exclusive: bool,
}

/// The applications a window belongs to, and what follows from that.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scope {
    /// Indices into `Config::apps`, in order.
    pub apps: Vec<usize>,
    /// Global actions apply too.
    pub defaults: bool,
    /// Gestures are on in this window.
    pub capture: bool,
}

impl Scope {
    /// Outside any application: just the global actions.
    pub fn global() -> Scope {
        Scope { apps: Vec::new(), defaults: true, capture: true }
    }
}

impl Apps {
    pub fn new(config: &Config) -> Apps {
        let rules = config.apps.iter().map(|app| AppRule {
            ids: app
                .matchers
                .iter()
                .filter(|id| !id.value.is_empty())
                .map(|id| {
                    let text = match id.pattern {
                        true => Text::Pattern(Pattern::new(&id.value)),
                        false => Text::Plain(id.value.to_lowercase()),
                    };
                    (id.kind, text)
                })
                .collect(),
            exclude: app.exclude,
            use_defaults: app.use_defaults,
        });
        Apps { rules: rules.collect(), exclusive: config.preferences.exclusive }
    }

    /// Whether gestures can be off anywhere, so that a window has to be
    /// identified before a press in it is taken.
    pub fn can_refuse(&self) -> bool {
        self.exclusive || self.rules.iter().any(|r| r.exclude)
    }

    /// Whether the answer for a window depends on its title, which changes
    /// during its life (its class and executable do not).
    pub fn depends_on_title(&self) -> bool {
        self.rules
            .iter()
            .filter(|r| r.exclude || self.exclusive)
            .any(|r| r.ids.iter().any(|(kind, _)| *kind == IdKind::Title))
    }

    /// The scope of a window. Gestures are off if any matching application
    /// excludes them, or in exclusive mode if none matches.
    pub fn scope(&self, w: &WindowInfo) -> Scope {
        let apps: Vec<usize> = (0..self.rules.len()).filter(|&i| self.rules[i].matches(w)).collect();
        let excluded = apps.iter().any(|&i| self.rules[i].exclude);
        Scope {
            capture: !excluded && !(self.exclusive && apps.is_empty()),
            defaults: apps.iter().all(|&i| self.rules[i].use_defaults),
            apps,
        }
    }
}

/// An action ready to run.
#[derive(Debug, Clone, PartialEq)]
pub struct Fired {
    /// The gesture that was made, by its canonical name.
    pub gesture: String,
    /// The action's name.
    pub action: String,
    /// Possibly none: the action only blocks a global one.
    pub commands: Arc<[Command]>,
}

/// What a trail turned out to be.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// A gesture in use here.
    Matched(Fired),
    /// A gesture was drawn, but none in use here; how it reads.
    Unrecognized(String),
    /// The pointer never left the click zone: a plain click.
    Click,
}

/// An enabled action, compiled.
struct Bound {
    name: String,
    /// Gesture keys, aliases resolved.
    gestures: Vec<String>,
    commands: Arc<[Command]>,
}

/// A gesture in use.
struct Entry {
    /// For comparing.
    key: String,
    /// For display and logs.
    name: String,
    shape: Shape,
}

/// A compiled config, ready to match against.
pub struct Engine {
    move_threshold_px: f64,
    tolerance: Tolerance,
    apps: Arc<Apps>,
    global: Vec<Bound>,
    per_app: Vec<Vec<Bound>>,
    gestures: Vec<Rc<Entry>>,
    /// StrokeIt codes from the gesture library, if it has any.
    library: Option<Library>,
    /// The gestures in use by scope, worked out as scopes turn up.
    in_scope: RefCell<HashMap<Scope, Rc<[Rc<Entry>]>>>,
}

impl Engine {
    /// Compile a config. A gesture nothing can recognize is ignored (see
    /// [`Engine::unknown`]); a bad entry never breaks the rest.
    pub fn new(config: &Config) -> Engine {
        let aliases = Aliases::new(config);
        let bind = |actions: &[Action]| -> Vec<Bound> {
            let enabled = actions.iter().filter(|a| a.enabled);
            enabled
                .map(|a| Bound {
                    name: a.name.clone(),
                    gestures: a.gestures.iter().map(|g| gesture::key(aliases.target(g))).collect(),
                    commands: a.commands.as_slice().into(),
                })
                .collect()
        };
        let apps_in_use =
            || config.apps.iter().map(|app| if app.exclude { &[][..] } else { &app.actions[..] });

        let mut gestures: Vec<Rc<Entry>> = Vec::new();
        let in_use =
            std::iter::once(&config.actions[..]).chain(apps_in_use()).flatten().filter(|a| a.enabled);
        for name in in_use.flat_map(|a| &a.gestures) {
            let target = aliases.target(name);
            let key = gesture::key(target);
            if gestures.iter().any(|g| g.key == key) {
                continue;
            }
            let samples: Vec<Vec<Point>> = config
                .gestures
                .iter()
                .rfind(|g| g.enabled && gesture::key(&g.name) == key)
                .map(|g| g.samples.iter().map(|s| s.iter().map(|&p| p.into()).collect()).collect())
                .unwrap_or_default();
            let shape = Shape::of(target, &samples);
            gestures.push(Rc::new(Entry { key, name: gesture::canonical(target), shape }));
        }
        Engine {
            move_threshold_px: config.preferences.move_threshold_px,
            tolerance: Tolerance::of(config.preferences.recognizer),
            apps: Arc::new(Apps::new(config)),
            global: bind(&config.actions),
            per_app: apps_in_use().map(bind).collect(),
            gestures,
            library: Library::from_config(config),
            in_scope: RefCell::default(),
        }
    }

    pub fn move_threshold_px(&self) -> f64 {
        self.move_threshold_px
    }

    /// The application matcher, to share with the hook.
    pub fn apps(&self) -> Arc<Apps> {
        Arc::clone(&self.apps)
    }

    pub fn scope(&self, window: &WindowInfo) -> Scope {
        self.apps.scope(window)
    }

    /// Gestures bound to an action that no shape is known for.
    pub fn unknown(&self) -> impl Iterator<Item = &str> {
        self.gestures.iter().filter(|g| !g.shape.is_known()).map(|g| g.name.as_str())
    }

    /// The actions in a scope: the applications' in order, then the global.
    fn actions(&self, scope: &Scope) -> impl Iterator<Item = &Bound> {
        let apps = scope.apps.iter().filter_map(|&i| self.per_app.get(i)).flatten();
        apps.chain(self.global.iter().filter(|_| scope.defaults))
    }

    /// Every gesture an action in `scope` is bound to, in that order.
    fn gestures_in(&self, scope: &Scope) -> Rc<[Rc<Entry>]> {
        if let Some(found) = self.in_scope.borrow().get(scope) {
            return Rc::clone(found);
        }
        let mut entries: Vec<Rc<Entry>> = Vec::new();
        for key in self.actions(scope).flat_map(|b| &b.gestures) {
            if !entries.iter().any(|e| e.key == *key)
                && let Some(entry) = self.gestures.iter().find(|e| e.key == *key)
            {
                entries.push(Rc::clone(entry));
            }
        }
        let entries: Rc<[Rc<Entry>]> = entries.into();
        self.in_scope.borrow_mut().insert(scope.clone(), Rc::clone(&entries));
        entries
    }

    /// The action bound to a gesture in `scope`.
    fn lookup(&self, key: &str, name: &str, scope: &Scope) -> Option<Fired> {
        let bound = self.actions(scope).find(|b| b.gestures.iter().any(|g| g == key))?;
        Some(Fired {
            gesture: name.into(),
            action: bound.name.clone(),
            commands: Arc::clone(&bound.commands),
        })
    }

    /// The action bound to a button gesture in `scope`.
    pub fn button(&self, gesture: ButtonGesture, scope: &Scope) -> Option<Fired> {
        let entries = self.gestures_in(scope);
        let entry = entries.iter().find(|e| matches!(e.shape, Shape::Button(b) if b == gesture))?;
        self.lookup(&entry.key, &entry.name, scope)
    }

    /// Recognize a trail drawn in `scope` and find its action.
    ///
    /// A trail that never strays `move_threshold_px` from its start is a
    /// click. Otherwise the stroke goes to the gesture in use it resembles
    /// most, the jerks at its ends ignored, if it is within the
    /// [`Tolerance`]:
    /// 1. a letter drawn clearly ([`CONFIDENT`]), unless a direction
    ///    sequence fits cleanly too ([`CLEAN_COST`]), when only a letter
    ///    drawn unmistakably ([`DECISIVE`]) still wins;
    /// 2. the direction sequence it fits best;
    /// 3. the closest letter the mode accepts.
    ///
    /// A stroke that goes out and comes back is a retraced line or a letter
    /// by the angle it opens, never both, and neither in between: what it is
    /// does not depend on which of the two happens to be bound.
    ///
    /// A gesture the library knows only by StrokeIt codes is recognized
    /// first, by the stroke's exact code.
    pub fn evaluate(&self, points: &[Point], scope: &Scope) -> Outcome {
        if reach(points) < self.move_threshold_px {
            return Outcome::Click;
        }
        let trail = trim_ends(points, HOOK_PX);
        let Some(stroke) = Stroke::new(&trail) else { return Outcome::Click };
        match self.by_code(points, scope).or_else(|| self.closest(&trail, &stroke, scope)) {
            Some(fired) => Outcome::Matched(fired),
            None => Outcome::Unrecognized(gesture::directions_name(&stroke.read())),
        }
    }

    /// The gesture with exactly the stroke's StrokeIt code, if codes are the
    /// only way to tell it.
    fn by_code(&self, points: &[Point], scope: &Scope) -> Option<Fired> {
        // StrokeIt reads the raw trail, jerks included.
        let name = self.library.as_ref()?.recognize(&strokeit::encode(&whole_pixels(points)))?;
        let key = gesture::key(name);
        if self.gestures.iter().any(|g| g.key == key && g.shape.is_known()) {
            return None;
        }
        self.lookup(&key, name, scope)
    }

    /// The gesture in use that the stroke resembles most, with its action.
    fn closest(&self, trail: &[Point], stroke: &Stroke, scope: &Scope) -> Option<Fired> {
        let entries = self.gestures_in(scope);
        let letter = self.closest_letter(trail, stroke, &entries);
        let line = self.closest_line(stroke, &entries);
        let entry = match (letter, line) {
            (Some((letter, _)), None) => letter,
            (Some((letter, score)), Some((_, fit)))
                if score >= CONFIDENT && (score >= DECISIVE || fit.cost > CLEAN_COST) =>
            {
                letter
            }
            (_, Some((line, _))) => line,
            (None, None) => return None,
        };
        self.lookup(&entry.key, &entry.name, scope)
    }

    /// The closest letter or recorded shape the mode accepts. Stretched to a
    /// square, a line drawn there and back scores as well as a V, so a
    /// stroke that comes back without opening wide enough gets no letter.
    fn closest_letter<'a>(
        &self,
        trail: &[Point],
        stroke: &Stroke,
        entries: &'a [Rc<Entry>],
    ) -> Option<(&'a Entry, f64)> {
        let candidates = || {
            entries.iter().flat_map(|e| {
                let templates: &[Template] = if let Shape::Letter(t) = &e.shape { t } else { &[] };
                templates.iter().map(move |t| (&**e, t))
            })
        };
        if candidates().next().is_none() || !self.tolerance.may_be_letter(stroke.fold()) {
            return None;
        }
        let (i, score) = letters::best_match(trail, candidates().map(|(_, t)| t), self.tolerance.letter)?;
        Some((candidates().nth(i)?.0, score))
    }

    /// The direction sequence the stroke fits best, if it fits it well
    /// enough. A stroke too rough for the gesture it resembles most is
    /// nothing: it does not fall to the next best, which is how a line with
    /// a flick at its end would turn into a corner. A sequence that turns
    /// straight back where the stroke opens too wide is no candidate at all.
    fn closest_line<'a>(&self, stroke: &Stroke, entries: &'a [Rc<Entry>]) -> Option<(&'a Entry, Fit)> {
        let dirs = |e: &'a Entry| -> Option<&'a [Direction]> {
            if let Shape::Directions(d) = &e.shape { Some(d) } else { None }
        };
        entries
            .iter()
            .filter_map(|e| Some((&**e, stroke.fit(dirs(e)?)?)))
            .filter(|(_, fit)| fit.opening <= self.tolerance.retrace)
            .min_by(|a, b| a.1.rank.total_cmp(&b.1.rank))
            .filter(|(_, fit)| self.tolerance.accepts(fit))
    }
}

/// A trail in whole pixels, as StrokeIt saw it.
pub(crate) fn whole_pixels(points: &[Point]) -> Vec<(i32, i32)> {
    points.iter().map(|p| (p.x.round() as i32, p.y.round() as i32)).collect()
}

/// The aliases in the gesture library.
struct Aliases<'a>(HashMap<String, &'a str>);

impl<'a> Aliases<'a> {
    fn new(config: &'a Config) -> Aliases<'a> {
        let direct =
            config.gestures.iter().filter_map(|g| Some((gesture::key(&g.name), g.alias.as_deref()?)));
        Aliases(direct.collect())
    }

    /// The gesture `name` stands for, following chains; a cycle stops where
    /// it would repeat.
    fn target<'b>(&self, name: &'b str) -> &'b str
    where
        'a: 'b,
    {
        let mut seen = vec![gesture::key(name)];
        let mut target = name;
        while let Some(&next) = self.0.get(&gesture::key(target)) {
            let key = gesture::key(next);
            target = next;
            if seen.contains(&key) {
                break;
            }
            seen.push(key);
        }
        target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{App, GestureDef, Identifier, Strictness};
    use crate::testing::path;

    fn action(name: &str, gesture: &str) -> Action {
        Action::new(name, gesture, vec![Command::Browser])
    }

    fn config(gestures: &[&str]) -> Config {
        Config { actions: gestures.iter().map(|g| action(g, g)).collect(), ..Config::default() }
    }

    fn window(exe: &str) -> WindowInfo {
        WindowInfo { exe: exe.into(), ..WindowInfo::default() }
    }

    fn name(outcome: &Outcome) -> &str {
        match outcome {
            Outcome::Matched(f) => &f.action,
            Outcome::Unrecognized(_) => "?",
            Outcome::Click => "click",
        }
    }

    const UP: &[(f64, f64)] = &[(0.0, 0.0), (0.0, -200.0)];
    const UP_RIGHT: &[(f64, f64)] = &[(0.0, 0.0), (0.0, -200.0), (200.0, -200.0)];

    #[test]
    fn strokes_find_their_action() {
        let engine = Engine::new(&config(&["Up", "Up-Right", "Down-Up", "V", "WHEEL_UP"]));
        let run = |corners: &[(f64, f64)]| engine.evaluate(&path(corners), &Scope::global());
        assert_eq!(name(&run(UP)), "Up");
        assert_eq!(name(&run(UP_RIGHT)), "Up-Right");
        assert_eq!(name(&run(&[(0.0, 0.0), (3.0, 3.0)])), "click");
        assert_eq!(run(&[(0.0, 0.0), (200.0, 0.0)]), Outcome::Unrecognized("Right".into()));
        // Down and back: a retraced line or a V by how wide it opens, and
        // neither in between.
        let vee = |width: f64| run(&[(0.0, 0.0), (width / 2.0, 300.0), (width, 0.0)]);
        assert_eq!(name(&vee(30.0)), "Down-Up");
        assert_eq!(name(&vee(108.0)), "?");
        assert_eq!(name(&vee(240.0)), "V");
        assert_eq!(engine.button(ButtonGesture::WheelUp, &Scope::global()).unwrap().action, "WHEEL_UP");
        assert_eq!(engine.button(ButtonGesture::WheelDown, &Scope::global()), None);
    }

    #[test]
    fn applications_come_before_global_actions() {
        let mut cfg = config(&["Up", "Up-Right"]);
        let mut app = App::new("Editor", vec![Identifier::exe("Edit.exe")]);
        app.actions = vec![action("In the editor", "Up")];
        let mut off = App::new("Remote", vec![Identifier::exe("mstsc.exe")]);
        off.exclude = true;
        cfg.apps = vec![app, off];
        let engine = Engine::new(&cfg);
        let run =
            |exe: &str, corners: &[(f64, f64)]| engine.evaluate(&path(corners), &engine.scope(&window(exe)));
        assert_eq!(name(&run("edit.EXE", UP)), "In the editor");
        assert_eq!(name(&run("edit.exe", UP_RIGHT)), "Up-Right");
        assert_eq!(name(&run("other.exe", UP)), "Up");
        assert!(!engine.scope(&window("mstsc.exe")).capture && engine.apps().can_refuse());
        assert!(!engine.apps().depends_on_title());

        cfg.apps[0].use_defaults = false;
        let engine = Engine::new(&cfg);
        assert_eq!(name(&engine.evaluate(&path(UP_RIGHT), &engine.scope(&window("edit.exe")))), "?");

        cfg.preferences.exclusive = true;
        let apps = Apps::new(&cfg);
        assert!(apps.scope(&window("edit.exe")).capture && !apps.scope(&window("other.exe")).capture);
    }

    #[test]
    fn disabled_actions_and_empty_identifiers_count_for_nothing() {
        let mut cfg = config(&["Up"]);
        cfg.actions[0].enabled = false;
        cfg.apps = vec![App::new("New", vec![Identifier::exe("")])];
        let engine = Engine::new(&cfg);
        assert_eq!(engine.scope(&WindowInfo::default()), Scope::global());
        assert_eq!(name(&engine.evaluate(&path(UP), &Scope::global())), "?");
    }

    #[test]
    fn aliases_samples_and_codes() {
        let mut cfg = config(&["Swipe", "Loop", "Zigzag", "Nothing"]);
        let zigzag =
            path(&[(0.0, 0.0), (40.0, 150.0), (80.0, 0.0), (120.0, 150.0), (160.0, 0.0), (200.0, 150.0)]);
        let sample = zigzag.iter().map(|p| [p.x as i32, p.y as i32]).collect();
        cfg.gestures = vec![
            GestureDef { alias: Some("Flick".into()), ..GestureDef::new("Swipe") },
            GestureDef { alias: Some("Up".into()), ..GestureDef::new("Flick") },
            GestureDef { alias: Some("Loop".into()), ..GestureDef::new("Loop") },
            GestureDef { samples: vec![sample], ..GestureDef::new("Zigzag") },
        ];
        let engine = Engine::new(&cfg);
        assert_eq!(name(&engine.evaluate(&path(UP), &Scope::global())), "Swipe");
        assert_eq!(name(&engine.evaluate(&zigzag, &Scope::global())), "Zigzag");
        assert_eq!(engine.unknown().collect::<Vec<_>>(), ["Loop", "Nothing"]);

        // Known only by its code.
        cfg.gestures.push(GestureDef { codes: vec!["456".into()], ..GestureDef::new("Nothing") });
        let engine = Engine::new(&cfg);
        let right = path(&[(0.0, 0.0), (300.0, 0.0)]);
        assert_eq!(name(&engine.evaluate(&right, &Scope::global())), "Nothing");
    }

    #[test]
    fn strictness_matters() {
        let mut cfg = config(&["Up"]);
        let tilted = path(&[(0.0, 0.0), (95.0, -200.0)]);
        assert_eq!(name(&Engine::new(&cfg).evaluate(&tilted, &Scope::global())), "Up");
        cfg.preferences.recognizer = Strictness::Strict;
        assert_eq!(name(&Engine::new(&cfg).evaluate(&tilted, &Scope::global())), "?");
    }
}
