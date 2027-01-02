//! Recognition by code, as StrokeIt does it: a stroke is the gesture that has
//! exactly its code, or one defined as a turned or mirrored copy of another.

use super::code::{Code, cell_at, position};
use crate::config::{Config, GestureDef};

/// What makes a gesture out of another one: StrokeIt changes the *drawn*
/// stroke like this, and then looks for it among the other's codes. So
/// `Z special=3N` is a stroke that, turned three quarters, is an N.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Transform {
    /// Drawn from the other end (`!`).
    reversed: bool,
    /// Top and bottom swapped (`-`).
    flipped: bool,
    /// Left and right swapped (`|`).
    mirrored: bool,
    /// Then turned clockwise this many quarters (`1`, `2`, `3`).
    turns: u8,
}

impl Transform {
    /// Split a `special=` value such as `-1E` into transform and gesture name.
    /// Flags come in any order; a second digit belongs to the name.
    pub fn parse_special(spec: &str) -> (Transform, &str) {
        let mut transform = Transform::default();
        let mut rest = spec.chars();
        loop {
            let name = rest.as_str();
            match rest.next() {
                Some('!') => transform.reversed = true,
                Some('-') => transform.flipped = true,
                Some('|') => transform.mirrored = true,
                Some(digit @ '1'..='3') if transform.turns == 0 => transform.turns = digit as u8 - b'0',
                _ => return (transform, name),
            }
        }
    }

    /// The code to look for when `code` was drawn.
    pub fn apply(&self, code: &Code) -> Code {
        self.change(code, |(mut row, mut column)| {
            if self.flipped {
                row = 2 - row;
            }
            if self.mirrored {
                column = 2 - column;
            }
            for _ in 0..self.turns {
                (row, column) = (column, 2 - row);
            }
            (row, column)
        })
    }

    /// The other way round: what to draw for `code` to be looked for.
    pub fn undo(&self, code: &Code) -> Code {
        self.change(code, |(mut row, mut column)| {
            for _ in 0..self.turns {
                (row, column) = (2 - column, row);
            }
            if self.mirrored {
                column = 2 - column;
            }
            if self.flipped {
                row = 2 - row;
            }
            (row, column)
        })
    }

    fn change(&self, code: &Code, place: impl Fn((u8, u8)) -> (u8, u8)) -> Code {
        let cells = code.regions().iter().map(|&cell| cell_at(place(position(cell))));
        if self.reversed { Code::simplified(cells.rev()) } else { Code::simplified(cells) }
    }
}

#[derive(Debug, Clone)]
struct Gesture {
    name: String,
    enabled: bool,
    alias: Option<String>,
    special: Option<String>,
    codes: Vec<Code>,
}

/// The gesture library's codes. The order matters: the first match wins.
#[derive(Debug, Clone, Default)]
pub struct Library {
    gestures: Vec<Gesture>,
}

impl Library {
    /// The library of a config, if any of its gestures has a code. Codes
    /// that cannot be read are left out.
    pub fn from_config(config: &Config) -> Option<Library> {
        let gesture = |g: &GestureDef| Gesture {
            name: g.name.clone(),
            enabled: g.enabled,
            alias: g.alias.clone(),
            special: g.special.clone(),
            codes: g.codes.iter().filter_map(|c| Code::parse(c)).filter(|c| !c.is_empty()).collect(),
        };
        let gestures: Vec<Gesture> = config.gestures.iter().map(gesture).collect();
        gestures.iter().any(|g| !g.codes.is_empty()).then_some(Library { gestures })
    }

    /// The gesture with this code: an ordinary one, or else a special one.
    pub fn recognize(&self, code: &Code) -> Option<&str> {
        self.owner(code).map(|i| self.gestures[i].name.as_str())
    }

    /// Give `code` to the gesture `name` (aliases followed), adding it if it
    /// is new. Returns the gestures the code was taken from.
    ///
    /// A special gesture keeps the codes it has through another one.
    pub fn learn(&mut self, code: Code, name: &str) -> Vec<String> {
        let mut taken_from = Vec::new();
        let name = self.resolve(name).to_string();
        let found = self.find(&name);
        if code.is_empty() || found.is_some_and(|i| self.gestures[i].alias.is_some()) {
            return taken_from;
        }
        while let Some(i) = self.owner(&code)
            && Some(i) != found
            && self.gestures[i].codes.contains(&code)
        {
            self.gestures[i].codes.retain(|c| *c != code);
            taken_from.push(self.gestures[i].name.clone());
        }
        let Some(target) = found else {
            self.gestures.push(Gesture {
                name,
                enabled: true,
                alias: None,
                special: None,
                codes: vec![code],
            });
            return taken_from;
        };
        if !self.gestures[target].codes.contains(&code) {
            self.gestures[target].codes.push(code);
        }
        taken_from
    }

    fn owner(&self, code: &Code) -> Option<usize> {
        if code.is_empty() {
            return None;
        }
        let has = |g: &Gesture| g.codes.contains(code);
        let ordinary = |g: &Gesture| g.enabled && g.alias.is_none() && g.special.is_none() && has(g);
        let special =
            |g: &Gesture| g.enabled && g.special.as_ref().is_some_and(|s| has(g) || self.derives(s, code));
        self.gestures.iter().position(ordinary).or_else(|| self.gestures.iter().position(special))
    }

    /// Whether the `special=` value `spec` gives `code`.
    ///
    /// Flags and name may be ambiguous: `|3D` is `3D` mirrored, or `D`
    /// mirrored and turned. The most flags that leave a known name win.
    fn derives(&self, spec: &str, code: &Code) -> bool {
        let flags = spec.len() - Transform::parse_special(spec).1.len();
        let source = (0..=flags).rev().find_map(|n| {
            let (flags, name) = spec.split_at(n);
            Some((Transform::parse_special(flags).0, self.find(self.resolve(name))?))
        });
        source.is_some_and(|(transform, i)| self.gestures[i].codes.contains(&transform.apply(code)))
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.gestures.iter().position(|g| g.name.eq_ignore_ascii_case(name))
    }

    /// Follow aliases to the name of the gesture meant. If they go round in
    /// circles, that is `name` itself.
    fn resolve<'a>(&'a self, name: &'a str) -> &'a str {
        let mut current = name;
        for _ in 0..=self.gestures.len() {
            match self.find(current).and_then(|i| self.gestures[i].alias.as_deref()) {
                Some(next) => current = next,
                None => return current,
            }
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(digits: &str) -> Code {
        Code::parse(digits).unwrap()
    }

    /// Lines of `name alias=… special=… codes…`.
    fn library(entries: &str) -> Library {
        let mut config = Config::default();
        for line in entries.lines().filter(|l| !l.trim().is_empty()) {
            let mut words = line.split_whitespace();
            let mut g = GestureDef::new(words.next().unwrap());
            for word in words {
                match word.split_once('=') {
                    Some(("alias", target)) => g.alias = Some(target.into()),
                    Some((_, spec)) => g.special = Some(spec.into()),
                    None if word == "off" => g.enabled = false,
                    None => g.codes.push(word.into()),
                }
            }
            config.gestures.push(g);
        }
        Library::from_config(&config).unwrap()
    }

    #[track_caller]
    fn check(library: &Library, expected: &[(&str, &str)]) {
        for (digits, name) in expected {
            assert_eq!(library.recognize(&code(digits)).unwrap_or("-"), *name, "{digits}");
        }
    }

    #[test]
    fn transforms_parse() {
        let t = |reversed, flipped, mirrored, turns| Transform { reversed, flipped, mirrored, turns };
        for (spec, transform, name) in [
            ("-1E", t(false, true, false, 1), "E"),
            ("||!N", t(true, false, true, 0), "N"),
            ("12E", t(false, false, false, 1), "2E"),
            ("|向右", t(false, false, true, 0), "向右"),
            ("", Transform::default(), ""),
        ] {
            assert_eq!(Transform::parse_special(spec), (transform, name), "{spec}");
        }
    }

    #[test]
    fn transforms_apply() {
        for (spec, from, to) in [
            ("-", "7863", "1269"),
            ("|", "456", "654"),
            ("1", "456", "258"),
            ("3", "456", "852"),
            ("2", "7863", "3247"),
            ("!", "7863", "3687"),
            ("1|", "1", "9"), // mirrored first
            ("", "452", "42"),
        ] {
            let transform = Transform::parse_special(spec).0;
            assert_eq!(transform.apply(&code(from)), code(to), "{spec}{from}");
            if from != "452" {
                assert_eq!(transform.undo(&code(to)), code(from), "{spec}{from} undone");
            }
        }
    }

    /// Entries of StrokeIt's own library, drawn as written: a letter must
    /// not come out as the same one drawn from its other end.
    #[test]
    fn turned_letters_are_not_their_reverse() {
        let lib = library(
            "N 7415963 \n Z special=3N \n ZR special=1N \n S special=|3N \n SR special=|1N \n NR special=-||N",
        );
        check(
            &lib,
            &[("1235789", "Z"), ("9875321", "ZR"), ("3215987", "S"), ("7895123", "SR"), ("3695147", "NR")],
        );
    }

    #[test]
    fn ordinary_gestures_come_before_special_ones() {
        let lib = library(
            "Left special=|right 741 456 \n Right 456 \n Also 456 321 \n Up special=1Right \n Off off 999",
        );
        check(
            &lib,
            &[
                ("456", "Right"),
                ("321", "Also"),
                ("654", "Left"),
                ("741", "Left"),
                ("852", "Up"),
                ("999", "-"),
            ],
        );
        assert_eq!(lib.recognize(&Code::default()), None);
        assert!(Library::from_config(&Config::default()).is_none());
    }

    #[test]
    fn special_names_may_start_with_a_digit() {
        check(&library("3D 456 \n M special=|3D"), &[("654", "M")]);
        check(&library("3D 456 \n D 123 \n M special=|3D"), &[("654", "-"), ("147", "M")]);
    }

    #[test]
    fn aliases_are_followed_but_never_recognized() {
        let lib = library(
            "Rechts alias=R 789 \n R alias=right \n Right 456 \n Left special=|Rechts \n A alias=B \n B alias=A",
        );
        check(&lib, &[("456", "Right"), ("654", "Left"), ("789", "-")]);
        assert_eq!(lib.resolve("a"), "a");
    }

    #[test]
    fn learning_moves_a_code() {
        let mut lib = library(
            "A 456 \n A2 456 \n B 123 \n Bee alias=B \n Mirror special=|B 741 \n X alias=Y \n Y alias=X",
        );
        assert_eq!(lib.learn(code("456"), "bee"), ["A", "A2"]);
        check(&lib, &[("456", "B"), ("654", "Mirror")]);
        assert_eq!(lib.learn(code("741"), "New"), ["Mirror"]);
        // Mirror has this one through B.
        assert!(lib.learn(code("321"), "New").is_empty());
        check(&lib, &[("741", "New"), ("321", "New")]);
        assert!(lib.learn(code("456"), "X").is_empty() && lib.learn(Code::default(), "A").is_empty());
        check(&lib, &[("456", "B")]);
    }
}
