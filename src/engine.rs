//! Runs a story. A `Session` is plain data that can be saved as JSON between turns;
//! `Session::view` describes the current page and `Session::choose` advances it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::character::{Character, Pronouns, Stat, Stats};
use crate::dice::{self, Outcome, Roll};
use crate::story::{Choice, CmpOp, Effect, Expr, Flow, GLOBAL_SCENE, Inline, Node, Operand, PronounCase, Story, Value, Verb};

/// Scene entries one choice may chain through before the engine gives up.
const MAX_REDIRECTS: usize = 64;
/// Visits deep a story may nest before the engine gives up.
const MAX_STACK: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatMod {
    pub stat: Stat,
    pub delta: i32,
    /// Last turn whose choice still counts this change; `None` lasts for the rest of the story.
    pub until: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Paragraph { text: String },
    Roll { roll: Roll },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndingKind {
    /// The story reached an ending the author wrote.
    Ending,
    /// The story reached a scene with no available choices.
    DeadEnd,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ending {
    pub kind: EndingKind,
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub seed: u64,
    pub rolls: u64,
    pub turn: u32,
    pub character: Character,
    pub mods: Vec<StatMod>,
    pub vars: BTreeMap<String, Value>,
    pub inventory: BTreeMap<String, u32>,
    pub visits: BTreeMap<String, u32>,
    /// Keys of once-only choices that were taken.
    pub taken: BTreeSet<String>,
    /// Scene stack; the last entry is the current scene.
    pub stack: Vec<String>,
    pub page: Vec<Block>,
    pub ending: Option<Ending>,
    /// Choice ids taken so far, in order.
    pub history: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChoiceView {
    pub id: usize,
    pub text: String,
    pub enabled: bool,
    pub hint: Option<String>,
    /// Offered in every scene (from the story's `== *` section).
    pub global: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StatView {
    pub stat: Stat,
    pub label: String,
    pub base: i32,
    pub value: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemView {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub turn: u32,
    pub scene: Option<String>,
    pub page: Vec<Block>,
    pub choices: Vec<ChoiceView>,
    pub name: String,
    pub pronouns: Pronouns,
    pub stats: Vec<StatView>,
    pub proficiencies: Vec<String>,
    pub inventory: Vec<ItemView>,
    pub ending: Option<Ending>,
}

#[derive(Debug, PartialEq)]
pub enum ChooseError {
    Finished,
    StaleTurn { expected: u32 },
    Unavailable,
}

impl std::fmt::Display for ChooseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChooseError::Finished => write!(f, "the story has ended"),
            ChooseError::StaleTurn { expected } => {
                write!(f, "that choice belongs to an earlier page (current turn is {expected})")
            }
            ChooseError::Unavailable => write!(f, "that choice is not available"),
        }
    }
}

impl std::error::Error for ChooseError {}

/// Collects a turn's output into paragraphs and rolls.
struct Out {
    blocks: Vec<Block>,
    current: String,
}

impl Out {
    fn new() -> Self {
        Out { blocks: Vec::new(), current: String::new() }
    }

    fn text(&mut self, s: &str) {
        let s = s.trim();
        if s.is_empty() {
            return;
        }
        if !self.current.is_empty() {
            self.current.push(' ');
        }
        self.current.push_str(s);
    }

    fn flush(&mut self) {
        if !self.current.is_empty() {
            let text = std::mem::take(&mut self.current);
            self.blocks.push(Block::Paragraph { text });
        }
    }

    fn roll(&mut self, roll: Roll) {
        self.flush();
        self.blocks.push(Block::Roll { roll });
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush();
        self.blocks
    }
}

impl Session {
    /// Starts a story. The character must already be valid for this story.
    pub fn start(story: &Story, character: Character, seed: u64) -> Session {
        let mut s = Session {
            seed,
            rolls: 0,
            turn: 0,
            character,
            mods: Vec::new(),
            vars: BTreeMap::new(),
            inventory: BTreeMap::new(),
            visits: BTreeMap::new(),
            taken: BTreeSet::new(),
            stack: Vec::new(),
            page: Vec::new(),
            ending: None,
            history: Vec::new(),
        };
        let mut out = Out::new();
        s.run_flow(story, Some(Flow::Goto { scene: story.start.clone() }), &mut out);
        s.page = out.finish();
        s.check_dead_end(story);
        s
    }

    pub fn finished(&self) -> bool {
        self.ending.is_some()
    }

    pub fn current_scene(&self) -> Option<&str> {
        self.stack.last().map(String::as_str)
    }

    pub fn stat(&self, stat: Stat) -> i32 {
        self.character.stats.get(stat) + self.mods.iter().filter(|m| m.stat == stat).map(|m| m.delta).sum::<i32>()
    }

    pub fn effective_stats(&self) -> Stats {
        let mut s = self.character.stats.clone();
        for st in Stat::ALL {
            *s.get_mut(st) = self.stat(st);
        }
        s
    }

    fn knows(&self, proficiency: &str) -> bool {
        self.character.proficiencies.iter().any(|p| p.eq_ignore_ascii_case(proficiency))
    }

    /// Choices of the current scene followed by the global ones, with their ids.
    fn choice_list<'a>(&self, story: &'a Story) -> Vec<(usize, String, &'a Choice)> {
        let Some(scene) = self.current_scene().and_then(|id| story.scenes.get(id)) else {
            return Vec::new();
        };
        let mut list: Vec<(usize, String, &Choice)> =
            scene.choices.iter().enumerate().map(|(i, c)| (i, format!("{}#{i}", scene.id), c)).collect();
        let n = list.len();
        list.extend(story.global_choices.iter().enumerate().map(|(i, c)| (n + i, format!("{GLOBAL_SCENE}#{i}"), c)));
        list
    }

    fn available(&self, key: &str, c: &Choice) -> bool {
        !(c.once && self.taken.contains(key)) && c.condition.as_ref().is_none_or(|e| self.eval(e))
    }

    pub fn view(&self, story: &Story) -> View {
        let mut choices = Vec::new();
        if !self.finished() {
            for (id, key, c) in self.choice_list(story) {
                if c.once && self.taken.contains(&key) {
                    continue;
                }
                let enabled = c.condition.as_ref().is_none_or(|e| self.eval(e));
                if !enabled && !c.show_locked {
                    continue;
                }
                choices.push(ChoiceView {
                    id,
                    text: self.render_inline(&c.text),
                    enabled,
                    hint: if enabled { None } else { c.condition.as_ref().map(|e| describe(e, story)) },
                    global: key.starts_with(GLOBAL_SCENE),
                });
            }
        }
        let mut inventory: Vec<ItemView> = self
            .inventory
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(id, n)| {
                let item = story.items.get(id);
                ItemView {
                    id: id.clone(),
                    name: item.map_or_else(|| id.clone(), |i| i.name.clone()),
                    description: item.map(|i| i.description.clone()).unwrap_or_default(),
                    icon: item.and_then(|i| i.icon.clone()),
                    count: *n,
                }
            })
            .collect();
        inventory.sort_by(|a, b| a.name.cmp(&b.name));
        View {
            turn: self.turn,
            scene: self.current_scene().map(String::from),
            page: self.page.clone(),
            choices,
            name: self.character.name.clone(),
            pronouns: self.character.pronouns.clone(),
            stats: Stat::ALL
                .iter()
                .map(|s| StatView { stat: *s, label: story.stat_label(*s), base: self.character.stats.get(*s), value: self.stat(*s) })
                .collect(),
            proficiencies: self.character.proficiencies.clone(),
            inventory,
            ending: self.ending.clone(),
        }
    }

    /// Takes choice `id` from the page shown at `turn`.
    pub fn choose(&mut self, story: &Story, turn: u32, id: usize) -> Result<(), ChooseError> {
        if self.finished() {
            return Err(ChooseError::Finished);
        }
        if turn != self.turn {
            return Err(ChooseError::StaleTurn { expected: self.turn });
        }
        let list = self.choice_list(story);
        let Some((_, key, choice)) = list.into_iter().find(|(i, _, _)| *i == id) else {
            return Err(ChooseError::Unavailable);
        };
        if !self.available(&key, choice) {
            return Err(ChooseError::Unavailable);
        }
        if choice.once {
            self.taken.insert(key);
        }
        self.history.push(id);
        self.turn += 1;

        self.expire_mods(self.turn);

        let mut out = Out::new();
        let flow = self.exec(&choice.body, &mut out);
        if flow.is_some() {
            self.run_flow(story, flow, &mut out);
        }
        self.expire_mods(self.turn + 1);
        let page = out.finish();
        if !page.is_empty() {
            self.page = page;
        }
        self.check_dead_end(story);
        Ok(())
    }

    /// Drops changes that no longer cover the choice processed at `turn`.
    fn expire_mods(&mut self, turn: u32) {
        self.mods.retain(|m| m.until.is_none_or(|u| u >= turn));
    }

    fn check_dead_end(&mut self, story: &Story) {
        if self.finished() {
            return;
        }
        let any = self.choice_list(story).iter().any(|(_, key, c)| self.available(key, c));
        if !any {
            self.ending = Some(Ending { kind: EndingKind::DeadEnd, title: None });
        }
    }

    fn end(&mut self, title: Option<String>) {
        self.ending = Some(Ending { kind: EndingKind::Ending, title });
    }

    /// Follows flow until a scene settles or the story ends.
    fn run_flow(&mut self, story: &Story, mut flow: Option<Flow>, out: &mut Out) {
        let mut hops = 0;
        while let Some(f) = flow.take() {
            hops += 1;
            if hops > MAX_REDIRECTS {
                out.text("(The story loops on itself here and cannot continue.)");
                self.ending = Some(Ending { kind: EndingKind::DeadEnd, title: None });
                return;
            }
            let target = match f {
                Flow::End { title } => {
                    self.end(title);
                    return;
                }
                Flow::Goto { scene } => {
                    self.stack.pop();
                    self.stack.push(scene.clone());
                    scene
                }
                Flow::Visit { scene } => {
                    if self.stack.len() >= MAX_STACK {
                        out.text("(The story nests too deeply here and cannot continue.)");
                        self.ending = Some(Ending { kind: EndingKind::DeadEnd, title: None });
                        return;
                    }
                    self.stack.push(scene.clone());
                    scene
                }
                Flow::Return => {
                    self.stack.pop();
                    match self.stack.last() {
                        Some(s) => s.clone(),
                        None => {
                            self.end(None);
                            return;
                        }
                    }
                }
                Flow::Again => match self.stack.last() {
                    Some(s) => s.clone(),
                    None => {
                        self.end(None);
                        return;
                    }
                },
            };
            let Some(scene) = story.scenes.get(&target) else {
                out.text(&format!("(Missing scene \"{target}\".)"));
                self.ending = Some(Ending { kind: EndingKind::DeadEnd, title: None });
                return;
            };
            *self.visits.entry(target).or_insert(0) += 1;
            out.flush();
            flow = self.exec(&scene.body, out);
        }
    }

    /// Runs nodes in order; returns the first flow reached.
    fn exec(&mut self, nodes: &[Node], out: &mut Out) -> Option<Flow> {
        for node in nodes {
            match node {
                Node::Text { parts, .. } => {
                    let s = self.render_inline(parts);
                    out.text(&s);
                }
                Node::Break => out.flush(),
                Node::If { branches, otherwise, .. } => {
                    let body = branches.iter().find(|(cond, _)| self.eval(cond)).map(|(_, b)| b).unwrap_or(otherwise);
                    if let Some(f) = self.exec(body, out) {
                        return Some(f);
                    }
                }
                Node::Effect { effect, .. } => self.apply(effect),
                Node::Test { stat, proficiency, modifier, crit, success, partial, fail, .. } => {
                    let proficient = proficiency.as_deref().is_some_and(|p| self.knows(p));
                    let roll = dice::roll(self.seed, self.rolls, *stat, self.stat(*stat), proficiency.clone(), proficient, *modifier);
                    self.rolls += 1;
                    let body = match roll.outcome {
                        Outcome::Crit => crit,
                        Outcome::Success => success,
                        Outcome::Partial => partial,
                        Outcome::Fail => fail,
                    };
                    out.roll(roll);
                    if let Some(f) = self.exec(body, out) {
                        return Some(f);
                    }
                }
                Node::Flow { flow, .. } => return Some(flow.clone()),
            }
        }
        None
    }

    fn apply(&mut self, effect: &Effect) {
        match effect {
            Effect::Give { item, count } => *self.inventory.entry(item.clone()).or_insert(0) += count,
            Effect::Take { item, count } => {
                if let Some(n) = self.inventory.get_mut(item) {
                    *n = n.saturating_sub(*count);
                    if *n == 0 {
                        self.inventory.remove(item);
                    }
                }
            }
            Effect::Set { var, value } => {
                self.vars.insert(var.clone(), value.clone());
            }
            Effect::Add { var, amount } => {
                let current = match self.vars.get(var) {
                    Some(Value::Int(i)) => *i,
                    _ => 0,
                };
                self.vars.insert(var.clone(), Value::Int(current.saturating_add(*amount)));
            }
            Effect::Unset { var } => {
                self.vars.remove(var);
            }
            Effect::Stat { stat, delta, turns } => self.mods.push(StatMod {
                stat: *stat,
                delta: *delta,
                // `turn` is the page about to be shown, so this covers its choice and the N-1 after.
                until: turns.map(|t| self.turn + t),
            }),
        }
    }

    fn operand(&self, o: &Operand) -> Option<Value> {
        match o {
            Operand::Int { value } => Some(Value::Int(*value)),
            Operand::Str { value } => Some(Value::Str(value.clone())),
            Operand::Stat { stat } => Some(Value::Int(self.stat(*stat) as i64)),
            Operand::Var { name } => self.vars.get(name).cloned(),
            Operand::Count { item } => Some(Value::Int(*self.inventory.get(item).unwrap_or(&0) as i64)),
            Operand::Visits { scene } => Some(Value::Int(*self.visits.get(scene).unwrap_or(&0) as i64)),
        }
    }

    pub fn eval(&self, e: &Expr) -> bool {
        match e {
            Expr::Const { value } => *value,
            Expr::Not { expr } => !self.eval(expr),
            Expr::And { all } => all.iter().all(|e| self.eval(e)),
            Expr::Or { any } => any.iter().any(|e| self.eval(e)),
            Expr::Truthy { operand } => self.operand(operand).is_some_and(|v| v.truthy()),
            Expr::Has { item, count } => self.inventory.get(item).copied().unwrap_or(0) >= *count,
            Expr::Knows { proficiency } => self.knows(proficiency),
            Expr::Visited { scene } => self.visits.get(scene).copied().unwrap_or(0) > 0,
            Expr::Compare { left, op, right } => {
                let l = self.operand(left);
                let r = self.operand(right);
                compare(l, *op, r)
            }
        }
    }

    pub fn render_inline(&self, parts: &[Inline]) -> String {
        let mut s = String::new();
        self.render_into(parts, &mut s);
        s
    }

    fn render_into(&self, parts: &[Inline], s: &mut String) {
        let p = &self.character.pronouns;
        for part in parts {
            match part {
                Inline::Text { text } => s.push_str(text),
                Inline::Name => s.push_str(&self.character.name),
                Inline::Pronoun { case, capital } => {
                    let w = match case {
                        PronounCase::Subject => &p.subject,
                        PronounCase::Object => &p.object,
                        PronounCase::Possessive => &p.possessive,
                        PronounCase::Reflexive => &p.reflexive,
                    };
                    push_cased(s, w, *capital);
                }
                Inline::Verb { verb, capital } => {
                    let w = match (verb, p.plural) {
                        (Verb::Is, false) => "is",
                        (Verb::Is, true) => "are",
                        (Verb::Was, false) => "was",
                        (Verb::Was, true) => "were",
                        (Verb::Has, false) => "has",
                        (Verb::Has, true) => "have",
                        (Verb::Does, false) => "does",
                        (Verb::Does, true) => "do",
                    };
                    push_cased(s, w, *capital);
                }
                Inline::Value { operand } => {
                    let v = self.operand(operand).map(|v| v.display()).unwrap_or_else(|| "0".into());
                    s.push_str(&v);
                }
                Inline::If { condition, then, otherwise } => {
                    let branch = if self.eval(condition) { then } else { otherwise };
                    self.render_into(branch, s);
                }
            }
        }
    }
}

fn push_cased(s: &mut String, w: &str, capital: bool) {
    if capital {
        let mut c = w.chars();
        if let Some(first) = c.next() {
            s.extend(first.to_uppercase());
            s.push_str(c.as_str());
        }
    } else {
        s.push_str(w);
    }
}

fn compare(l: Option<Value>, op: CmpOp, r: Option<Value>) -> bool {
    use std::cmp::Ordering;
    // Unset variables compare as 0 against numbers and "" against text.
    let fill = |v: Option<Value>, other: &Option<Value>| match (v, other) {
        (Some(v), _) => v,
        (None, Some(Value::Str(_))) => Value::Str(String::new()),
        (None, Some(Value::Bool(_))) => Value::Bool(false),
        (None, _) => Value::Int(0),
    };
    let lv = fill(l.clone(), &r);
    let rv = fill(r, &l);
    let ord = match (&lv, &rv) {
        (Value::Int(a), Value::Int(b)) => a.cmp(b),
        (Value::Str(a), Value::Str(b)) => a.cmp(b),
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        _ => return matches!(op, CmpOp::Ne),
    };
    match op {
        CmpOp::Eq => ord == Ordering::Equal,
        CmpOp::Ne => ord != Ordering::Equal,
        CmpOp::Lt => ord == Ordering::Less,
        CmpOp::Le => ord != Ordering::Greater,
        CmpOp::Gt => ord == Ordering::Greater,
        CmpOp::Ge => ord != Ordering::Less,
    }
}

/// A short, player-facing description of what a condition needs.
pub fn describe(e: &Expr, story: &Story) -> String {
    fn item_name(story: &Story, id: &str) -> String {
        story.items.get(id).map_or_else(|| id.replace('_', " "), |i| i.name.clone())
    }
    fn inner(e: &Expr, story: &Story) -> Option<String> {
        match e {
            Expr::Compare { left: Operand::Stat { stat }, op, right: Operand::Int { value } } => match op {
                CmpOp::Ge => Some(format!("{} {value}", story.stat_label(*stat))),
                CmpOp::Gt => Some(format!("{} {}", story.stat_label(*stat), value + 1)),
                CmpOp::Le => Some(format!("{} {value} or less", story.stat_label(*stat))),
                CmpOp::Lt => Some(format!("{} below {value}", story.stat_label(*stat))),
                _ => None,
            },
            Expr::Has { item, count } => {
                Some(if *count > 1 { format!("{count} × {}", item_name(story, item)) } else { item_name(story, item) })
            }
            Expr::Knows { proficiency } => Some(proficiency.clone()),
            Expr::And { all } => {
                let parts: Option<Vec<String>> = all.iter().map(|e| inner(e, story)).collect();
                parts.map(|p| p.join(", "))
            }
            Expr::Or { any } => {
                // Name the options a player can see; hidden story flags become "another way".
                let mut parts: Vec<String> = any.iter().filter_map(|e| inner(e, story)).collect();
                if parts.is_empty() {
                    return None;
                }
                if parts.len() < any.len() {
                    parts.push("another way".into());
                }
                Some(parts.join(" or "))
            }
            _ => None,
        }
    }
    match inner(e, story) {
        Some(s) => format!("Needs {s}"),
        None => "Locked".into(),
    }
}
