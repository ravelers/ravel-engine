//! Ravel Script: the plain-text format stories are written in.
//! `compile` turns a script into a `Story` plus diagnostics; see `docs/ravel-script.md`.

mod check;
pub use check::{Kind as ThingKind, Thing, things};
mod expr;
mod inline;
mod parse;

use serde::Serialize;

use crate::story::Story;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub line: u32,
    pub severity: Severity,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "line {}: {kind}: {}", self.line, self.message)
    }
}

#[derive(Debug)]
pub struct Compiled {
    /// Present when there are no errors.
    pub story: Option<Story>,
    /// Everything that parsed, even when there are errors; useful for outlines.
    pub draft: Option<Story>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Compiled {
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics.iter().filter(|d| d.severity == Severity::Error)
    }
}

/// Largest script accepted, in bytes.
pub const MAX_SOURCE_BYTES: usize = 512 * 1024;

pub fn compile(source: &str) -> Compiled {
    if source.len() > MAX_SOURCE_BYTES {
        return Compiled {
            story: None,
            draft: None,
            diagnostics: vec![Diagnostic {
                line: 1,
                severity: Severity::Error,
                message: format!("Stories can be at most {} KB", MAX_SOURCE_BYTES / 1024),
            }],
        };
    }
    let (story, mut diagnostics) = parse::parse(source);
    if diagnostics.iter().all(|d| d.severity != Severity::Error) {
        diagnostics.extend(check::check(&story, source));
    }
    diagnostics.sort_by_key(|d| (d.line, d.severity == Severity::Warning));
    let ok = diagnostics.iter().all(|d| d.severity != Severity::Error);
    Compiled { story: ok.then(|| story.clone()), draft: Some(story), diagnostics }
}

/// Lowercase, hyphen-separated identifier built from free text, at most 48 characters.
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.truncate(48);
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod slug_tests {
    use super::slugify;

    #[test]
    fn slugs_are_clean_and_short() {
        assert_eq!(slugify("The Night the Bells Were Stolen!"), "the-night-the-bells-were-stolen");
        assert_eq!(slugify("  ¿Qué?  "), "qu");
        assert_eq!(slugify("夜の駅"), "");
        let long = slugify(&format!("{} tail", "a".repeat(47)));
        assert_eq!(long, "a".repeat(47), "no hyphen left at the cut");
    }
}

/// Words of prose in a script, ignoring settings, logic and comment lines.
pub fn word_count(source: &str) -> usize {
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('~') && !l.starts_with("==") && !l.starts_with("//") && !l.starts_with("->"))
        .map(|l| l.split_whitespace().count())
        .sum()
}

#[cfg(test)]
mod tests;
