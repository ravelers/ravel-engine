//! Conditions: `wits >= 14 and not has key`, `mood == "angry"`, `visited cellar`.

use crate::character::Stat;
use crate::story::{CmpOp, Expr, Operand};

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Int(i64),
    Str(String),
    Op(CmpOp),
    LParen,
    RParen,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let mut toks = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            toks.push(Tok::LParen);
            i += 1;
        } else if c == ')' {
            toks.push(Tok::RParen);
            i += 1;
        } else if c == '"' {
            let mut v = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err("Unclosed quote".into()),
                    Some('"') => {
                        i += 1;
                        break;
                    }
                    Some('\\') if chars.get(i + 1).is_some() => {
                        v.push(chars[i + 1]);
                        i += 2;
                    }
                    Some(ch) => {
                        v.push(*ch);
                        i += 1;
                    }
                }
            }
            toks.push(Tok::Str(v));
        } else if c.is_ascii_digit() || (c == '-' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            i += 1;
            while chars.get(i).is_some_and(|d| d.is_ascii_digit()) {
                i += 1;
            }
            let n: String = chars[start..i].iter().collect();
            toks.push(Tok::Int(n.parse().map_err(|_| format!("Number too large: {n}"))?));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while chars.get(i).is_some_and(|d| d.is_alphanumeric() || *d == '_' || *d == '-') {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            toks.push(Tok::Ident(w));
        } else {
            let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
            let (op, len) = match two.as_str() {
                ">=" => (CmpOp::Ge, 2),
                "<=" => (CmpOp::Le, 2),
                "==" => (CmpOp::Eq, 2),
                "!=" => (CmpOp::Ne, 2),
                _ => match c {
                    '>' => (CmpOp::Gt, 1),
                    '<' => (CmpOp::Lt, 1),
                    '=' => (CmpOp::Eq, 1),
                    _ => return Err(format!("Unexpected character '{c}' in condition")),
                },
            };
            toks.push(Tok::Op(op));
            i += len;
        }
    }
    Ok(toks)
}

struct P {
    toks: Vec<Tok>,
    pos: usize,
}

impl P {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(x)) if x.eq_ignore_ascii_case(w))
    }

    fn or(&mut self) -> Result<Expr, String> {
        let mut parts = vec![self.and()?];
        while self.is_word("or") {
            self.pos += 1;
            parts.push(self.and()?);
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Expr::Or { any: parts } })
    }

    fn and(&mut self) -> Result<Expr, String> {
        let mut parts = vec![self.not()?];
        while self.is_word("and") {
            self.pos += 1;
            parts.push(self.not()?);
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Expr::And { all: parts } })
    }

    fn not(&mut self) -> Result<Expr, String> {
        if self.is_word("not") {
            self.pos += 1;
            return Ok(Expr::Not { expr: Box::new(self.not()?) });
        }
        self.primary()
    }

    fn ident(&mut self, what: &str) -> Result<String, String> {
        match self.next() {
            Some(Tok::Ident(w)) => Ok(w),
            Some(Tok::Str(w)) => Ok(w),
            _ => Err(format!("Expected {what}")),
        }
    }

    fn primary(&mut self) -> Result<Expr, String> {
        if self.peek() == Some(&Tok::LParen) {
            self.pos += 1;
            let e = self.or()?;
            if self.next() != Some(Tok::RParen) {
                return Err("Missing ')'".into());
            }
            return Ok(e);
        }
        if self.is_word("true") || self.is_word("false") {
            let value = self.is_word("true");
            self.pos += 1;
            return Ok(Expr::Const { value });
        }
        if self.is_word("has") {
            self.pos += 1;
            let count = match self.peek() {
                Some(Tok::Int(n)) => {
                    let n = *n;
                    self.pos += 1;
                    if n < 1 {
                        return Err("Item counts must be at least 1".into());
                    }
                    n as u32
                }
                _ => 1,
            };
            let item = self.ident("an item after 'has'")?;
            return Ok(Expr::Has { item, count });
        }
        if self.is_word("knows") {
            self.pos += 1;
            let proficiency = self.ident("a proficiency after 'knows'")?;
            return Ok(Expr::Knows { proficiency });
        }
        if self.is_word("visited") {
            self.pos += 1;
            let scene = self.ident("a scene after 'visited'")?;
            return Ok(Expr::Visited { scene });
        }
        let left = self.operand()?;
        if let Some(Tok::Op(op)) = self.peek() {
            let op = *op;
            self.pos += 1;
            let right = self.operand()?;
            return Ok(Expr::Compare { left, op, right });
        }
        match left {
            Operand::Var { .. } | Operand::Count { .. } | Operand::Visits { .. } => Ok(Expr::Truthy { operand: left }),
            Operand::Stat { stat } => Err(format!("Compare {} with a number, like '{} >= 12'", stat.name(), stat.name())),
            _ => Err("A condition needs a comparison or a name".into()),
        }
    }

    fn operand(&mut self) -> Result<Operand, String> {
        match self.next() {
            Some(Tok::Int(value)) => Ok(Operand::Int { value }),
            Some(Tok::Str(value)) => Ok(Operand::Str { value }),
            Some(Tok::Ident(w)) => {
                let lower = w.to_ascii_lowercase();
                if (lower == "count" || lower == "visits") && self.peek() == Some(&Tok::LParen) {
                    self.pos += 1;
                    let name = self.ident("a name inside the brackets")?;
                    if self.next() != Some(Tok::RParen) {
                        return Err("Missing ')'".into());
                    }
                    return Ok(if lower == "count" { Operand::Count { item: name } } else { Operand::Visits { scene: name } });
                }
                if let Some(stat) = Stat::parse(&w) {
                    return Ok(Operand::Stat { stat });
                }
                if ["and", "or", "not", "has", "knows", "visited"].contains(&lower.as_str()) {
                    return Err(format!("'{w}' is missing something before or after it"));
                }
                Ok(Operand::Var { name: w })
            }
            Some(Tok::Op(op)) => Err(format!("Expected a value before '{}'", op.symbol())),
            Some(Tok::LParen) | Some(Tok::RParen) => Err("Unexpected bracket".into()),
            None => Err("The condition ends too early".into()),
        }
    }
}

pub fn parse_expr(s: &str) -> Result<Expr, String> {
    let toks = tokenize(s)?;
    if toks.is_empty() {
        return Err("Empty condition".into());
    }
    let mut p = P { toks, pos: 0 };
    let e = p.or()?;
    if p.pos < p.toks.len() {
        return Err("Unexpected words at the end of the condition (missing 'and' or 'or'?)".into());
    }
    Ok(e)
}

/// Parses a literal for `set NAME = VALUE`.
pub fn parse_value(s: &str) -> Result<crate::story::Value, String> {
    use crate::story::Value;
    let s = s.trim();
    match s {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        _ => {}
    }
    if let Ok(n) = s.parse::<i64>() {
        return Ok(Value::Int(n));
    }
    match tokenize(s)?.as_slice() {
        [Tok::Str(v)] => Ok(Value::Str(v.clone())),
        _ => Err(format!("'{s}' is not a value: use a number, true, false or \"quoted text\"")),
    }
}
