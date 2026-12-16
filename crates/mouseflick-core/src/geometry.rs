//! Points and rectangles in screen pixels, and measurements along a trail.

/// A pointer position. Screen space: +x is right, +y is down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    /// Straight-line distance to `other`.
    pub fn distance(self, other: Point) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }
}

impl From<[i32; 2]> for Point {
    fn from([x, y]: [i32; 2]) -> Self {
        Point::new(x.into(), y.into())
    }
}

/// A rectangle in whole pixels; `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Rect { left, top, right, bottom }
    }

    pub fn sized(left: i32, top: i32, width: i32, height: i32) -> Self {
        Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
    }

    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// The smallest rectangle holding both; an empty one counts for nothing.
    pub fn union(self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Rect {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// The part both share; empty if none.
    pub fn intersect(self, other: Rect) -> Rect {
        let r = Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        if r.is_empty() { Rect::default() } else { r }
    }

    pub fn inflate(self, by: i32) -> Rect {
        Rect { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }
}

/// Length of the path through `points`.
pub fn path_length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The farthest a trail strays from where it started: how far the pointer
/// really moved, unlike the path length, which jitter inflates.
pub fn reach(points: &[Point]) -> f64 {
    let Some(&first) = points.first() else { return 0.0 };
    points.iter().map(|&p| first.distance(p)).fold(0.0, f64::max)
}

/// `N` points evenly spaced along the path, the first at its start.
/// `points` must not be empty.
pub fn resample<const N: usize>(points: &[Point]) -> [Point; N] {
    let mut out = [points[0]; N];
    let interval = path_length(points) / (N as f64 - 1.0);
    if interval == 0.0 {
        return out;
    }
    let mut filled = 1;
    let mut walked = 0.0;
    let mut from = points[0];
    for &to in &points[1..] {
        // One segment may hold several samples.
        loop {
            let d = from.distance(to);
            if walked + d < interval {
                walked += d;
                break;
            }
            let t = (interval - walked) / d;
            from = Point::new(from.x + t * (to.x - from.x), from.y + t * (to.y - from.y));
            if filled == N {
                return out;
            }
            out[filled] = from;
            filled += 1;
            walked = 0.0;
        }
        from = to;
    }
    // Rounding can leave the last sample out.
    out[filled..].fill(points[points.len() - 1]);
    out
}

/// The trail without its first and last `px` of path (never more than a
/// fifth of it at either end): where the pointer jerks as the button goes
/// down or comes up.
pub fn trim_ends(points: &[Point], px: f64) -> Vec<Point> {
    let cut = px.min(0.2 * path_length(points));
    if cut <= 0.0 {
        return points.to_vec();
    }
    let mut trail = cut_start(points, cut);
    trail.reverse();
    let mut trail = cut_start(&trail, cut);
    trail.reverse();
    trail
}

/// The trail from `cut` px along it onwards.
fn cut_start(points: &[Point], cut: f64) -> Vec<Point> {
    let mut walked = 0.0;
    for (i, w) in points.windows(2).enumerate() {
        let d = w[0].distance(w[1]);
        if walked + d >= cut {
            let t = (cut - walked) / d;
            let start = Point::new(w[0].x + t * (w[1].x - w[0].x), w[0].y + t * (w[1].y - w[0].y));
            return std::iter::once(start).chain(points[i + 1..].iter().copied()).collect();
        }
        walked += d;
    }
    points.last().into_iter().copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_spaces_points_evenly() {
        let path = [Point::new(0.0, 0.0), Point::new(30.0, 0.0), Point::new(30.0, 33.0)];
        let out: [Point; 64] = resample(&path);
        assert_eq!(out[0], path[0]);
        for w in out.windows(2) {
            assert!(w[0].distance(w[1]) <= 1.0 + 1e-9);
        }
        assert!(out[63].distance(path[2]) < 1e-6);
        let still: [Point; 4] = resample(&[Point::new(5.0, 5.0)]);
        assert_eq!(still, [Point::new(5.0, 5.0); 4]);
    }

    #[test]
    fn trimming_takes_the_same_from_both_ends() {
        let line: Vec<Point> = (0..=100).map(|i| Point::new(f64::from(i), 0.0)).collect();
        let cut = trim_ends(&line, 12.0);
        assert_eq!((cut[0].x, cut[cut.len() - 1].x), (12.0, 88.0));
        // A short trail keeps at least three fifths of itself.
        let cut = trim_ends(&line[..=10], 12.0);
        assert_eq!((cut[0].x, cut[cut.len() - 1].x), (2.0, 8.0));
        assert!(trim_ends(&[], 12.0).is_empty());
    }

    #[test]
    fn reach_ignores_jitter() {
        let jitter = [(0.0, 0.0), (3.0, 1.0), (0.0, 2.0), (3.0, 0.0), (1.0, 3.0), (0.0, 0.0)];
        let pts: Vec<Point> = jitter.iter().cycle().take(30).map(|&(x, y)| Point::new(x, y)).collect();
        assert!(path_length(&pts) > 50.0 && reach(&pts) < 4.0);
    }

    #[test]
    fn rectangles_combine() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 20, 20);
        assert_eq!(a.union(b), Rect::new(0, 0, 20, 20));
        assert_eq!(a.intersect(b), Rect::new(5, 5, 10, 10));
        assert_eq!(a.union(Rect::default()), a);
        assert!(a.intersect(Rect::new(50, 50, 60, 60)).is_empty());
    }
}
