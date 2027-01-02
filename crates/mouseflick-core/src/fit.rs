//! How well a trail fits a sequence of directions.
//!
//! Nobody draws a gesture the way it is defined: lines tilt and bow, corners
//! come out round, one leg is longer than the other, and the pointer jerks as
//! the button goes down or comes up. So a trail is not chopped into pieces
//! and spelled out. [`Stroke::fit`] asks how well the *whole* trail fits a
//! given sequence: it resamples the trail evenly, takes a smoothed heading at
//! every sample, and finds by dynamic programming the best place for each leg
//! to start and end. The engine fits every gesture in use and picks the
//! closest, as long as it is within the [`Tolerance`](crate::tolerance::Tolerance).
//!
//! Headings alone cannot tell a line drawn there and back (`Down-Up`) from a
//! narrow V. So wherever a leg is followed by its opposite, a fit also
//! measures the angle between the way out and the way back ([`Fit::opening`]),
//! and [`Stroke::fold`] reports that angle for any stroke that goes out and
//! comes back.
//!
//! Everything is relative motion, so display scaling, position and size do
//! not matter. Nothing here allocates except [`Stroke::read`].

use crate::direction::Direction;
use crate::geometry::{Point, path_length, resample};

/// Points a trail is resampled to.
const POINTS: usize = 64;
/// Headings between them.
const STEPS: usize = POINTS - 1;
/// A heading is measured across at least this many samples either side…
const SMOOTH_STEPS: usize = 2;
/// …and at least this many pixels, so that the whole-pixel steps of a small
/// gesture don't read as wild turns.
const SMOOTH_PX: f64 = 3.0;
/// This many samples (15 %) may be skipped at either end.
const MAX_TRIM: usize = 9;
/// What skipping one sample costs. A sample costs `1 - cos(error)`: 0 on
/// course, 1 at right angles, 2 going backwards.
const TRIM_COST: f64 = 0.8;
/// Every leg covers at least this many samples (8 %).
const MIN_LEG: usize = 6;
/// The longest sequence a trail can hold.
const MAX_LEGS: usize = STEPS / MIN_LEG;
/// Added to the cost per leg beyond the first: an extra leg has to pay for
/// itself, or a short flick or gentle bow would read as one.
const LEG_PENALTY: f64 = 0.1;
/// A fit at or below this (about 24° throughout) is clean: only an
/// unmistakable letter beats it.
pub const CLEAN_COST: f64 = 0.09;
/// A stroke goes out and comes back if it fits some direction and its
/// opposite with at most this cost per sample (about 37° throughout)…
const FOLD_COST: f64 = 0.2;
/// …and no leg above this (about 45°). Loose on purpose: this only finds the
/// turn, the angle there decides.
const FOLD_LEG_COST: f64 = 0.3;

/// A trail prepared for fitting.
#[derive(Debug, Clone)]
pub struct Stroke {
    points: [Point; POINTS],
    /// Unit heading at each step.
    headings: [(f64, f64); STEPS],
}

/// How well a stroke fits a direction sequence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Average cost per sample, skipped ends included (0 = perfect).
    pub cost: f64,
    /// Average cost per sample of the worst leg.
    pub worst_leg: f64,
    /// What fits are ranked by: `cost`, plus a little for every extra leg.
    pub rank: f64,
    /// Where a leg is followed by its opposite, the angle in degrees between
    /// the way out and the way back, at its widest: 0 for a line retraced
    /// exactly, 53 for a V as wide as it is tall. 0 if it never turns back.
    pub opening: f64,
}

impl Stroke {
    /// Prepare a trail. `None` if it has no length.
    pub fn new(trail: &[Point]) -> Option<Stroke> {
        let length = path_length(trail);
        if length <= 0.0 {
            return None;
        }
        let points: [Point; POINTS] = resample(trail);
        let step = length / STEPS as f64;
        let reach = SMOOTH_STEPS.max((SMOOTH_PX / step).ceil() as usize);
        let headings = std::array::from_fn(|i| {
            let (a, b) = (points[i.saturating_sub(reach)], points[(i + 1 + reach).min(STEPS)]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = dx.hypot(dy);
            if len > 0.0 { (dx / len, dy / len) } else { (0.0, 0.0) }
        });
        Some(Stroke { points, headings })
    }

    /// Running cost of the samples against direction `d`.
    fn running_cost(&self, d: Direction) -> [f64; STEPS + 1] {
        let u = d.unit();
        let mut sums = [0.0; STEPS + 1];
        for (i, h) in self.headings.iter().enumerate() {
            sums[i + 1] = sums[i] + (1.0 - (h.0 * u.0 + h.1 * u.1));
        }
        sums
    }

    /// Split the stroke into one leg per direction, skipping a little at
    /// either end if that helps, so that the total cost is least. `None` if
    /// `dirs` is empty or has too many legs.
    pub fn fit(&self, dirs: &[Direction]) -> Option<Fit> {
        let legs = dirs.len();
        if legs == 0 || legs > MAX_LEGS {
            return None;
        }
        let mut cost_to = [[0.0; STEPS + 1]; MAX_LEGS];
        for (sums, &d) in cost_to.iter_mut().zip(dirs) {
            *sums = self.running_cost(d);
        }
        // `best[i]`: least cost with the legs so far ending at sample `i`.
        // `from[j][i]`: where leg `j` starts if it ends at `i`.
        let mut best: [f64; STEPS + 1] =
            std::array::from_fn(|i| if i <= MAX_TRIM { TRIM_COST * i as f64 } else { f64::INFINITY });
        let mut from = [[0u8; STEPS + 1]; MAX_LEGS];
        for (sums, from) in cost_to.iter().zip(&mut from).take(legs) {
            let mut next = [f64::INFINITY; STEPS + 1];
            for start in 0..=STEPS {
                if !best[start].is_finite() {
                    continue;
                }
                for end in (start + MIN_LEG)..=STEPS {
                    let c = best[start] + sums[end] - sums[start];
                    if c < next[end] {
                        next[end] = c;
                        from[end] = start as u8;
                    }
                }
            }
            best = next;
        }
        let (mut end, total) = ((STEPS - MAX_TRIM)..=STEPS)
            .map(|e| (e, best[e] + TRIM_COST * (STEPS - e) as f64))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        if !total.is_finite() {
            return None;
        }
        // Walk the legs back from the last. Leg `j` covers samples
        // `start..end`, that is points `start..=end`.
        let (mut worst_leg, mut opening) = (0.0f64, 0.0f64);
        let mut next_end = None;
        for j in (0..legs).rev() {
            let start = usize::from(from[j][end]);
            worst_leg = worst_leg.max((cost_to[j][end] - cost_to[j][start]) / (end - start) as f64);
            if let Some(next_end) = next_end
                && dirs[j + 1] == dirs[j].opposite()
            {
                opening = opening.max(wedge(&self.points[start..=next_end], end - start));
            }
            next_end = Some(end);
            end = start;
        }
        let cost = total / STEPS as f64;
        Some(Fit { cost, worst_leg, rank: cost + LEG_PENALTY * (legs - 1) as f64, opening })
    }

    /// If the stroke goes out and comes back, along any line, the angle in
    /// degrees between the two ways (see [`Fit::opening`]). Small for a line
    /// retraced; a wide one may be a letter.
    pub fn fold(&self) -> Option<f64> {
        Direction::ALL
            .iter()
            .filter_map(|&d| self.fit(&[d, d.opposite()]))
            .filter(|f| f.cost <= FOLD_COST && f.worst_leg <= FOLD_LEG_COST)
            .min_by(|a, b| a.cost.total_cmp(&b.cost))
            .map(|f| f.opening)
    }

    /// The diagonal that a line drawn `Up` or `Down` leans toward, if it
    /// leans more than `limit` degrees. `None` for any other direction.
    pub fn leans(&self, along: Direction, limit: f64) -> Option<Direction> {
        let (left, right) = match along {
            Direction::Up => (Direction::UpLeft, Direction::UpRight),
            Direction::Down => (Direction::DownLeft, Direction::DownRight),
            _ => return None,
        };
        // From end to end, without the flicks there.
        let (a, b) = (self.points[MIN_LEG], self.points[STEPS - MIN_LEG]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        (dx.abs().atan2(dy.abs()).to_degrees() > limit).then_some(if dx < 0.0 { left } else { right })
    }

    /// The sequence the stroke reads as on its own, with no gestures to
    /// choose from: the cheapest path through the eight directions, paying
    /// for every turn, short legs dropped.
    pub fn read(&self) -> Vec<Direction> {
        const TURN: f64 = LEG_PENALTY * STEPS as f64;
        let units = Direction::ALL.map(Direction::unit);
        let mut cost = [0.0f64; 8];
        let mut back = [[0u8; 8]; STEPS];
        for (back, h) in back.iter_mut().zip(&self.headings) {
            let before = cost;
            for j in 0..8 {
                let (mut c, mut came_from) = (before[j], j);
                for (i, &b) in before.iter().enumerate() {
                    if b + TURN < c {
                        (c, came_from) = (b + TURN, i);
                    }
                }
                cost[j] = c + 1.0 - (h.0 * units[j].0 + h.1 * units[j].1);
                back[j] = came_from as u8;
            }
        }
        let mut state = (0..8).min_by(|&a, &b| cost[a].total_cmp(&cost[b])).unwrap_or(0);
        // Runs of one direction, last first.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for back in back.iter().rev() {
            match runs.last_mut() {
                Some((d, n)) if *d == state => *n += 1,
                _ => runs.push((state, 1)),
            }
            state = usize::from(back[state]);
        }
        let mut dirs: Vec<Direction> =
            runs.iter().rev().filter(|&&(_, n)| n >= MIN_LEG).map(|&(d, _)| Direction::ALL[d]).collect();
        dirs.dedup();
        dirs
    }
}

/// How wide a path that goes out to `points[turn]` and comes back opens, in
/// degrees (0–180): the angle of the wedge, pointed at the turn, that is as
/// long as the two legs are on average and as wide as the path gets. For two
/// straight legs that is the angle between them; a way back that bows counts
/// by its widest place, not by where it ends.
fn wedge(points: &[Point], turn: usize) -> f64 {
    let apex = points[turn];
    let toward = |p: Point| {
        let (x, y) = (p.x - apex.x, p.y - apex.y);
        let len = x.hypot(y);
        (len > 0.0).then_some((x / len, y / len))
    };
    let (first, last) = (points[0], points[points.len() - 1]);
    let (Some(out), Some(back)) = (toward(first), toward(last)) else { return 180.0 };
    // The wedge's axis runs halfway between the two legs.
    let (ax, ay) = (out.0 + back.0, out.1 + back.1);
    let len = ax.hypot(ay);
    if len < 1e-9 {
        // The legs point opposite ways: no turn at all.
        return 180.0;
    }
    let (ax, ay) = (ax / len, ay / len);
    let along = |p: Point| (p.x - apex.x) * ax + (p.y - apex.y) * ay;
    let across = |p: Point| (p.x - apex.x) * ay - (p.y - apex.y) * ax;
    let (lo, hi) =
        points.iter().fold((0.0f64, 0.0f64), |(lo, hi), &p| (lo.min(across(p)), hi.max(across(p))));
    let length = (along(first) + along(last)) / 2.0;
    2.0 * ((hi - lo) / 2.0).atan2(length).to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::path;
    use crate::tolerance::Tolerance;
    use Direction::*;

    fn fit(pts: &[Point], dirs: &[Direction]) -> Fit {
        Stroke::new(pts).unwrap().fit(dirs).unwrap()
    }

    fn read(pts: &[Point]) -> Vec<Direction> {
        Stroke::new(pts).unwrap().read()
    }

    /// The option a stroke fits best, if acceptably.
    fn pick<'a>(pts: &[Point], options: &[&'a [Direction]]) -> Option<&'a [Direction]> {
        let stroke = Stroke::new(pts).unwrap();
        let fits = options.iter().filter_map(|&o| stroke.fit(o).map(|f| (o, f)));
        fits.min_by(|a, b| a.1.rank.total_cmp(&b.1.rank))
            .filter(|(_, f)| Tolerance::RELAXED.accepts(f))
            .map(|(o, _)| o)
    }

    /// Down and back up as two straight legs `opening` degrees apart, turned
    /// by `tilt` degrees.
    fn vee(opening: f64, len1: f64, len2: f64, tilt: f64) -> Vec<Point> {
        let (sin, cos) = (opening / 2.0).to_radians().sin_cos();
        let (ts, tc) = tilt.to_radians().sin_cos();
        let corners = [(-len1 * sin, -len1 * cos), (0.0, 0.0), (len2 * sin, -len2 * cos)];
        path(&corners.map(|(x, y)| (x * tc - y * ts, x * ts + y * tc)))
    }

    #[test]
    fn lines_and_corners_read_as_drawn() {
        assert_eq!(read(&path(&[(0.0, 0.0), (0.0, -100.0)])), [Up]);
        let corner = path(&[(0.0, 0.0), (0.0, -100.0), (100.0, -100.0)]);
        assert_eq!(read(&corner), [Up, Right]);
        assert_eq!(pick(&corner, &[&[Up], &[Right], &[UpRight], &[Up, Right]]), Some(&[Up, Right][..]));
        assert_eq!(read(&path(&[(0.0, 0.0), (-100.0, 0.0), (0.0, 0.0)])), [Left, Right]);
        assert_eq!(read(&path(&[(0.0, 200.0), (100.0, 0.0), (200.0, 200.0)])), [UpRight, DownRight]);
        assert!(Stroke::new(&[Point::new(5.0, 5.0); 2]).is_none());
        assert!(Stroke::new(&[]).is_none());
    }

    #[test]
    fn sloppy_drawing_is_forgiven() {
        // A rounded corner is still a corner.
        let round = path(&[(0.0, 0.0), (160.0, 0.0), (200.0, -40.0), (200.0, -200.0)]);
        assert_eq!(pick(&round, &[&[Right, Up], &[UpRight], &[Right, UpRight, Up]]), Some(&[Right, Up][..]));
        // A flick at either end is skipped.
        let hooks = path(&[(0.0, 0.0), (18.0, -18.0), (18.0, -218.0), (42.0, -218.0)]);
        assert_eq!(pick(&hooks, &[&[Up], &[Up, Right], &[UpRight, Up]]), Some(&[Up][..]));
        // A backward jerk is not a retrace.
        let jerk = path(&[(0.0, 0.0), (0.0, 15.0), (0.0, -200.0)]);
        assert_eq!(pick(&jerk, &[&[Up], &[Down, Up]]), Some(&[Up][..]));
        // But a fifth of the stroke is a leg, not a flick.
        let short = path(&[(0.0, 0.0), (0.0, -200.0), (50.0, -200.0)]);
        assert_eq!(pick(&short, &[&[Up], &[Up, Right]]), Some(&[Up, Right][..]));
    }

    #[test]
    fn wrong_sequences_are_rejected() {
        let up = path(&[(0.0, 0.0), (0.0, -200.0)]);
        for dirs in [&[Down][..], &[Right], &[Up, Right, Up]] {
            assert!(!Tolerance::RELAXED.accepts(&fit(&up, dirs)), "{dirs:?}");
        }
        assert!(Stroke::new(&up).unwrap().fit(&[]).is_none());
        assert!(Stroke::new(&up).unwrap().fit(&[Up; MAX_LEGS + 1]).is_none());
    }

    #[test]
    fn the_modes_differ_in_how_far_a_line_may_tilt() {
        for (deg, strict, relaxed) in
            [(10.0f64, true, true), (20.0, true, true), (26.0, false, true), (34.0, false, false)]
        {
            let (sin, cos) = deg.to_radians().sin_cos();
            let f = fit(&path(&[(0.0, 0.0), (200.0 * sin, -200.0 * cos)]), &[Up]);
            assert_eq!(Tolerance::STRICT.accepts(&f), strict, "{deg}° strict");
            assert_eq!(Tolerance::RELAXED.accepts(&f), relaxed, "{deg}° relaxed");
        }
    }

    #[test]
    fn the_opening_is_the_angle_between_the_legs() {
        for opening in [0.0, 10.0, 20.0, 30.0, 45.0, 60.0] {
            for (len1, len2, tilt) in
                [(200.0, 200.0, 0.0), (150.0, 260.0, 0.0), (260.0, 150.0, 0.0), (220.0, 200.0, 12.0)]
            {
                let got = fit(&vee(opening, len1, len2, tilt), &[Down, Up]).opening;
                assert!((got - opening).abs() < 3.0, "{opening}° {len1}/{len2} tilted {tilt}°: {got:.1}°");
            }
        }
        let corner = path(&[(0.0, 0.0), (0.0, -200.0), (200.0, -200.0)]);
        assert_eq!(fit(&corner, &[Up, Right]).opening, 0.0);
    }

    #[test]
    fn only_strokes_that_come_back_are_folds() {
        let fold = |pts: &[Point]| Stroke::new(pts).unwrap().fold();
        assert_eq!(fold(&path(&[(0.0, 0.0), (0.0, -200.0)])), None);
        assert_eq!(fold(&path(&[(0.0, 0.0), (0.0, -200.0), (200.0, -200.0)])), None);
        for tilt in [0.0, 20.0, 45.0, 70.0, 135.0, 200.0] {
            for opening in [0.0, 15.0, 30.0, 40.0] {
                let got = fold(&vee(opening, 200.0, 230.0, tilt)).unwrap_or(f64::NAN);
                assert!((got - opening).abs() < 3.0, "{opening}° tilted {tilt}°: {got:.1}°");
            }
        }
    }
}
