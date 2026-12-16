//! Text with `{...}` inserts: `{name}`, `{They}`, `{is}`, `{gold}`, `{if wits >= 14: a | b}`.

use crate::character::Stat;
use crate::story::{Inline, Operand, PronounCase, Verb};

use super::expr::parse_expr;

pub fn parse_inline(s: &str) -> Result<Vec<Inline>, String> {
    let chars: Vec<char> = s.chars().collect();
    let (parts, end) = parse_seq(&chars, 0, false)?;
    debug_assert_eq!(end, chars.len());
    Ok(parts)
}

/// Parses until the end, or in a branch until a top-level `|` or `}`.
fn parse_seq(chars: &[char], mut i: usize, in_branch: bool) -> Result<(Vec<Inline>, usize), String> {
    let mut parts = Vec::new();
    let mut text = String::new();
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() => {
                text.push(chars[i + 1]);
                i += 2;
            }
            '{' => {
                if !text.is_empty() {
                    parts.push(Inline::Text { text: std::mem::take(&mut text) });
                }
                let (part, next) = parse_insert(chars, i + 1)?;
                parts.push(part);
                i = next;
            }
            '}' if in_branch => break,
            '|' if in_branch => break,
            '}' => return Err("A '}' has no matching '{' (write \\} for a literal brace)".into()),
            _ => {
                text.push(c);
                i += 1;
            }
        }
    }
    if !text.is_empty() {
        parts.push(Inline::Text { text });
    }
    Ok((parts, i))
}

/// Parses after a `{`; returns the insert and the index after its `}`.
fn parse_insert(chars: &[char], start: usize) -> Result<(Inline, usize), String> {
    // Find where the head ends: a `:` (for if) or the closing `}` for simple inserts.
    let mut i = start;
    while i < chars.len() && chars[i] != '}' && chars[i] != ':' && chars[i] != '{' {
        if chars[i] == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
        }
        i += 1;
    }
    let i = i.min(chars.len());
    let head: String = chars[start..i].iter().collect();
    let head = head.trim();
    if i >= chars.len() {
        return Err(format!("'{{{head}' is missing its closing '}}'"));
    }
    if let Some(cond) = head.strip_prefix("if ").or_else(|| head.strip_prefix("if\t")) {
        if chars[i] != ':' {
            return Err(format!("Write '{{if {cond}: text}}' with a colon after the condition"));
        }
        let condition = parse_expr(cond)?;
        let (then, mut j) = parse_seq(chars, i + 1, true)?;
        let mut otherwise = Vec::new();
        if j < chars.len() && chars[j] == '|' {
            let (o, k) = parse_seq(chars, j + 1, true)?;
            otherwise = o;
            j = k;
        }
        if j >= chars.len() || chars[j] != '}' {
            return Err("An '{if ...}' is missing its closing '}'".into());
        }
        return Ok((Inline::If { condition, then: trim_parts(then), otherwise: trim_parts(otherwise) }, j + 1));
    }
    if chars[i] != '}' {
        return Err(format!("Unexpected '{}' inside '{{{head}'", chars[i]));
    }
    Ok((simple_insert(head)?, i + 1))
}

/// Trims the outer whitespace of a branch so `{if x: a | b}` reads naturally.
fn trim_parts(mut parts: Vec<Inline>) -> Vec<Inline> {
    if let Some(Inline::Text { text }) = parts.first_mut() {
        *text = text.trim_start().to_string();
    }
    if let Some(Inline::Text { text }) = parts.last_mut() {
        *text = text.trim_end().to_string();
    }
    parts.retain(|p| !matches!(p, Inline::Text { text } if text.is_empty()));
    parts
}

fn simple_insert(head: &str) -> Result<Inline, String> {
    if head.is_empty() {
        return Err("Empty '{}'".into());
    }
    let capital = head.chars().next().is_some_and(|c| c.is_uppercase());
    let lower = head.to_ascii_lowercase();
    let pronoun = |case| Ok(Inline::Pronoun { case, capital });
    let verb = |verb| Ok(Inline::Verb { verb, capital });
    match lower.as_str() {
        "name" => Ok(Inline::Name),
        "they" => pronoun(PronounCase::Subject),
        "them" => pronoun(PronounCase::Object),
        "their" => pronoun(PronounCase::Possessive),
        "themself" | "themselves" => pronoun(PronounCase::Reflexive),
        "is" | "are" => verb(Verb::Is),
        "was" | "were" => verb(Verb::Was),
        "has" | "have" => verb(Verb::Has),
        "does" | "do" => verb(Verb::Does),
        _ => {
            if let Some(stat) = Stat::parse(&lower) {
                return Ok(Inline::Value { operand: Operand::Stat { stat } });
            }
            for (prefix, is_count) in [("count(", true), ("visits(", false)] {
                if let Some(rest) = lower.strip_prefix(prefix).and_then(|r| r.strip_suffix(')')) {
                    let name = head[prefix.len()..head.len() - 1].trim().to_string();
                    let _ = rest;
                    return Ok(Inline::Value {
                        operand: if is_count { Operand::Count { item: name } } else { Operand::Visits { scene: name } },
                    });
                }
            }
            if head.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                Ok(Inline::Value { operand: Operand::Var { name: head.to_string() } })
            } else {
                Err(format!("'{{{head}}}' is not something a story can show"))
            }
        }
    }
}
