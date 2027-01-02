//! Telling what a drawn stroke is, teaching gestures, and picturing them.

use crate::command::is_default;
use crate::config::{Config, GestureDef};
use crate::engine::whole_pixels;
use crate::fit::{CLEAN_COST, Stroke};
use crate::geometry::{Point, reach, trim_ends};
use crate::gesture::{self, ButtonGesture, HOOK_PX, Shape};
use crate::letters::{self, CONFIDENT, DECISIVE, Template};
use crate::strokeit::{self, Code, Library, Transform};
use crate::tolerance::Tolerance;

/// The likeliest name for a stroke, against everything `config` knows: the
/// gesture library's codes, the letters and recorded gestures, or else the
/// directions it reads as. `None` for a click.
pub fn identify(config: &Config, points: &[Point]) -> Option<String> {
    let library = Library::from_config(config);
    if let Some(name) =
        library.as_ref().and_then(|lib| lib.recognize(&strokeit::encode(&whole_pixels(points))))
    {
        return Some(name.to_string());
    }
    if reach(points) < config.preferences.move_threshold_px {
        return None;
    }
    let trail = trim_ends(points, HOOK_PX);
    let stroke = Stroke::new(&trail)?;
    let tolerance = Tolerance::of(config.preferences.recognizer);
    let legs = stroke.read();
    let directions = gesture::directions_name(&legs);
    // `Right-Up` resembles a J; drawn cleanly, a corner is what it is.
    let corner = legs.len() <= 2
        && !legs.iter().any(|d| d.is_diagonal())
        && stroke.fit(&legs).is_some_and(|f| f.cost <= CLEAN_COST);
    let enough = if corner { DECISIVE } else { CONFIDENT };
    // As when a gesture is drawn for real, a line drawn there and back is no
    // letter.
    if tolerance.may_be_letter(stroke.fold()) {
        let shapes = known_shapes(config);
        let best = letters::best_match(&trail, shapes.iter().map(|(_, t)| t), tolerance.letter);
        if let Some((i, score)) = best
            && (score >= enough || directions.is_empty())
        {
            return Some(shapes[i].0.clone());
        }
    }
    let directions = match legs[..] {
        [d] => stroke.leans(d, tolerance.upright).map_or(directions, |d| gesture::directions_name(&[d])),
        _ => directions,
    };
    (!is_default(&directions)).then_some(directions)
}

/// Every letter and recorded gesture, with its name.
fn known_shapes(config: &Config) -> Vec<(String, Template)> {
    let letters = letters::BUILTIN.iter().flat_map(|l| [l.to_string(), format!("{l} Reversed")]);
    let mut shapes: Vec<(String, Shape)> = letters.map(|n| (n.clone(), Shape::of(&n, &[]))).collect();
    for g in config.gestures.iter().filter(|g| g.enabled && !g.samples.is_empty()) {
        let samples: Vec<Vec<Point>> =
            g.samples.iter().map(|s| s.iter().map(|&p| p.into()).collect()).collect();
        shapes.push((g.name.clone(), Shape::of(&g.name, &samples)));
    }
    let templates = shapes.into_iter().flat_map(|(name, shape)| {
        let templates = if let Shape::Letter(t) = shape { t } else { Vec::new() };
        templates.into_iter().map(move |t| (name.clone(), t))
    });
    templates.collect()
}

/// Teach `gesture` a drawn stroke: its points become a sample, and its
/// StrokeIt code is taken over from whichever gesture had it. Creates the
/// library entry if needed. Returns the entry's name (aliases followed).
pub fn learn(config: &mut Config, gesture: &str, points: &[Point]) -> String {
    let alias = config.gesture(gesture).and_then(|g| g.alias.clone());
    let target = alias.unwrap_or_else(|| gesture::canonical(gesture));
    let code = strokeit::encode(&whole_pixels(points));
    let digits = code.to_string();
    if !code.is_empty() {
        let mut library = Library::from_config(config).unwrap_or_default();
        for name in library.learn(code, &target) {
            if let Some(g) = config.gesture_mut(&name) {
                g.codes.retain(|c| *c != digits);
            }
        }
    }
    if config.gesture(&target).is_none() {
        config.gestures.push(GestureDef::new(target.clone()));
    }
    let Some(entry) = config.gesture_mut(&target) else { return target };
    if !digits.is_empty() && !entry.codes.contains(&digits) {
        entry.codes.push(digits);
    }
    if points.len() >= 2 {
        let origin = points[0];
        let offset = |p: &Point| [(p.x - origin.x).round() as i32, (p.y - origin.y).round() as i32];
        entry.samples.push(points.iter().map(offset).collect());
    }
    entry.name.clone()
}

/// A picture of a gesture: a line in the unit square (y down), start to end,
/// centred. `None` for button gestures and names nothing can draw.
pub fn picture(config: &Config, name: &str) -> Option<Vec<Point>> {
    picture_of(config, name, 0).map(|path| fit_unit(&path))
}

fn picture_of(config: &Config, name: &str, depth: u8) -> Option<Vec<Point>> {
    if ButtonGesture::parse(name).is_some() {
        return None;
    }
    let entry = config.gesture(name);
    // A letter that has a picture of its own shows that one.
    let builtin = || gesture::builtin_alias(name).filter(|_| letters::paths(name).is_none());
    let alias = entry.and_then(|g| g.alias.as_deref()).or_else(builtin);
    if let Some(alias) = alias.filter(|_| depth < 8)
        && let Some(path) = picture_of(config, alias, depth + 1)
    {
        return Some(path);
    }
    if let Some(dirs) = gesture::parse_directions(name) {
        let mut at = Point::default();
        let legs = dirs.iter().map(|d| {
            let (dx, dy) = d.step();
            at = Point::new(at.x + f64::from(dx), at.y + f64::from(dy));
            at
        });
        return Some(std::iter::once(Point::default()).chain(legs).collect());
    }
    if let Some(sample) = entry.and_then(|g| g.samples.first()) {
        return Some(sample.iter().map(|&p| p.into()).collect());
    }
    if let Some(paths) = letters::paths(name) {
        return paths.into_iter().next();
    }
    let code_of = |g: &GestureDef| g.codes.first().and_then(|c| Code::parse(c));
    let entry = entry?;
    let code = code_of(entry).or_else(|| {
        let (transform, target) = Transform::parse_special(entry.special.as_deref()?);
        Some(transform.undo(&code_of(config.gesture(target)?)?))
    })?;
    // The middles of the cells of StrokeIt's 3×3 grid.
    Some(code.regions().iter().map(|&r| [i32::from((r - 1) % 3), i32::from((r - 1) / 3)].into()).collect())
}

/// Scale a path to the unit square, keeping its proportions, centred.
pub fn fit_unit(path: &[Point]) -> Vec<Point> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in path {
        (x0, x1) = (x0.min(p.x), x1.max(p.x));
        (y0, y1) = (y0.min(p.y), y1.max(p.y));
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let size = w.max(h).max(1e-9);
    let (ox, oy) = ((1.0 - w / size) / 2.0, (1.0 - h / size) / 2.0);
    path.iter().map(|p| Point::new(ox + (p.x - x0) / size, oy + (p.y - y0) / size)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::path;

    #[test]
    fn strokes_are_named() {
        let cfg = Config::default();
        let name = |corners: &[(f64, f64)]| identify(&cfg, &path(corners));
        assert_eq!(name(&[(0.0, 300.0), (0.0, 0.0), (300.0, 0.0)]).as_deref(), Some("Up-Right"));
        assert_eq!(name(&[(0.0, 0.0), (200.0, 0.0), (200.0, -200.0)]).as_deref(), Some("Right-Up"));
        assert_eq!(name(&[(0.0, 0.0), (65.0, 200.0)]).as_deref(), Some("\\ Down"));
        assert_eq!(name(&[(0.0, 0.0), (200.0, 0.0), (0.0, 200.0), (200.0, 200.0)]).as_deref(), Some("Z"));
        assert_eq!(name(&[(0.0, 0.0), (2.0, 1.0)]), None);
        // Down and back up 12° apart is no V, though it scores as one.
        assert_eq!(name(&[(0.0, 0.0), (0.0, 300.0), (64.0, 0.0)]).as_deref(), Some("Down-Up"));
        assert_eq!(name(&[(0.0, 0.0), (140.0, 300.0), (280.0, 0.0)]).as_deref(), Some("V"));
    }

    #[test]
    fn learning_adds_a_sample_and_moves_the_code() {
        let mut cfg = Config::default();
        let stroke = path(&[(0.0, 0.0), (300.0, 4.0)]);
        assert_eq!(learn(&mut cfg, "Swipe", &stroke), "Swipe");
        assert_eq!(
            (cfg.gestures[0].codes.as_slice(), cfg.gestures[0].samples.len()),
            (&["456".to_string()][..], 1)
        );
        assert_eq!(identify(&cfg, &stroke).as_deref(), Some("Swipe"));
        // Taught to another gesture, the code moves; the sample stays.
        learn(&mut cfg, "Dash", &stroke);
        assert!(cfg.gestures[0].codes.is_empty() && cfg.gestures[0].samples.len() == 1);
        assert_eq!(cfg.gestures[1].codes, ["456"]);
        // Learning through an alias reaches its target.
        cfg.gestures.push(GestureDef { alias: Some("Dash".into()), ..GestureDef::new("Run") });
        assert_eq!(learn(&mut cfg, "Run", &stroke), "Dash");
        assert_eq!(cfg.gestures[1].samples.len(), 2);
    }

    #[test]
    fn pictures_fit_the_unit_square() {
        let mut cfg = Config::default();
        let p = Point::new;
        assert_eq!(picture(&cfg, "Up-Right").unwrap(), [p(0.0, 1.0), p(0.0, 0.0), p(1.0, 0.0)]);
        assert_eq!(picture(&cfg, "Up").unwrap(), [p(0.5, 1.0), p(0.5, 0.0)]);
        assert!(picture(&cfg, "C Reversed").unwrap().len() > 10);
        assert!(picture(&cfg, "U").is_some());
        // The same gesture as a G, but it looks like a 6.
        assert!(picture(&cfg, "6").is_some() && picture(&cfg, "6") != picture(&cfg, "G"));
        assert_eq!((picture(&cfg, "WHEEL_UP"), picture(&cfg, "Nothing")), (None, None));
        // Entries known only by a code, or as a transform of another.
        cfg.gestures.push(GestureDef { codes: vec!["7863".into()], ..GestureDef::new("Hook") });
        cfg.gestures.push(GestureDef { special: Some("|Hook".into()), ..GestureDef::new("Mirrored") });
        assert_eq!(picture(&cfg, "Hook").unwrap()[0], p(0.0, 1.0));
        assert_eq!(picture(&cfg, "Mirrored").unwrap()[0], p(1.0, 1.0));
        // An alias of itself does not loop.
        cfg.gestures.push(GestureDef { alias: Some("Loop".into()), ..GestureDef::new("Loop") });
        assert_eq!(picture(&cfg, "Loop"), None);
    }
}
