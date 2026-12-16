//! Turns script lines into a `Story`. Indentation nests blocks under `~ if`, `~ test`
//! and choices; blank lines separate paragraphs.

use std::collections::BTreeMap;

use crate::character::{MAX_SKILL_PICKS, Stat};
use crate::story::{Choice, Effect, Flow, GLOBAL_SCENE, Item, Meta, Node, Scene, Story, Value};

use super::expr::{parse_expr, parse_value};
use super::inline::parse_inline;
use super::{Diagnostic, Severity};

#[derive(Debug)]
struct Line {
    no: u32,
    indent: usize,
    text: String,
}

impl Line {
    fn blank(&self) -> bool {
        self.text.is_empty()
    }
}

fn lines(source: &str) -> Vec<Line> {
    source
        .lines()
        .enumerate()
        .map(|(i, raw)| {
            let mut indent = 0;
            for c in raw.chars() {
                match c {
                    ' ' => indent += 1,
                    '\t' => indent += 4,
                    _ => break,
                }
            }
            let text = raw.trim();
            let text = if text.starts_with("//") { "" } else { text };
            Line { no: i as u32 + 1, indent, text: text.to_string() }
        })
        .collect()
}

fn is_scene_header(text: &str) -> bool {
    text.starts_with("==")
}

fn is_choice(text: &str) -> bool {
    text == "*" || text.starts_with("* ") || text.starts_with("*[") || text.starts_with("*(")
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A jump at the end of a line of text, `You run home. -> house`, split into the words and the
/// jump. Only a clean scene name or `END "Title"` after the arrow counts, so prose keeps its arrows.
fn trailing_flow(text: &str) -> Option<(String, &str)> {
    if let Some(words) = text.strip_suffix(" <-") {
        return Some((words.trim_end().to_string(), "<-"));
    }
    let at = [" -> ", " => "].iter().filter_map(|a| text.rfind(a)).max()?;
    let flow = text[at..].trim();
    let mut words = flow[2..].trim().splitn(2, char::is_whitespace);
    let target = words.next().unwrap_or_default();
    let tail = words.next().unwrap_or_default().trim();
    let clean = if target == "END" {
        tail.is_empty() || (tail.len() >= 2 && tail.starts_with('"') && tail.ends_with('"'))
    } else {
        valid_id(target) && tail.is_empty()
    };
    clean.then(|| (text[..at].trim_end().to_string(), flow))
}

struct Parser {
    lines: Vec<Line>,
    pos: usize,
    diags: Vec<Diagnostic>,
}

impl Parser {
    fn err(&mut self, line: u32, message: impl Into<String>) {
        self.diags.push(Diagnostic { line, severity: Severity::Error, message: message.into() });
    }

    fn peek(&self) -> Option<&Line> {
        self.lines.get(self.pos)
    }

    fn next_nonblank(&self) -> Option<&Line> {
        self.lines[self.pos..].iter().find(|l| !l.blank())
    }

    fn skip_blank(&mut self) {
        while self.peek().is_some_and(|l| l.blank()) {
            self.pos += 1;
        }
    }

    /// Parses the block nested under a line at `parent` indent, if there is one.
    fn children(&mut self, parent: usize) -> Vec<Node> {
        match self.next_nonblank() {
            Some(l) if l.indent > parent && !(l.indent == 0) => {
                let indent = l.indent;
                self.block(indent)
            }
            _ => Vec::new(),
        }
    }

    fn block(&mut self, indent: usize) -> Vec<Node> {
        let mut nodes: Vec<Node> = Vec::new();
        let mut last_was_text = false;
        while let Some(line) = self.peek() {
            if line.blank() {
                // A blank line only belongs to this block if the block continues after it.
                match self.next_nonblank() {
                    Some(n) if n.indent >= indent && !(indent == 0 && (is_scene_header(&n.text) || is_choice(&n.text))) => {
                        self.skip_blank();
                        if !matches!(nodes.last(), None | Some(Node::Break)) {
                            nodes.push(Node::Break);
                        }
                        last_was_text = false;
                        continue;
                    }
                    _ => break,
                }
            }
            if line.indent < indent {
                break;
            }
            if indent == 0 && (is_scene_header(&line.text) || is_choice(&line.text)) {
                break;
            }
            let no = line.no;
            let line_indent = line.indent;
            let text = line.text.clone();
            if line_indent > indent && !last_was_text {
                self.err(no, "This line is indented more than the lines around it");
                self.pos += 1;
                continue;
            }
            if is_choice(&text) {
                self.err(no, "Choices start at the beginning of a line and can't be nested");
                self.pos += 1;
                self.children(line_indent);
                continue;
            }
            self.pos += 1;
            last_was_text = false;
            if let Some(cmd) = text.strip_prefix('~') {
                if let Some(node) = self.command(cmd.trim(), no, line_indent) {
                    nodes.push(node);
                }
            } else if let Some(flow) = self.flow(&text, no) {
                if let Some(f) = flow {
                    nodes.push(Node::Flow { flow: f, line: no });
                }
            } else {
                let (text, flow) = match trailing_flow(&text) {
                    Some((words, flow)) => (words, self.flow(flow, no).flatten()),
                    None => (text, None),
                };
                match parse_inline(&text) {
                    Ok(parts) => nodes.push(Node::Text { parts, line: no }),
                    Err(e) => self.err(no, e),
                }
                match flow {
                    Some(f) => nodes.push(Node::Flow { flow: f, line: no }),
                    None => last_was_text = true,
                }
            }
        }
        while matches!(nodes.last(), Some(Node::Break)) {
            nodes.pop();
        }
        nodes
    }

    /// `Some(..)` when the text is a flow line; the inner `None` marks a reported error.
    fn flow(&mut self, text: &str, no: u32) -> Option<Option<Flow>> {
        if text == "<-" {
            return Some(Some(Flow::Return));
        }
        let (visit, rest) = if let Some(r) = text.strip_prefix("->") {
            (false, r.trim())
        } else {
            let r = text.strip_prefix("=>")?;
            (true, r.trim())
        };
        if rest.is_empty() {
            self.err(no, "Say where to go, like '-> bridge'");
            return Some(None);
        }
        let mut words = rest.splitn(2, char::is_whitespace);
        let target = words.next().unwrap_or_default();
        let tail = words.next().unwrap_or_default().trim();
        if target == "END" {
            if visit {
                self.err(no, "Use '-> END' to end the story");
                return Some(None);
            }
            let title = tail.trim_matches('"').trim();
            return Some(Some(Flow::End { title: (!title.is_empty()).then(|| title.to_string()) }));
        }
        if !tail.is_empty() {
            self.err(no, format!("Unexpected '{tail}' after '{target}'"));
            return Some(None);
        }
        if target == "again" {
            return Some(Some(Flow::Again));
        }
        if !valid_id(target) {
            self.err(no, format!("'{target}' is not a valid scene name"));
            return Some(None);
        }
        let scene = target.to_string();
        Some(Some(if visit { Flow::Visit { scene } } else { Flow::Goto { scene } }))
    }

    fn command(&mut self, cmd: &str, no: u32, indent: usize) -> Option<Node> {
        let (word, rest) = match cmd.split_once(char::is_whitespace) {
            Some((w, r)) => (w, r.trim()),
            None => (cmd, ""),
        };
        match word {
            "if" => Some(self.if_node(rest, no, indent)),
            "elif" | "else" => {
                self.err(no, format!("'~ {word}' needs an '~ if' above it at the same indent"));
                self.children(indent);
                None
            }
            "test" => self.test_node(rest, no, indent),
            "give" | "take" => {
                let (count, item) = match rest.split_once(char::is_whitespace) {
                    Some((n, item)) if n.parse::<u32>().is_ok() => (n.parse::<u32>().unwrap(), item.trim()),
                    _ => (1, rest),
                };
                if !valid_id(item) || count == 0 {
                    self.err(no, format!("Write '~ {word} stone' or '~ {word} 3 gold'"));
                    return None;
                }
                let item = item.to_string();
                Some(Node::Effect {
                    effect: if word == "give" { Effect::Give { item, count } } else { Effect::Take { item, count } },
                    line: no,
                })
            }
            "set" => {
                let effect = if let Some((name, v)) = rest.split_once("+=") {
                    v.trim().parse::<i64>().ok().map(|amount| Effect::Add { var: name.trim().into(), amount })
                } else if let Some((name, v)) = rest.split_once("-=") {
                    v.trim().parse::<i64>().ok().map(|amount| Effect::Add { var: name.trim().into(), amount: -amount })
                } else if let Some((name, v)) = rest.split_once('=') {
                    match parse_value(v) {
                        Ok(value) => Some(Effect::Set { var: name.trim().into(), value }),
                        Err(e) => {
                            self.err(no, e);
                            return None;
                        }
                    }
                } else {
                    Some(Effect::Set { var: rest.into(), value: Value::Bool(true) })
                };
                match effect {
                    Some(e) => {
                        let name = match &e {
                            Effect::Add { var, .. } | Effect::Set { var, .. } => var.clone(),
                            _ => unreachable!(),
                        };
                        if !valid_id(&name) || Stat::parse(&name).is_some() {
                            self.err(
                                no,
                                format!("'{name}' can't be used as a name (use letters, numbers and _; stats change with '~ stat')"),
                            );
                            return None;
                        }
                        Some(Node::Effect { effect: e, line: no })
                    }
                    None => {
                        self.err(no, "Write '~ set name', '~ set name = 3' or '~ set name += 1'");
                        None
                    }
                }
            }
            "unset" => {
                if !valid_id(rest) {
                    self.err(no, "Write '~ unset name'");
                    return None;
                }
                Some(Node::Effect { effect: Effect::Unset { var: rest.into() }, line: no })
            }
            "stat" => {
                // stat nerve -2 [for 3 turns]
                let words: Vec<&str> = rest.split_whitespace().collect();
                let stat = words.first().and_then(|w| Stat::parse(w));
                let delta = words.get(1).and_then(|w| w.trim_start_matches('+').parse::<i32>().ok());
                let turns = match words.get(2..) {
                    Some([]) | None => Some(None),
                    Some(["for", n]) | Some(["for", n, "turns" | "turn"]) => n.parse::<u32>().ok().filter(|n| *n > 0).map(Some),
                    _ => None,
                };
                match (stat, delta, turns) {
                    (Some(stat), Some(delta), Some(turns)) => Some(Node::Effect { effect: Effect::Stat { stat, delta, turns }, line: no }),
                    _ => {
                        self.err(no, "Write '~ stat nerve -2' or '~ stat wits +1 for 3 turns'");
                        None
                    }
                }
            }
            "" => {
                self.err(no, "A '~' line needs a command, like '~ give stone'");
                None
            }
            _ => {
                self.err(no, format!("Unknown command '~ {word}' (try if, test, give, take, set, unset or stat)"));
                self.children(indent);
                None
            }
        }
    }

    fn cond(&mut self, s: &str, no: u32) -> crate::story::Expr {
        match parse_expr(s) {
            Ok(e) => e,
            Err(e) => {
                self.err(no, e);
                crate::story::Expr::Const { value: false }
            }
        }
    }

    fn if_node(&mut self, rest: &str, no: u32, indent: usize) -> Node {
        let first = self.cond(rest, no);
        let body = self.children(indent);
        let mut branches = vec![(first, body)];
        let mut otherwise = Vec::new();
        while let Some(next) = self.next_nonblank() {
            if next.indent != indent {
                break;
            }
            let text = next.text.clone();
            let no = next.no;
            let Some(cmd) = text.strip_prefix('~').map(str::trim) else { break };
            if let Some(c) = cmd.strip_prefix("elif ").or_else(|| cmd.strip_prefix("else if ")) {
                self.skip_blank();
                self.pos += 1;
                let e = self.cond(c, no);
                let body = self.children(indent);
                branches.push((e, body));
            } else if cmd == "else" {
                self.skip_blank();
                self.pos += 1;
                otherwise = self.children(indent);
                break;
            } else {
                break;
            }
        }
        Node::If { branches, otherwise, line: no }
    }

    fn test_node(&mut self, rest: &str, no: u32, indent: usize) -> Option<Node> {
        // test agility [+ Stealth | with "Sleight of Hand"] [- 2 | + 2]
        let (rest, modifier) = split_modifier(rest);
        if modifier.abs() > MAX_MODIFIER {
            self.err(no, format!("A roll can be made at most {MAX_MODIFIER} harder or easier"));
        }
        let (stat_word, prof) = match rest.split_once(['+', ' ']) {
            Some((s, p)) => {
                let p = p.trim();
                let p = p.strip_prefix('+').unwrap_or(p).trim();
                let p = p.strip_prefix("with ").unwrap_or(p).trim().trim_matches('"');
                (s.trim(), (!p.is_empty()).then(|| p.to_string()))
            }
            None => (rest, None),
        };
        let Some(stat) = Stat::parse(stat_word) else {
            self.err(no, format!("'~ test' needs a stat: {}", Stat::ALL.map(|s| s.name()).join(", ")));
            self.children(indent);
            return None;
        };
        let mut outcomes: [Option<Vec<Node>>; 4] = Default::default();
        let child_indent = match self.next_nonblank() {
            Some(l) if l.indent > indent => l.indent,
            _ => {
                self.err(no, "A test needs outcomes indented under it: crit:, success:, partial:, fail:");
                return None;
            }
        };
        while let Some(l) = self.next_nonblank() {
            if l.indent != child_indent {
                if l.indent > child_indent {
                    let n = l.no;
                    self.err(n, "Outcome lines like 'success:' should line up with each other");
                    self.skip_blank();
                    self.pos += 1;
                    continue;
                }
                break;
            }
            let text = l.text.clone();
            let lno = l.no;
            self.skip_blank();
            self.pos += 1;
            let Some((labels, inline)) = text.split_once(':') else {
                self.err(lno, "Expected an outcome like 'success:' or 'crit, success:'");
                self.children(child_indent);
                continue;
            };
            let mut slots = Vec::new();
            for label in labels.split(',').map(str::trim) {
                let slot = match label {
                    "crit" | "critical" => 0,
                    "success" => 1,
                    "partial" => 2,
                    "fail" | "failure" => 3,
                    _ => {
                        self.err(lno, format!("'{label}' is not an outcome (use crit, success, partial or fail)"));
                        continue;
                    }
                };
                if outcomes[slot].is_some() || slots.contains(&slot) {
                    self.err(lno, format!("The '{label}' outcome is written twice"));
                }
                slots.push(slot);
            }
            let mut body = Vec::new();
            let (text, shorthand) = self.split_shorthand(inline.trim(), lno);
            if !text.is_empty() {
                match parse_inline(&text) {
                    Ok(parts) => body.push(Node::Text { parts, line: lno }),
                    Err(e) => self.err(lno, e),
                }
            }
            body.append(&mut self.children(child_indent));
            // A flow written on the label line runs after any nested lines.
            if let Some(f) = shorthand {
                body.push(Node::Flow { flow: f, line: lno });
            }
            for s in slots {
                outcomes[s] = Some(body.clone());
            }
        }
        let [crit, success, partial, fail] = outcomes;
        let (Some(success), Some(fail)) = (success, fail) else {
            self.err(no, "A test needs at least 'success:' and 'fail:' outcomes");
            return None;
        };
        Some(Node::Test {
            line: no,
            stat,
            proficiency: prof,
            modifier: modifier.clamp(-MAX_MODIFIER, MAX_MODIFIER),
            crit: crit.unwrap_or_else(|| success.clone()),
            partial: partial.unwrap_or_else(|| success.clone()),
            success,
            fail,
        })
    }

    /// Splits `Some text -> scene` into the text and the flow; a line that is only a flow
    /// gives empty text.
    fn split_shorthand(&mut self, s: &str, no: u32) -> (String, Option<Flow>) {
        if s.starts_with("->") || s.starts_with("=>") || s == "<-" {
            return (String::new(), self.flow(s, no).flatten());
        }
        if let Some(text) = s.strip_suffix(" <-") {
            return (text.trim_end().to_string(), Some(Flow::Return));
        }
        let idx = [" -> ", " => "].iter().filter_map(|a| s.find(a)).min();
        match idx {
            Some(i) => {
                let flow = self.flow(s[i..].trim(), no).flatten();
                (s[..i].trim_end().to_string(), flow)
            }
            None => (s.to_string(), None),
        }
    }

    /// Reads `[once, show]` at the start of `rest`, if it is there, and returns what follows.
    fn choice_tags<'a>(&mut self, rest: &'a str, no: u32, once: &mut bool, show_locked: &mut bool) -> Option<&'a str> {
        let Some(r) = rest.strip_prefix('[') else { return Some(rest) };
        let Some((tags, after)) = r.split_once(']') else {
            self.err(no, "A '[' after '*' needs a closing ']'");
            return None;
        };
        for tag in tags.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            match tag {
                "once" => *once = true,
                "show" => *show_locked = true,
                _ => self.err(no, format!("Unknown choice tag '{tag}' (use once or show)")),
            }
        }
        Some(after.trim_start())
    }

    fn choice(&mut self, line_text: &str, no: u32) -> Option<Choice> {
        let mut once = false;
        let mut show_locked = false;
        let mut rest = self.choice_tags(line_text[1..].trim_start(), no, &mut once, &mut show_locked)?;
        let mut condition = None;
        if let Some(r) = rest.strip_prefix("(if ") {
            // Find the matching ')'.
            let mut depth = 1;
            let mut end = None;
            let mut in_str = false;
            for (i, c) in r.char_indices() {
                match c {
                    '"' => in_str = !in_str,
                    '(' if !in_str => depth += 1,
                    ')' if !in_str => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(end) = end else {
                self.err(no, "A '(if ...' condition needs a closing ')'");
                return None;
            };
            condition = Some(self.cond(&r[..end], no));
            // Tags may also come after the condition: `* (if has key) [once] Open it`.
            rest = self.choice_tags(r[end + 1..].trim_start(), no, &mut once, &mut show_locked)?;
        }
        let (text, shorthand) = self.split_shorthand(rest, no);
        if text.is_empty() {
            self.err(no, "A choice needs some text for the player to pick");
            return None;
        }
        let text = match parse_inline(&text) {
            Ok(t) => t,
            Err(e) => {
                self.err(no, e);
                return None;
            }
        };
        let mut body = self.children(0);
        if let Some(f) = shorthand {
            body.push(Node::Flow { flow: f, line: no });
        }
        Some(Choice { line: no, text, condition, show_locked, once, body })
    }

    fn scene(&mut self, id: String, no: u32) -> Scene {
        let body = self.block(0);
        let mut choices = Vec::new();
        loop {
            self.skip_blank();
            let Some(l) = self.peek() else { break };
            if is_scene_header(&l.text) {
                break;
            }
            let text = l.text.clone();
            let lno = l.no;
            if l.indent == 0 && is_choice(&text) {
                self.pos += 1;
                if let Some(c) = self.choice(&text, lno) {
                    choices.push(c);
                }
            } else {
                self.err(lno, "Text after the choices: move it above the first '*', or indent it under a choice");
                self.pos += 1;
            }
        }
        Scene { id, line: no, body, choices }
    }

    /// Reads `key = Name, key = Name` for the `setting` header line, checking each key and name.
    fn renames(&mut self, no: u32, setting: &str, value: &str, keys: &[&str], example: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for part in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let Some((key, name)) = part.split_once('=') else {
                self.err(no, format!("Write '{setting}' as pairs, like '{setting}: {example}'"));
                continue;
            };
            let (key, name) = (key.trim().to_lowercase(), name.trim());
            if !keys.contains(&key.as_str()) {
                self.err(no, format!("'{key}' isn't one of the {setting} (use {})", keys.join(", ")));
            } else if name.is_empty() || name.chars().count() > crate::story::MAX_LABEL {
                self.err(no, format!("Give '{key}' a name of 1 to {} characters", crate::story::MAX_LABEL));
            } else if out.insert(key.clone(), name.to_string()).is_some() {
                self.err(no, format!("'{key}' is named twice"));
            }
        }
        out
    }

    fn header(&mut self, meta: &mut Meta, start: &mut Option<(String, u32)>, profs: &mut Vec<String>, items: &mut BTreeMap<String, Item>) {
        // Skill descriptions wait for the whole header: the skills list may come after them.
        let mut notes: Vec<(String, String, u32)> = Vec::new();
        loop {
            self.skip_blank();
            let Some(l) = self.peek() else { break };
            if is_scene_header(&l.text) {
                break;
            }
            let text = l.text.clone();
            let no = l.no;
            let indent = l.indent;
            self.pos += 1;
            if let Some(rest) = text.strip_prefix("item ") {
                let Some((id, name)) = rest.split_once(':') else {
                    self.err(no, "Write items as 'item stone: Sturdy Stone'");
                    continue;
                };
                let (id, name) = (id.trim(), name.trim());
                if !valid_id(id) || name.is_empty() {
                    self.err(no, "Write items as 'item stone: Sturdy Stone'");
                    continue;
                }
                let mut desc = Vec::new();
                while let Some(d) = self.peek() {
                    if d.blank() || d.indent <= indent {
                        break;
                    }
                    desc.push(d.text.clone());
                    self.pos += 1;
                }
                if items.contains_key(id) {
                    self.err(no, format!("The item '{id}' is declared twice"));
                }
                let (icon, name) = crate::story::split_icon(name);
                items.insert(id.into(), Item { id: id.into(), name: name.into(), description: desc.join(" "), icon });
                continue;
            }
            // `skill Stealth: Moving without being seen.` (but `skill picks:` is the picks setting).
            if let Some((name, note)) = text.strip_prefix("skill ").and_then(|r| r.split_once(':'))
                && !name.trim().eq_ignore_ascii_case("picks")
            {
                let (name, note) = (name.trim(), note.trim());
                if name.is_empty() || note.is_empty() {
                    self.err(no, "Write skill descriptions as 'skill Stealth: Moving without being seen.'");
                } else if note.chars().count() > crate::story::MAX_SKILL_NOTE {
                    self.err(no, format!("Keep a skill's description to {} characters", crate::story::MAX_SKILL_NOTE));
                } else {
                    notes.push((name.to_string(), note.to_string(), no));
                }
                continue;
            }
            let Some((key, value)) = text.split_once(':') else {
                self.err(no, "Before the first scene, write settings like 'title: My Story' (scenes start with '== name')");
                continue;
            };
            let value = value.trim().to_string();
            let list = || value.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
            match key.trim().to_ascii_lowercase().as_str() {
                "title" => meta.title = value,
                "id" => meta.id = value,
                "author" | "by" => meta.author = value,
                "blurb" | "about" => meta.blurb = value,
                "tags" => meta.tags = list().into_iter().map(|t| t.to_lowercase()).collect(),
                "start" => *start = Some((value, no)),
                "proficiencies" | "skills" => *profs = list(),
                "picks" | "pick" | "skill picks" => match value.parse::<usize>() {
                    Ok(n) if n <= MAX_SKILL_PICKS => meta.picks = Some(n),
                    _ => self.err(no, format!("'picks' is how many skills a character chooses: a number from 0 to {MAX_SKILL_PICKS}")),
                },
                "font" => match crate::story::font_named(&value) {
                    Some(f) => meta.font = Some(f.to_string()),
                    None => self.err(no, format!("'font' is one of: {}", crate::story::FONTS.join(", "))),
                },
                "color" | "colour" => match one_of(&value, &crate::story::COLORS) {
                    Some(c) => meta.color = Some(c),
                    None => self.err(no, format!("'color' is one of: {}", crate::story::COLORS.join(", "))),
                },
                "page" => match one_of(&value, &crate::story::PAGES) {
                    Some(p) => meta.page = Some(p),
                    None => self.err(no, format!("'page' is one of: {}", crate::story::PAGES.join(", "))),
                },
                "cover" => {
                    if crate::story::is_icon(&value) {
                        meta.cover = Some(value);
                    } else {
                        self.err(no, "'cover' is an emoji, like 'cover: 🏮'");
                    }
                }
                "note" | "dedication" => meta.note = value,
                "stats" => {
                    let keys: Vec<&str> = crate::character::Stat::ALL.iter().map(|s| s.name()).collect();
                    meta.names.stats = self.renames(no, "stats", &value, &keys, "might = Hull, wits = Sensors");
                }
                "builds" => {
                    let keys: Vec<&str> = crate::character::BUILD_KEYS.to_vec();
                    meta.names.builds = self.renames(no, "builds", &value, &keys, "bruiser = Marine, sage = Engineer");
                }
                "outcomes" => {
                    meta.names.outcomes =
                        self.renames(no, "outcomes", &value, &crate::story::OUTCOMES, "crit = Clean hit, fail = Miss");
                }
                other => self.err(
                    no,
                    format!("Unknown setting '{other}' (use title, id, author, blurb, tags, start, skills, picks, font, color, page, cover, note, stats, builds or outcomes)"),
                ),
            }
        }
        for (name, note, no) in notes {
            // Keyed by the name as the skills list spells it.
            let Some(listed) = profs.iter().find(|p| p.eq_ignore_ascii_case(&name)) else {
                self.err(no, format!("'{name}' has a description but isn't in this story's skills list"));
                continue;
            };
            if meta.skill_notes.insert(listed.clone(), note).is_some() {
                self.err(no, format!("'{listed}' is described twice"));
            }
        }
    }
}

/// The largest difficulty a `~ test` line can add or take away.
const MAX_MODIFIER: i32 = 10;

/// Splits a trailing `- 2` or `+ 2` off a test line, giving the rest and the modifier
/// (0 when there is none). A skill name ending in a number keeps it: `+ Level 2`.
fn split_modifier(rest: &str) -> (&str, i32) {
    let t = rest.trim_end();
    let digits = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return (rest, 0);
    }
    let (head, num) = t.split_at(t.len() - digits);
    let head = head.trim_end();
    let sign = match head.chars().last() {
        Some('-') => -1,
        Some('+') => 1,
        _ => return (rest, 0),
    };
    let n: i32 = num.parse().unwrap_or(i32::MAX / 2);
    (head[..head.len() - 1].trim_end(), sign * n)
}

/// Matches `value` to one of `options`, ignoring case.
fn one_of(value: &str, options: &[&str]) -> Option<String> {
    let v = value.trim().to_lowercase();
    options.iter().find(|o| **o == v).map(|o| o.to_string())
}

pub fn parse(source: &str) -> (Story, Vec<Diagnostic>) {
    let mut p = Parser { lines: lines(source), pos: 0, diags: Vec::new() };
    let mut meta = Meta::default();
    let mut start = None;
    let mut proficiencies = Vec::new();
    let mut items = BTreeMap::new();
    p.header(&mut meta, &mut start, &mut proficiencies, &mut items);

    let mut scenes: BTreeMap<String, Scene> = BTreeMap::new();
    let mut global_choices = Vec::new();
    let mut first_scene = None;
    while let Some(l) = p.peek() {
        let no = l.no;
        let name = l.text.trim_start_matches('=').trim_end_matches('=').trim().to_string();
        p.pos += 1;
        if name == GLOBAL_SCENE {
            let scene = p.scene(name, no);
            if !scene.body.is_empty() {
                p.err(no, "The '== *' section only holds choices that appear in every scene");
            }
            global_choices.extend(scene.choices);
            continue;
        }
        if !valid_id(&name) {
            p.err(no, format!("'{name}' is not a valid scene name: use letters, numbers, _ and -"));
        }
        let scene = p.scene(name.clone(), no);
        if scenes.contains_key(&name) {
            p.err(no, format!("There are two scenes called '{name}'"));
            continue;
        }
        first_scene.get_or_insert(name.clone());
        scenes.insert(name, scene);
    }

    if meta.title.trim().is_empty() {
        p.err(1, "The story needs a title: add 'title: ...' at the top");
    }
    if meta.id.is_empty() {
        meta.id = super::slugify(&meta.title);
    } else if !valid_id(&meta.id) {
        p.err(1, "The id may only use letters, numbers, _ and -");
    }
    let start = match start {
        Some((s, no)) => {
            if !scenes.contains_key(&s) {
                p.err(no, format!("The start scene '{s}' does not exist"));
            }
            s
        }
        None => match first_scene {
            Some(s) => s,
            None => {
                p.err(1, "The story has no scenes yet: start one with '== name'");
                String::new()
            }
        },
    };
    let story = Story { meta, start, proficiencies, items, scenes, global_choices };
    (story, p.diags)
}
