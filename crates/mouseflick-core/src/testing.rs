//! Helpers for unit tests: strokes as a hand would draw them.

use crate::geometry::Point;

/// A polyline through `corners`, sampled every 4 px.
pub fn path(corners: &[(f64, f64)]) -> Vec<Point> {
    let mut pts = vec![Point::new(corners[0].0, corners[0].1)];
    for w in corners.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / 4.0).ceil().max(1.0) as usize;
        pts.extend((1..=n).map(|i| {
            let t = i as f64 / n as f64;
            Point::new(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        }));
    }
    pts
}
