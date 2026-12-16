//! How far a stroke may stray from a gesture and still count as it.
//!
//! Neither mode lets one gesture pass for another. A line drawn there and
//! back (`Down-Up`) and a letter that opens (`V`, `A`, a flat `C`) differ
//! only in the angle between the way out and the way back, so both modes put
//! two limits on that angle with a gap between them: up to
//! [`Tolerance::retrace`] the stroke is a retraced line and no letter, from
//! [`Tolerance::letter_opening`] it may be a letter and is no retraced line,
//! and in between it is neither: drawn again, not guessed at. The numbers
//! were set on some eight hundred logged strokes: retraces opened 0–13°
//! (24° in haste), the narrowest letters 23.6°.

use crate::config::Strictness;
use crate::fit::Fit;

/// What one recognition mode allows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance {
    /// The most a fit may cost per sample (`1 - cos(error)`)…
    pub cost: f64,
    /// …and its worst leg.
    pub leg_cost: f64,
    /// The widest a retraced line may open, in degrees.
    pub retrace: f64,
    /// The narrowest a stroke that comes back may open to be a letter.
    pub letter_opening: f64,
    /// The least score (0–1) for a letter or recorded shape.
    pub letter: f64,
}

impl Tolerance {
    /// Draw it properly: legs within about 23° of their direction.
    pub const STRICT: Tolerance =
        Tolerance { cost: 0.08, leg_cost: 0.10, retrace: 16.0, letter_opening: 30.0, letter: 0.82 };
    /// Draw it roughly: legs up to 30° off, corners as round as a quarter
    /// circle, scrawled letters.
    pub const RELAXED: Tolerance =
        Tolerance { cost: 0.13, leg_cost: 0.18, retrace: 18.0, letter_opening: 23.0, letter: 0.75 };

    pub fn of(mode: Strictness) -> Tolerance {
        match mode {
            Strictness::Strict => Tolerance::STRICT,
            Strictness::Relaxed => Tolerance::RELAXED,
        }
    }

    /// Whether a stroke that fits a sequence like this counts as it.
    pub fn accepts(&self, fit: &Fit) -> bool {
        fit.cost <= self.cost && fit.worst_leg <= self.leg_cost && fit.opening <= self.retrace
    }

    /// Whether a stroke with this [fold](crate::fit::Stroke::fold) may be a
    /// letter: it does not come back, or opens wide enough when it does.
    pub fn may_be_letter(&self, fold: Option<f64>) -> bool {
        fold.is_none_or(|opening| opening >= self.letter_opening)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_allows_less_everywhere() {
        let (s, r) = (Tolerance::STRICT, Tolerance::RELAXED);
        assert!(s.cost < r.cost && s.leg_cost < r.leg_cost && s.retrace < r.retrace);
        assert!(s.letter_opening > r.letter_opening && s.letter > r.letter);
    }

    #[test]
    fn a_retrace_and_a_letter_never_overlap() {
        for t in [Tolerance::STRICT, Tolerance::RELAXED] {
            let fit = |opening| Fit { cost: 0.0, worst_leg: 0.0, rank: 0.0, opening };
            for opening in (0..=90).map(f64::from) {
                assert!(!(t.accepts(&fit(opening)) && t.may_be_letter(Some(opening))), "{opening}°");
            }
            let between = (t.retrace + t.letter_opening) / 2.0;
            assert!(!t.accepts(&fit(between)) && !t.may_be_letter(Some(between)));
            assert!(t.may_be_letter(None));
        }
    }
}
