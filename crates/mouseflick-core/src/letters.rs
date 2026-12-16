//! Letter shapes, recognized with the $1 Unistroke Recognizer.
//!
//! Shapes that are no direction sequence (C, S, O, a shape the user
//! recorded) are compared as pictures: the trail is resampled to a fixed
//! number of points, scaled to a square, centred, and scored against each
//! template by the average distance between points, at the best rotation
//! within a small range.
//!
//! Orientation and drawing order matter: a C opens to the right, and
//! `C Reversed` is a C drawn from its other end. Only `O` matches at any
//! rotation. Strokes narrower than 1:4 keep their proportions. The stretch
//! makes a narrow V score as well as a wide one, so whether a stroke that
//! comes back is open enough to be a letter is decided elsewhere (see
//! [`crate::tolerance`]).

use std::f64::consts::PI;

use crate::geometry::{Point, resample};

/// Points each path is resampled to.
const N: usize = 64;
/// Edge of the square paths are scaled into.
const SQUARE: f64 = 250.0;
/// A path whose short side is below this fraction of its long side is scaled
/// evenly instead of stretched.
const ONE_D_RATIO: f64 = 0.25;
/// Rotation searched either way for a template with a right way up.
const TILT: f64 = 20.0 * PI / 180.0;
/// Rotation searched either way for one without, after turning both to the
/// same starting angle.
const SPIN: f64 = 45.0 * PI / 180.0;
/// The search for the best angle stops at this precision.
const PRECISION: f64 = 2.0 * PI / 180.0;

/// Score (0–1) at which a letter is trusted over a direction sequence that
/// fits the same stroke (a squarish C also reads Left-Down-Right)…
pub const CONFIDENT: f64 = 0.82;
/// …even one that fits cleanly ([`crate::fit::CLEAN_COST`]).
pub const DECISIVE: f64 = 0.92;

/// The letters with built-in templates.
pub const BUILTIN: [&str; 7] = ["A", "C", "K", "O", "S", "V", "Z"];

type Path = [Point; N];

/// A shape ready to be compared.
#[derive(Debug, Clone)]
pub struct Template {
    path: Path,
    any_rotation: bool,
}

impl Template {
    /// From a raw path (not empty). With `any_rotation` it matches whichever
    /// way it is turned.
    pub fn new(raw: &[Point], any_rotation: bool) -> Template {
        Template { path: normalize(raw, any_rotation), any_rotation }
    }
}

/// A gesture name split into a letter and whether it is drawn from its other
/// end: `"C Reversed"` is `("c", true)`.
fn split_name(name: &str) -> (String, bool) {
    let lower = name.trim().to_ascii_lowercase();
    match lower.strip_suffix("reversed") {
        Some(rest) if rest.ends_with(char::is_whitespace) => (rest.trim_end().to_string(), true),
        _ => (lower, false),
    }
}

/// The paths of a built-in letter by gesture name, start to end, in a square
/// of size 1 or 2. A letter people write in more than one way has several.
pub fn paths(name: &str) -> Option<Vec<Vec<Point>>> {
    let (letter, reversed) = split_name(name);
    let mut paths = letter_paths(&letter)?;
    if reversed {
        paths.iter_mut().for_each(|p| p.reverse());
    }
    Some(paths)
}

/// Templates for a built-in letter by gesture name.
pub fn templates(name: &str) -> Option<Vec<Template>> {
    let any_rotation = split_name(name).0 == "o";
    Some(paths(name)?.iter().map(|p| Template::new(p, any_rotation)).collect())
}

fn letter_paths(letter: &str) -> Option<Vec<Vec<Point>>> {
    Some(match letter {
        // An apex: up from the bottom left, down to the bottom right.
        "a" => vec![line(&[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)])],
        // From the top right, counter-clockwise round to the bottom right.
        "c" => vec![arc((0.0, 0.0), 1.0, -45.0, -315.0)],
        // From the top right to the bottom left, back up the stem (all of it
        // or half), then down to the bottom right.
        "k" => vec![
            line(&[(1.0, 0.0), (0.0, 1.0), (0.0, 0.0), (1.0, 1.0)]),
            line(&[(1.0, 0.0), (0.0, 1.0), (0.0, 0.5), (1.0, 1.0)]),
        ],
        // From the top, counter-clockwise all the way round.
        "o" => vec![arc((0.0, 0.0), 1.0, -90.0, -450.0)],
        // The upper bowl counter-clockwise, then the lower one clockwise.
        "s" => {
            let mut s = arc((0.0, -0.5), 0.5, -30.0, -270.0);
            s.extend(arc((0.0, 0.5), 0.5, -90.0, 150.0));
            vec![s]
        }
        // Down to a point and back up, or a rounded U.
        "v" => {
            let mut u = line(&[(0.0, 0.0), (0.0, 0.5)]);
            u.extend(arc((0.5, 0.5), 0.5, 180.0, 0.0));
            u.push(Point::new(1.0, 0.0));
            vec![line(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]), u]
        }
        "z" => vec![line(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)])],
        _ => return None,
    })
}

fn line(corners: &[(f64, f64)]) -> Vec<Point> {
    corners.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

/// An arc in screen space (0° = right, 90° = down): falling angles run
/// counter-clockwise on screen.
fn arc(c: (f64, f64), r: f64, from: f64, to: f64) -> Vec<Point> {
    let n = ((to - from).abs() / 5.0).ceil() as usize;
    (0..=n)
        .map(|i| {
            let a = (from + (to - from) * i as f64 / n as f64).to_radians();
            Point::new(c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

/// The template `trail` resembles most, with its score (0–1), if at least
/// `threshold`. Ties go to the first.
pub fn best_match<'a>(
    trail: &[Point],
    templates: impl IntoIterator<Item = &'a Template>,
    threshold: f64,
) -> Option<(usize, f64)> {
    if trail.len() < 2 {
        return None;
    }
    let upright = normalize(trail, false);
    // Only the few shapes without a right way up need this.
    let mut spun = None;
    let mut best: Option<(usize, f64)> = None;
    for (i, template) in templates.into_iter().enumerate() {
        let (path, range) = if template.any_rotation {
            (&*spun.get_or_insert_with(|| normalize(trail, true)), SPIN)
        } else {
            (&upright, TILT)
        };
        let score = score(distance_at_best_angle(path, &template.path, range));
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((i, score));
        }
    }
    best.filter(|&(_, s)| s >= threshold)
}

fn normalize(points: &[Point], turn_to_zero: bool) -> Path {
    let mut path: Path = resample(points);
    if turn_to_zero {
        let c = centroid(&path);
        path = rotated(&path, c, -(c.y - path[0].y).atan2(c.x - path[0].x));
    }
    scale_to_square(&mut path);
    let c = centroid(&path);
    path.map(|p| Point::new(p.x - c.x, p.y - c.y))
}

fn centroid(path: &Path) -> Point {
    let (x, y) = path.iter().fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
    Point::new(x / N as f64, y / N as f64)
}

fn rotated(path: &Path, c: Point, angle: f64) -> Path {
    let (sin, cos) = angle.sin_cos();
    path.map(|p| {
        let (dx, dy) = (p.x - c.x, p.y - c.y);
        Point::new(dx * cos - dy * sin + c.x, dx * sin + dy * cos + c.y)
    })
}

fn scale_to_square(path: &mut Path) {
    let (mut x0, mut y0, mut x1, mut y1) =
        (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in path.iter() {
        (x0, x1) = (x0.min(p.x), x1.max(p.x));
        (y0, y1) = (y0.min(p.y), y1.max(p.y));
    }
    let (w, h) = ((x1 - x0).max(1e-6), (y1 - y0).max(1e-6));
    let (sx, sy) = if w.min(h) < ONE_D_RATIO * w.max(h) {
        let s = SQUARE / w.max(h);
        (s, s)
    } else {
        (SQUARE / w, SQUARE / h)
    };
    for p in path {
        *p = Point::new(p.x * sx, p.y * sy);
    }
}

/// The least average distance between the paths over rotations within
/// `±range` (golden-section search).
fn distance_at_best_angle(path: &Path, template: &Path, range: f64) -> f64 {
    let phi = 0.5 * (5f64.sqrt() - 1.0);
    let c = centroid(path);
    let at = |angle: f64| {
        let turned = rotated(path, c, angle);
        turned.iter().zip(template).map(|(a, &b)| a.distance(b)).sum::<f64>() / N as f64
    };
    let (mut a, mut b) = (-range, range);
    let mut x1 = phi * a + (1.0 - phi) * b;
    let mut f1 = at(x1);
    let mut x2 = (1.0 - phi) * a + phi * b;
    let mut f2 = at(x2);
    while (b - a).abs() > PRECISION {
        if f1 < f2 {
            b = x2;
            (x2, f2) = (x1, f1);
            x1 = phi * a + (1.0 - phi) * b;
            f1 = at(x1);
        } else {
            a = x1;
            (x1, f1) = (x2, f2);
            x2 = (1.0 - phi) * a + phi * b;
            f2 = at(x2);
        }
    }
    f1.min(f2).min(at(0.0))
}

fn score(distance: f64) -> f64 {
    let half_diagonal = 0.5 * (SQUARE * SQUARE * 2.0).sqrt();
    (1.0 - distance / half_diagonal).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::path;

    fn all() -> (Vec<String>, Vec<Template>) {
        let names = BUILTIN.iter().flat_map(|l| [l.to_string(), format!("{l} Reversed")]);
        names.flat_map(|n| templates(&n).unwrap().into_iter().map(move |t| (n.clone(), t))).unzip()
    }

    /// Draw a path as a hand would: stretched to `w`×`h`, tilted, wobbling.
    fn draw(raw: &[Point], w: f64, h: f64, tilt: f64) -> Vec<Point> {
        let min = |f: fn(&Point) -> f64| raw.iter().map(f).fold(f64::INFINITY, f64::min);
        let max = |f: fn(&Point) -> f64| raw.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        let (x0, y0) = (min(|p| p.x), min(|p| p.y));
        let (dx, dy) = ((max(|p| p.x) - x0).max(1e-6), (max(|p| p.y) - y0).max(1e-6));
        let (sin, cos) = tilt.to_radians().sin_cos();
        let corners: Vec<(f64, f64)> = raw
            .iter()
            .map(|p| ((p.x - x0) / dx * w, (p.y - y0) / dy * h))
            .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos))
            .collect();
        let wobble = |i: usize| ((i * 7) % 5) as f64 * 0.75 - 1.5;
        path(&corners).iter().enumerate().map(|(i, p)| Point::new(p.x + wobble(i), p.y - wobble(i))).collect()
    }

    #[test]
    fn every_letter_is_recognized_when_sloppy() {
        let (names, templates) = all();
        for name in &names {
            for raw in paths(name).unwrap() {
                for (w, h, tilt) in [(160.0, 200.0, 0.0), (120.0, 220.0, 8.0), (220.0, 160.0, -8.0)] {
                    let (i, s) = best_match(&draw(&raw, w, h, tilt), &templates, 0.0).unwrap();
                    assert_eq!(&names[i], name, "{w}x{h} tilted {tilt}° (score {s:.3})");
                    assert!(s >= CONFIDENT, "{name} {w}x{h} {tilt}°: {s:.3}");
                }
            }
        }
    }

    #[test]
    fn straight_strokes_are_not_confident_letters() {
        let (names, templates) = all();
        for corners in [
            &[(0.0, 0.0), (0.0, 200.0), (5.0, 0.0)][..],
            &[(0.0, 0.0), (200.0, 0.0), (200.0, -200.0)],
            &[(0.0, 0.0), (-200.0, 0.0), (-200.0, 200.0)],
            &[(0.0, 0.0), (0.0, 200.0), (200.0, 200.0)],
            &[(0.0, 0.0), (150.0, -150.0), (0.0, 0.0)],
            &[(0.0, 0.0), (8.0, -200.0)],
        ] {
            let (i, s) = best_match(&path(corners), &templates, 0.0).unwrap();
            assert!(s < CONFIDENT, "{corners:?} looked like {} ({s:.3})", names[i]);
        }
    }

    #[test]
    fn a_circle_matches_from_any_start() {
        let (names, templates) = all();
        let circle = arc((0.0, 0.0), 1.0, 0.0, -360.0);
        let (i, _) = best_match(&draw(&circle, 200.0, 200.0, 0.0), &templates, 0.0).unwrap();
        assert_eq!(names[i], "O");
    }

    #[test]
    fn names() {
        assert_eq!(templates("k").unwrap().len(), 2);
        assert!(templates("C Reversed").is_some() && templates("Creversed").is_none());
        assert!(templates("U").is_none() && templates("Q").is_none());
        assert!(best_match(&[Point::default()], &[], 0.0).is_none());
    }
}
