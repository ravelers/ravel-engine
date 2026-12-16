//! Whole-story checks that need every scene parsed: links, items, proficiencies,
//! variables and reachability.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::story::{Choice, Effect, Expr, Flow, Inline, Node, Operand, Story};

use super::{Diagnostic, Severity};

struct Checker<'a> {
    story: &'a Story,
    diags: Vec<Diagnostic>,
    /// Variables that are set somewhere, and the first line that reads each one.
    written: BTreeSet<String>,
    read: BTreeMap<String, u32>,
    /// Items some effect gives, and items something checks for or takes.
    given: BTreeSet<String>,
    used: BTreeSet<String>,
    /// Proficiencies a test or condition looks at, lowercased.
    tested: BTreeSet<String>,
    /// Every line that gives, takes, checks or sets an item, skill or flag.
    uses: Vec<(Kind, String, Use)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Item,
    Skill,
    Flag,
}

#[derive(Clone, Debug, Serialize)]
pub struct Use {
    pub line: u32,
    /// gives, takes, checks, rolls, sets or reads.
    pub how: &'static str,
}

/// An item, skill or flag, where it is declared and every line that touches it.
#[derive(Clone, Debug, Serialize)]
pub struct Thing {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub declared: Option<u32>,
    pub uses: Vec<Use>,
}

impl<'a> Checker<'a> {
    fn new(story: &'a Story) -> Self {
        Checker {
            story,
            diags: Vec::new(),
            written: BTreeSet::new(),
            read: BTreeMap::new(),
            given: BTreeSet::new(),
            used: BTreeSet::new(),
            tested: BTreeSet::new(),
            uses: Vec::new(),
        }
    }

    fn note(&mut self, kind: Kind, name: &str, line: u32, how: &'static str) {
        self.uses.push((kind, name.to_string(), Use { line, how }));
    }

    /// Visits every scene and every-scene choice, sorted by line.
    fn visit_all(&mut self) {
        let mut scenes: Vec<_> = self.story.scenes.values().collect();
        scenes.sort_by_key(|s| s.line);
        for s in scenes {
            self.nodes(&s.body);
            for ch in &s.choices {
                self.choice(ch);
            }
        }
        for ch in &self.story.global_choices {
            self.choice(ch);
        }
    }
    fn err(&mut self, line: u32, message: String) {
        self.diags.push(Diagnostic { line, severity: Severity::Error, message });
    }

    fn warn(&mut self, line: u32, message: String) {
        self.diags.push(Diagnostic { line, severity: Severity::Warning, message });
    }

    fn item(&mut self, id: &str, line: u32) {
        if !self.story.items.contains_key(id) {
            self.err(line, format!("Unknown item '{id}': declare it at the top with 'item {id}: Name'"));
        }
    }

    fn scene_ref(&mut self, id: &str, line: u32) {
        if !self.story.scenes.contains_key(id) {
            self.err(line, format!("There is no scene called '{id}'"));
        }
    }

    fn used_item(&mut self, id: &str, line: u32, how: &'static str) {
        self.used.insert(id.to_string());
        self.note(Kind::Item, id, line, how);
        self.item(id, line);
    }

    fn proficiency(&mut self, p: &str, line: u32, how: &'static str) {
        self.tested.insert(p.to_lowercase());
        let name = self.story.proficiencies.iter().find(|x| x.eq_ignore_ascii_case(p)).cloned().unwrap_or_else(|| p.to_string());
        self.note(Kind::Skill, &name, line, how);
        if !self.story.proficiencies.iter().any(|x| x.eq_ignore_ascii_case(p)) {
            self.err(line, format!("'{p}' is not in this story's proficiencies list"));
        }
    }

    fn operand(&mut self, o: &Operand, line: u32) {
        match o {
            Operand::Var { name } => {
                self.read.entry(name.clone()).or_insert(line);
                self.note(Kind::Flag, name, line, "reads");
            }
            Operand::Count { item } => self.used_item(item, line, "checks"),
            Operand::Visits { scene } => self.scene_ref(scene, line),
            _ => {}
        }
    }

    fn expr(&mut self, e: &Expr, line: u32) {
        match e {
            Expr::Not { expr } => self.expr(expr, line),
            Expr::And { all } => all.iter().for_each(|e| self.expr(e, line)),
            Expr::Or { any } => any.iter().for_each(|e| self.expr(e, line)),
            Expr::Compare { left, right, .. } => {
                self.operand(left, line);
                self.operand(right, line);
            }
            Expr::Truthy { operand } => self.operand(operand, line),
            Expr::Has { item, .. } => self.used_item(item, line, "checks"),
            Expr::Knows { proficiency } => self.proficiency(proficiency, line, "checks"),
            Expr::Visited { scene } => self.scene_ref(scene, line),
            Expr::Const { .. } => {}
        }
    }

    fn inline(&mut self, parts: &[Inline], line: u32) {
        for p in parts {
            match p {
                Inline::Value { operand } => self.operand(operand, line),
                Inline::If { condition, then, otherwise } => {
                    self.expr(condition, line);
                    self.inline(then, line);
                    self.inline(otherwise, line);
                }
                _ => {}
            }
        }
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for n in nodes {
            match n {
                Node::Text { parts, line } => self.inline(parts, *line),
                Node::Break => {}
                Node::If { branches, otherwise, line } => {
                    for (cond, body) in branches {
                        self.expr(cond, *line);
                        self.nodes(body);
                    }
                    self.nodes(otherwise);
                }
                Node::Effect { effect, line } => match effect {
                    Effect::Give { item, .. } => {
                        self.given.insert(item.clone());
                        self.note(Kind::Item, item, *line, "gives");
                        self.item(item, *line);
                    }
                    Effect::Take { item, .. } => self.used_item(item, *line, "takes"),
                    Effect::Set { var, .. } | Effect::Add { var, .. } | Effect::Unset { var } => {
                        self.written.insert(var.clone());
                        self.note(Kind::Flag, var, *line, "sets");
                    }
                    Effect::Stat { .. } => {}
                },
                Node::Test { proficiency, crit, success, partial, fail, line, .. } => {
                    if let Some(p) = proficiency {
                        self.proficiency(p, *line, "rolls");
                    }
                    for b in [crit, success, partial, fail] {
                        self.nodes(b);
                    }
                }
                Node::Flow { flow, line } => {
                    if let Flow::Goto { scene } | Flow::Visit { scene } = flow {
                        self.scene_ref(scene, *line);
                    }
                }
            }
        }
    }

    fn choice(&mut self, c: &Choice) {
        if let Some(e) = &c.condition {
            self.expr(e, c.line);
        }
        self.inline(&c.text, c.line);
        self.nodes(&c.body);
    }
}

/// True if the nodes always reach a flow, whichever branch runs.
fn always_flows(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| match n {
        Node::Flow { .. } => true,
        Node::If { branches, otherwise, .. } => branches.iter().all(|(_, b)| always_flows(b)) && always_flows(otherwise),
        Node::Test { crit, success, partial, fail, .. } => [crit, success, partial, fail].iter().all(|b| always_flows(b)),
        _ => false,
    })
}

/// The 1-based line of the first header line that `matches`, or 1.
fn header_line(source: &str, matches: impl Fn(&str) -> bool) -> u32 {
    source.lines().position(|l| matches(l.trim())).map_or(1, |i| i as u32 + 1)
}

/// Items nobody can get or nothing ever looks at, and skills no roll or condition uses.
fn unused(c: &mut Checker, source: &str) {
    for (id, item) in &c.story.items {
        let line =
            header_line(source, |l| l.strip_prefix("item ").is_some_and(|rest| rest.split(':').next().is_some_and(|k| k.trim() == id)));
        let (given, used) = (c.given.contains(id), c.used.contains(id));
        let message = match (given, used) {
            (false, false) => format!("The item '{}' is never given or used", item.name),
            (false, true) => format!("The story checks for '{}', but nothing gives it to the player", item.name),
            (true, false) => format!("Players can get '{}', but nothing checks for it or takes it", item.name),
            (true, true) => continue,
        };
        c.diags.push(Diagnostic { line, severity: Severity::Warning, message });
    }
    if let Some(picks) = c.story.meta.picks {
        let at = header_line(source, |l| {
            l.split_once(':').is_some_and(|(k, _)| matches!(k.trim().to_ascii_lowercase().as_str(), "picks" | "pick" | "skill picks"))
        });
        let listed = c.story.proficiencies.len();
        if picks > listed {
            c.err(at, format!("Characters pick {picks} skills, but the story lists {listed}; list more skills or lower 'picks'"));
        } else if picks == 0 && listed > 0 {
            c.warn(at, "'picks: 0' means nobody has a skill, so skill bonuses never apply".to_string());
        }
    }
    let line = header_line(source, |l| l.starts_with("proficiencies:") || l.starts_with("skills:"));
    let untested: Vec<String> = c.story.proficiencies.iter().filter(|p| !c.tested.contains(&p.to_lowercase())).cloned().collect();
    for p in untested {
        c.warn(line, format!("Players can pick the skill '{p}', but no roll or condition uses it"));
    }
}

/// Every item, skill and flag in the story, with where it's declared and each line that uses it.
pub fn things(story: &Story, source: &str) -> Vec<Thing> {
    let mut c = Checker::new(story);
    c.visit_all();
    let mut out: BTreeMap<(Kind, String), Thing> = BTreeMap::new();
    for (id, item) in &story.items {
        let declared =
            header_line(source, |l| l.strip_prefix("item ").is_some_and(|rest| rest.split(':').next().is_some_and(|k| k.trim() == id)));
        let thing = Thing {
            kind: Kind::Item,
            id: id.clone(),
            name: item.name.clone(),
            icon: item.icon.clone(),
            declared: Some(declared),
            uses: Vec::new(),
        };
        out.insert((Kind::Item, id.clone()), thing);
    }
    let skills_line = header_line(source, |l| l.starts_with("proficiencies:") || l.starts_with("skills:"));
    for p in &story.proficiencies {
        let thing = Thing { kind: Kind::Skill, id: p.clone(), name: p.clone(), icon: None, declared: Some(skills_line), uses: Vec::new() };
        out.insert((Kind::Skill, p.clone()), thing);
    }
    for (kind, id, u) in c.uses {
        out.entry((kind, id.clone()))
            .or_insert_with(|| Thing { kind, name: id.clone(), id, icon: None, declared: None, uses: Vec::new() })
            .uses
            .push(u);
    }
    let mut list: Vec<Thing> = out.into_values().collect();
    for t in &mut list {
        t.uses.sort_by_key(|u| u.line);
        t.uses.dedup_by(|a, b| a.line == b.line && a.how == b.how);
    }
    list
}

pub fn check(story: &Story, source: &str) -> Vec<Diagnostic> {
    let mut c = Checker::new(story);
    c.visit_all();

    let mut scenes: Vec<_> = story.scenes.values().collect();
    scenes.sort_by_key(|s| s.line);
    for s in &scenes {
        let has_open_choice =
            s.choices.iter().any(|ch| ch.condition.is_none()) || story.global_choices.iter().any(|ch| ch.condition.is_none());
        if !always_flows(&s.body) && !has_open_choice {
            if s.choices.is_empty() {
                c.warn(s.line, format!("Scene '{}' has no choices and doesn't end the story; add choices or '-> END'", s.id));
            } else {
                c.warn(s.line, format!("Every choice in '{}' has a condition; if none apply, the story gets stuck", s.id));
            }
        }
    }
    unused(&mut c, source);

    let unset: Vec<(String, u32)> = c.read.iter().filter(|(v, _)| !c.written.contains(*v)).map(|(v, l)| (v.clone(), *l)).collect();
    for (v, line) in unset {
        c.warn(line, format!("'{v}' is read but never set (is it a typo, or a missing item or stat?)"));
    }

    // Reachability from the start scene.
    let mut reachable = BTreeSet::new();
    let mut queue = vec![story.start.clone()];
    let mut global_targets = Vec::new();
    for ch in &story.global_choices {
        Story::targets(&ch.body, &mut global_targets);
    }
    queue.extend(global_targets.into_iter().map(|(s, _)| s));
    while let Some(id) = queue.pop() {
        if !reachable.insert(id.clone()) {
            continue;
        }
        let Some(s) = story.scenes.get(&id) else { continue };
        let mut t = Vec::new();
        Story::targets(&s.body, &mut t);
        for ch in &s.choices {
            Story::targets(&ch.body, &mut t);
        }
        queue.extend(t.into_iter().map(|(s, _)| s));
    }
    for s in &scenes {
        if !reachable.contains(&s.id) {
            c.warn(s.line, format!("No path leads to scene '{}'", s.id));
        }
    }
    c.diags
}
