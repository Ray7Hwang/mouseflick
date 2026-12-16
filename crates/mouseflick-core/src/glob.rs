//! Wildcard patterns for recognizing windows, compatible with StrokeIt.
//!
//! - `*` matches any run of characters, `?` exactly one;
//! - `[abc]`, `[a-z]` match one character of a set, `[^abc]` one not in it;
//! - `\` makes the next character literal (`\*`, `\,`, `\[`);
//! - `,` separates alternatives (`firefox.exe,chrome.exe`), except in a set;
//! - an alternative starting with `!` excludes what it matches
//!   (`*.exe,!setup.exe`).
//!
//! Case is ignored, as Windows does with file names and class names.

use std::iter::Peekable;
use std::str::Chars;

/// A compiled pattern.
#[derive(Debug, Clone)]
pub struct Pattern {
    alternatives: Vec<Alternative>,
}

#[derive(Debug, Clone, Default)]
struct Alternative {
    excludes: bool,
    tokens: Vec<Token>,
}

#[derive(Debug, Clone)]
enum Token {
    Literal(char),
    AnyOne,
    AnyRun,
    Set { negated: bool, ranges: Vec<(char, char)> },
}

impl Pattern {
    /// Compile `source`. Every string is a valid pattern: a `[` that is never
    /// closed and a `\` at the end stand for themselves.
    pub fn new(source: &str) -> Pattern {
        let mut alternatives = Vec::new();
        let mut current = Alternative::default();
        let mut chars = source.chars().peekable();
        current.excludes = chars.next_if_eq(&'!').is_some();
        // After a `[` that is never closed, commas are literal too.
        let mut unclosed = false;
        while let Some(c) = chars.next() {
            match c {
                '*' => current.tokens.push(Token::AnyRun),
                '?' => current.tokens.push(Token::AnyOne),
                ',' if !unclosed => {
                    alternatives.push(std::mem::take(&mut current));
                    current.excludes = chars.next_if_eq(&'!').is_some();
                }
                '[' => {
                    let mut ahead = chars.clone();
                    match parse_set(&mut ahead) {
                        Some(set) => {
                            current.tokens.push(set);
                            chars = ahead;
                        }
                        None => {
                            current.tokens.push(Token::Literal('['));
                            unclosed = true;
                        }
                    }
                }
                _ => {
                    let literal = if c == '\\' { chars.next().unwrap_or(c) } else { c };
                    current.tokens.extend(literal.to_lowercase().map(Token::Literal));
                }
            }
        }
        alternatives.push(current);
        Pattern { alternatives }
    }

    /// Whether `text` matches some plain alternative and no `!` one. With
    /// only `!` alternatives, everything they don't match does.
    pub fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
        let (excluding, plain): (Vec<_>, Vec<_>) = self.alternatives.iter().partition(|a| a.excludes);
        !excluding.iter().any(|a| a.matches(&text))
            && (plain.is_empty() || plain.iter().any(|a| a.matches(&text)))
    }
}

/// The rest of a set after its `[`, through its `]`. `None` if it has none.
fn parse_set(chars: &mut Peekable<Chars>) -> Option<Token> {
    fn member(chars: &mut Peekable<Chars>) -> Option<char> {
        let c = chars.next()?;
        Some(lower(if c == '\\' { chars.next()? } else { c }))
    }
    let negated = chars.next_if_eq(&'^').is_some();
    let mut ranges = Vec::new();
    // A `]` in first place is a member.
    while ranges.is_empty() || chars.next_if_eq(&']').is_none() {
        let first = member(chars)?;
        // In `[a-]` the `-` is a member.
        let mut ahead = chars.clone();
        let is_range = ahead.next() == Some('-') && ahead.peek().is_some_and(|&c| c != ']');
        let last = if is_range {
            *chars = ahead;
            member(chars)?
        } else {
            first
        };
        ranges.push((first.min(last), first.max(last)));
    }
    Some(Token::Set { negated, ranges })
}

/// The lowercase of `c`, if it is a single character.
fn lower(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

impl Alternative {
    /// Match greedily; on a mismatch let the last `*` take one more character.
    fn matches(&self, text: &[char]) -> bool {
        let (mut token, mut at) = (0, 0);
        let mut retry = None;
        while at < text.len() {
            match self.tokens.get(token) {
                Some(Token::AnyRun) => {
                    token += 1;
                    retry = Some((token, at + 1));
                }
                Some(t) if t.accepts(text[at]) => {
                    token += 1;
                    at += 1;
                }
                _ => {
                    let Some((after_star, next)) = retry else { return false };
                    (token, at) = (after_star, next);
                    retry = Some((after_star, next + 1));
                }
            }
        }
        self.tokens[token..].iter().all(|t| matches!(t, Token::AnyRun))
    }
}

impl Token {
    fn accepts(&self, c: char) -> bool {
        match self {
            Token::Literal(l) => *l == c,
            Token::AnyOne | Token::AnyRun => true,
            Token::Set { negated, ranges } => {
                ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&c)) != *negated
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn check(pattern: &str, matching: &[&str], others: &[&str]) {
        let p = Pattern::new(pattern);
        for text in matching {
            assert!(p.matches(text), "{pattern:?} should match {text:?}");
        }
        for text in others {
            assert!(!p.matches(text), "{pattern:?} should not match {text:?}");
        }
    }

    #[test]
    fn wildcards() {
        check("", &[""], &["a"]);
        check("*", &["", "anything at all"], &[]);
        check("*.exe", &["firefox.exe", "a.exe.exe"], &["firefox.exe.lnk"]);
        check("f?re*x.exe", &["firefox.exe"], &["frefox.exe"]);
        check("*a**b*c*", &["abc", "xxaxxbxxcxx"], &["xxcxxbxxaxx"]);
    }

    #[test]
    fn sets() {
        check("*not?p[ao]d", &["my notepad", "the notXpod"], &["notepid"]);
        check("[^a-c]x", &["dx"], &["ax", "x"]);
        check("[c-a]", &["b"], &["d"]);
        check("[]-]", &["]", "-"], &["a"]);
        check("[\\]x]", &["]", "x"], &["\\"]);
        // Never closed: literal, commas included.
        check("[abc,*d", &["[abc,d", "[abc,xd"], &["a", "d"]);
    }

    #[test]
    fn case_is_ignored() {
        check("[A-Z]IREFOX.exe", &["firefox.EXE"], &[]);
        check("ÉCRAN*记事本", &["écran - 记事本"], &[]);
    }

    #[test]
    fn escapes() {
        check("a\\*b", &["a*b"], &["axb"]);
        check("a\\,b", &["a,b"], &["a", "b"]);
        check("\\!a", &["!a"], &["b"]);
        check("end\\", &["end\\"], &["end"]);
    }

    #[test]
    fn alternatives() {
        check("firefox.exe,chrome.exe", &["firefox.exe", "chrome.exe"], &["msedge.exe"]);
        check("a[,;]b", &["a,b", "a;b"], &["a"]);
        check("*.exe,!setup.exe", &["firefox.exe"], &["setup.exe", "readme.txt"]);
        check("!*game*", &["notepad.exe"], &["mygame.exe"]);
    }
}
