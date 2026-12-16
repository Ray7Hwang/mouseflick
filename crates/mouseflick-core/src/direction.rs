//! The eight directions a leg of a gesture can take.

use std::f64::consts::FRAC_1_SQRT_2 as R;

/// One of eight compass directions on screen (+y is down).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
}

impl Direction {
    /// Clockwise from `Up`.
    pub const ALL: [Direction; 8] = [
        Direction::Up,
        Direction::UpRight,
        Direction::Right,
        Direction::DownRight,
        Direction::Down,
        Direction::DownLeft,
        Direction::Left,
        Direction::UpLeft,
    ];

    /// The direction straight back.
    pub fn opposite(self) -> Direction {
        Direction::ALL[(self as usize + 4) % 8]
    }

    /// Whether it runs along neither axis.
    pub fn is_diagonal(self) -> bool {
        self as usize % 2 == 1
    }

    /// One step on a grid: `(0, -1)` for `Up`, `(1, -1)` for `UpRight`.
    pub fn step(self) -> (i8, i8) {
        [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)][self as usize]
    }

    /// Unit vector.
    pub(crate) fn unit(self) -> (f64, f64) {
        [(0.0, -1.0), (R, -R), (1.0, 0.0), (R, R), (0.0, 1.0), (-R, R), (-1.0, 0.0), (-R, -R)][self as usize]
    }

    /// An arrow for display: `↑`.
    pub fn arrow(self) -> char {
        ['↑', '↗', '→', '↘', '↓', '↙', '←', '↖'][self as usize]
    }

    /// Parse a short token or long name, ignoring case: `U`, `UR`, `UpRight`.
    pub fn parse(token: &str) -> Option<Direction> {
        Some(match token.trim().to_ascii_uppercase().as_str() {
            "U" | "UP" => Direction::Up,
            "UR" | "UPRIGHT" => Direction::UpRight,
            "R" | "RIGHT" => Direction::Right,
            "DR" | "DOWNRIGHT" => Direction::DownRight,
            "D" | "DOWN" => Direction::Down,
            "DL" | "DOWNLEFT" => Direction::DownLeft,
            "L" | "LEFT" => Direction::Left,
            "UL" | "UPLEFT" => Direction::UpLeft,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_steps_and_opposites_agree() {
        for d in Direction::ALL {
            let ((ux, uy), (sx, sy)) = (d.unit(), d.step());
            assert!(ux * f64::from(sx) + uy * f64::from(sy) >= 1.0, "{d:?}");
            assert_eq!(d.opposite().step(), (-sx, -sy));
            assert_eq!(d.is_diagonal(), sx != 0 && sy != 0);
        }
    }

    #[test]
    fn tokens_parse() {
        assert_eq!(Direction::parse("ur"), Some(Direction::UpRight));
        assert_eq!(Direction::parse(" DownLeft "), Some(Direction::DownLeft));
        assert_eq!(Direction::parse("X"), None);
    }
}
