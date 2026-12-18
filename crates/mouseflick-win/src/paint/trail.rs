//! The gesture trail: a smooth line that follows the pointer.
//!
//! Drawing costs what is new, not how long the trail is: each point adds a
//! short piece of curve, only the pixels around it are touched, and only
//! they go to the screen. The window covers the area the trail has reached
//! plus a margin, never the whole desktop, whose bitmap would take some
//! 30 MB per 4K screen.

use mouseflick_core::command::Rgb;
use mouseflick_core::geometry::{Point, Rect};
use windows::core::Result;

use super::surface::{Layer, pixel};
use crate::desktop;

/// Room added on every side when the window has to grow, in pixels at
/// 100 % scaling, so that it rarely has to.
const MARGIN: f64 = 200.0;
/// How far the soft light around the line reaches past it, as a part of the
/// line's width, and never less than this many pixels at 100 % scaling.
const GLOW: f64 = 0.8;
const GLOW_MIN: f64 = 2.5;
/// How strong that light is where it touches the line, out of 255.
const GLOW_ALPHA: f64 = 64.0;
/// Over this many pixels at 100 % scaling the line swells from a fine
/// start to its full width, as a pen set down on paper.
const TAPER: f64 = 26.0;
/// How fine it starts, as a part of its full width.
const TAPER_FROM: f64 = 0.35;

pub struct Trail {
    layer: Layer,
    pen: Pen,
    /// Extra room when growing.
    margin: i32,
    /// The last two points. The curve runs from the middle of one pair of
    /// points to the middle of the next, so the last half is always pending.
    last: Option<(Point, Point)>,
    /// What changed since the last [`Trail::flush`], in screen pixels.
    dirty: Rect,
    /// Full width, and how far the line has gone, for the fine start.
    radius: f64,
    taper: f64,
    travelled: f64,
}

impl Trail {
    pub fn new() -> Result<Trail> {
        let pen = Pen { radius: 2.0, glow: 0.0, color: [0; 3] };
        Ok(Trail {
            layer: Layer::new()?,
            pen,
            margin: 0,
            last: None,
            dirty: Rect::default(),
            radius: 2.0,
            taper: TAPER,
            travelled: 0.0,
        })
    }

    /// Start a trail here. Nothing shows until it goes somewhere.
    pub fn begin(&mut self, at: Point, color: Rgb, width: u32) {
        self.clear();
        let scale = f64::from(desktop::monitor_at(at.x as i32, at.y as i32).dpi) / 96.0;
        let radius = f64::from(width.clamp(1, 32)) * scale / 2.0;
        let glow = (2.0 * radius * GLOW).max(GLOW_MIN * scale);
        self.pen = Pen { radius, glow, color: [color.0, color.1, color.2] };
        self.radius = radius;
        self.taper = TAPER * scale;
        self.travelled = 0.0;
        self.margin = (MARGIN * scale) as i32;
        self.last = Some((at, at));
    }

    /// Lead the trail on to a point.
    pub fn point(&mut self, to: Point) {
        let Some((from, via)) = self.last else { return };
        if to == via {
            return;
        }
        self.last = Some((via, to));
        self.curve(middle(from, via), via, middle(via, to));
    }

    /// Draw up to the very last point.
    pub fn finish(&mut self) {
        if let Some((from, to)) = self.last.take()
            && from != to
        {
            self.curve(middle(from, to), to, to);
        }
    }

    /// Bring what was drawn to the screen.
    pub fn flush(&mut self) {
        if !self.dirty.is_empty() {
            let area = self.layer.area();
            let d = std::mem::take(&mut self.dirty).intersect(area);
            let dirty =
                Rect::new(d.left - area.left, d.top - area.top, d.right - area.left, d.bottom - area.top);
            self.layer.update(Some(dirty), 255);
        }
    }

    /// See [`Layer::keep_out_of_pictures`].
    pub fn keep_out_of_pictures(&mut self, out: bool) -> Result<()> {
        self.layer.keep_out_of_pictures(out)
    }

    pub fn fade(&self, opacity: u8) {
        self.layer.update(None, opacity);
    }

    pub fn clear(&mut self) {
        self.last = None;
        self.dirty = Rect::default();
        self.layer.hide();
    }

    /// Draw a piece of curve from `a` to `c`, bending towards `b`.
    fn curve(&mut self, a: Point, b: Point, c: Point) {
        let line = flatten(a, b, c);
        let reach = (self.radius + self.pen.glow).ceil() as i32 + 1;
        let bounds = line.iter().fold(Rect::default(), |r, p| {
            let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
            r.union(Rect::new(x, y, x + 1, y + 1))
        });
        let bounds = bounds.inflate(reach).intersect(desktop::all_monitors());
        let area = self.layer.area();
        if area.union(bounds) != area {
            let grown = area.union(bounds.inflate(self.margin)).intersect(desktop::all_monitors());
            if self.layer.grow(grown).is_err() {
                return self.clear();
            }
        }
        let area = self.layer.area();
        let Some(bitmap) = self.layer.bitmap() else { return };
        let width = bitmap.width();
        let origin = Point::new(area.left.into(), area.top.into());
        let local = |p: Point| Point::new(p.x - origin.x, p.y - origin.y);
        for ends in line.windows(2) {
            let (a, b) = (ends[0], ends[1]);
            self.travelled += (b.x - a.x).hypot(b.y - a.y);
            // Eased, so that the swelling has no visible end.
            let t = (self.travelled / self.taper).min(1.0);
            let t = 1.0 - (1.0 - t) * (1.0 - t);
            self.pen.radius = self.radius * (TAPER_FROM + (1.0 - TAPER_FROM) * t);
            self.pen.draw(bitmap.pixels(), width, local(a), local(b));
        }
        self.dirty = self.dirty.union(bounds);
    }
}

fn middle(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// Points along the quadratic curve from `a` to `c` with control point `b`,
/// near enough to each other that the line between them looks round.
fn flatten(a: Point, b: Point, c: Point) -> Vec<Point> {
    // How far the curve strays from a straight line decides the number of
    // pieces; one is within a tenth of a pixel of the curve.
    let bend = (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y);
    let pieces = (bend * 1.25).sqrt().ceil().clamp(1.0, 64.0);
    (0..=pieces as u32)
        .map(|i| {
            let t = f64::from(i) / pieces;
            let mix =
                |a: f64, b: f64, c: f64| (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * c;
            Point::new(mix(a.x, b.x, c.x), mix(a.y, b.y, c.y))
        })
        .collect()
}

/// A round pen, with a soft light around what it draws.
struct Pen {
    radius: f64,
    /// How far the light reaches past the line; 0 for none.
    glow: f64,
    color: [u8; 3],
}

impl Pen {
    /// Draw a straight line with round, smooth edges. A pixel is covered as
    /// far as its middle is inside the line; where pieces overlap, the
    /// stronger cover counts, so the joints do not show. The light fades
    /// out as the square of the distance, so it has no edge.
    fn draw(&self, pixels: &mut [u32], width: usize, a: Point, b: Point) {
        let height = pixels.len() / width.max(1);
        let reach = self.radius + self.glow + 1.0;
        let range = |p: f64, q: f64, len: usize| {
            let from = (p.min(q) - reach).floor().max(0.0) as usize;
            let to = (p.max(q) + reach).ceil().max(0.0) as usize;
            // All of it may lie beyond the edge.
            from.min(len)..to.min(len)
        };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length2 = (dx * dx + dy * dy).max(1e-12);
        let columns = range(a.x, b.x, width);
        for y in range(a.y, b.y, height) {
            let py = y as f64 + 0.5 - a.y;
            for (x, target) in columns.clone().zip(&mut pixels[y * width..][columns.clone()]) {
                let px = x as f64 + 0.5 - a.x;
                let t = ((px * dx + py * dy) / length2).clamp(0.0, 1.0);
                let distance = (px - t * dx).hypot(py - t * dy);
                let line = (self.radius + 0.5 - distance).clamp(0.0, 1.0) * 255.0;
                let light = if self.glow > 0.0 {
                    let near = (1.0 - (distance - self.radius) / self.glow).clamp(0.0, 1.0);
                    near * near * GLOW_ALPHA
                } else {
                    0.0
                };
                let alpha = line.max(light) as u8;
                if u32::from(alpha) > *target >> 24 {
                    *target = pixel(self.color, alpha);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_round_and_short_steps_are_lines() {
        let p = Point::new;
        assert_eq!(flatten(p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0)).len(), 2);
        let curve = flatten(p(0.0, 0.0), p(50.0, 0.0), p(50.0, 50.0));
        assert!(curve.len() > 5 && curve[0] == p(0.0, 0.0) && *curve.last().unwrap() == p(50.0, 50.0));
        // No corner: every piece turns only a little.
        for w in curve.windows(3) {
            let angle = |a: Point, b: Point| (b.y - a.y).atan2(b.x - a.x);
            assert!((angle(w[1], w[2]) - angle(w[0], w[1])).abs() < 0.3);
        }
    }

    #[test]
    fn the_pen_covers_its_width_smoothly() {
        let mut pixels = vec![0u32; 40 * 20];
        let pen = Pen { radius: 2.0, glow: 0.0, color: [255, 0, 0] };
        pen.draw(&mut pixels, 40, Point::new(10.0, 10.0), Point::new(30.0, 10.0));
        let alpha = |x: usize, y: usize| pixels[y * 40 + x] >> 24;
        // Four pixels thick in the middle, round at the ends, nothing beyond.
        assert_eq!([7, 8, 9, 10, 11, 12].map(|y| alpha(20, y)), [0, 255, 255, 255, 255, 0]);
        assert!(alpha(8, 8) < 128 && alpha(8, 9) > 128 && alpha(6, 10) == 0 && alpha(34, 10) == 0);
        // Off the bitmap is fine.
        pen.draw(&mut pixels, 40, Point::new(-50.0, -50.0), Point::new(90.0, 60.0));
    }

    #[test]
    fn the_light_around_the_line_fades_out() {
        let mut pixels = vec![0u32; 40 * 30];
        let pen = Pen { radius: 2.0, glow: 5.0, color: [255, 0, 0] };
        pen.draw(&mut pixels, 40, Point::new(10.0, 15.0), Point::new(30.0, 15.0));
        let alpha = |y: usize| pixels[y * 40 + 20] >> 24;
        // Solid on the line, then ever fainter, then nothing.
        assert_eq!(alpha(15), 255);
        let light = [18, 19, 20, 21].map(alpha);
        assert!(light[0] < GLOW_ALPHA as u32 && light.windows(2).all(|w| w[0] > w[1]));
        assert_eq!(alpha(23), 0);
    }
}
