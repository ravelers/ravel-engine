//! The compiled form of a story. Authors write Ravel Script (see `script`), which
//! compiles to these types; the engine runs them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::character::Stat;

/// Scene name that holds choices offered in every scene.
pub const GLOBAL_SCENE: &str = "*";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Story {
    pub meta: Meta,
    pub start: String,
    pub proficiencies: Vec<String>,
    pub items: BTreeMap<String, Item>,
    pub scenes: BTreeMap<String, Scene>,
    pub global_choices: Vec<Choice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub id: String,
    pub title: String,
    pub author: String,
    pub blurb: String,
    pub tags: Vec<String>,
    /// How many skills a character picks; unset means `DEFAULT_SKILL_PICKS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picks: Option<usize>,
    /// The typeface the story is read in, one of `FONTS`; unset means "book".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The box colour, one of `COLORS`; unset means one picked from the story's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// What the story is printed on, one of `PAGES`; unset means "paper".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// An emoji printed on the box lid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// A few words from the writer, shown on the story's page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The writer's names for stats, ready-made builds and roll outcomes, by their usual key.
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    /// One-line descriptions of skills, keyed by the name in the skills list: `skill Stealth: Moving unseen.`
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skill_notes: BTreeMap<String, String>,
}

/// The writer's own words for the parts of the game every story shares.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Names {
    /// Stat key (might, wits…) to the name players see.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<String, String>,
    /// Build key (bruiser, sage…) to the name on its token.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builds: BTreeMap<String, String>,
    /// Outcome key (crit, success, partial, fail) to the word shown on a roll.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outcomes: BTreeMap<String, String>,
}

impl Names {
    pub fn is_empty(&self) -> bool {
        self.stats.is_empty() && self.builds.is_empty() && self.outcomes.is_empty()
    }
}

/// Box colours a writer can choose, the same six the site uses.
pub const COLORS: [&str; 6] = ["vermilion", "mustard", "teal", "cobalt", "plum", "rose"];
/// What a story can be printed on.
pub const PAGES: [&str; 4] = ["paper", "white", "parchment", "night"];
/// Roll outcomes a writer can rename.
pub const OUTCOMES: [&str; 4] = ["crit", "success", "partial", "fail"];
/// The longest name a writer can give a stat, build or outcome.
pub const MAX_LABEL: usize = 18;
/// The longest description a skill can have: one line on the character sheet.
pub const MAX_SKILL_NOTE: usize = 90;

/// How a story looks, for the pages that show it.
#[derive(Clone, Debug, Serialize)]
pub struct Look {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    /// One-line descriptions of skills, shown beside them on the character sheet.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub skills: BTreeMap<String, String>,
}

impl Story {
    pub fn look(&self) -> Look {
        let m = &self.meta;
        Look {
            font: m.font.clone(),
            color: m.color.clone(),
            page: m.page.clone(),
            cover: m.cover.clone(),
            names: m.names.clone(),
            skills: m.skill_notes.clone(),
        }
    }

    /// What players call a stat in this story.
    pub fn stat_label(&self, stat: Stat) -> String {
        self.meta.names.stats.get(stat.name()).cloned().unwrap_or_else(|| stat.label().to_string())
    }
}

/// An emoji, or a short run of them, as a writer types it for an icon.
pub fn is_icon(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && !s.is_ascii() && !s.chars().any(|c| c.is_alphanumeric() || c.is_whitespace())
}

/// The typefaces a story can be read in.
pub const FONTS: [&str; 6] = ["book", "sans-serif", "monospace", "typewriter", "display", "handwritten"];

/// Matches a writer's `font:` value to one of `FONTS`, allowing a few short spellings.
pub fn font_named(value: &str) -> Option<&'static str> {
    let v = value.trim().to_lowercase();
    let v = match v.as_str() {
        "serif" => "book",
        "sans" => "sans-serif",
        "mono" => "monospace",
        "hand" | "handwriting" => "handwritten",
        other => other,
    };
    FONTS.into_iter().find(|f| *f == v)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub description: String,
    /// An emoji shown on the item's token, written before the name: `item key: 🗝️ Brass Key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Splits a leading emoji off an item name: "🗝️ Brass Key" gives (Some("🗝️"), "Brass Key").
/// The first word counts as an icon when it has no letters or digits and isn't plain ASCII.
pub fn split_icon(name: &str) -> (Option<String>, &str) {
    let name = name.trim();
    let Some((first, rest)) = name.split_once(char::is_whitespace) else { return (None, name) };
    if is_icon(first) && !rest.trim().is_empty() { (Some(first.to_string()), rest.trim()) } else { (None, name) }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    pub line: u32,
    /// Runs on entering the scene: text is shown, effects apply, flow can redirect.
    pub body: Vec<Node>,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub line: u32,
    pub text: Vec<Inline>,
    pub condition: Option<Expr>,
    /// Shown greyed out, with a hint, when the condition fails.
    pub show_locked: bool,
    /// Disappears after it has been taken once.
    pub once: bool,
    pub body: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum Node {
    /// One line of prose; consecutive lines join into a paragraph.
    Text {
        parts: Vec<Inline>,
        line: u32,
    },
    /// Paragraph break.
    Break,
    If {
        branches: Vec<(Expr, Vec<Node>)>,
        otherwise: Vec<Node>,
        line: u32,
    },
    Effect {
        effect: Effect,
        line: u32,
    },
    Test {
        line: u32,
        stat: Stat,
        proficiency: Option<String>,
        /// Added to the total: `- 2` makes the roll harder, `+ 2` easier.
        modifier: i32,
        crit: Vec<Node>,
        success: Vec<Node>,
        partial: Vec<Node>,
        fail: Vec<Node>,
    },
    Flow {
        flow: Flow,
        line: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "to", rename_all = "snake_case")]
pub enum Flow {
    /// Move to a scene, replacing the current one.
    Goto { scene: String },
    /// Enter a scene on top of the current one; `Return` comes back.
    Visit { scene: String },
    /// Leave a visited scene and re-enter the one below it.
    Return,
    /// Re-enter the current scene.
    Again,
    /// Finish the story, optionally naming the ending.
    End { title: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    Give {
        item: String,
        count: u32,
    },
    Take {
        item: String,
        count: u32,
    },
    Set {
        var: String,
        value: Value,
    },
    Add {
        var: String,
        amount: i64,
    },
    Unset {
        var: String,
    },
    /// Changes a stat, permanently or for a number of turns.
    Stat {
        stat: Stat,
        delta: i32,
        turns: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Str(String),
}

impl Value {
    pub fn truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Str(s) => !s.is_empty(),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Value::Bool(b) => b.to_string(),
            Value::Int(i) => i.to_string(),
            Value::Str(s) => s.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PronounCase {
    Subject,
    Object,
    Possessive,
    Reflexive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verb {
    Is,
    Was,
    Has,
    Does,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "inline", rename_all = "snake_case")]
pub enum Inline {
    Text {
        text: String,
    },
    Name,
    Pronoun {
        case: PronounCase,
        capital: bool,
    },
    /// A verb that agrees with the character's pronouns ("is"/"are").
    Verb {
        verb: Verb,
        capital: bool,
    },
    Value {
        operand: Operand,
    },
    If {
        condition: Expr,
        then: Vec<Inline>,
        otherwise: Vec<Inline>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Expr {
    Const { value: bool },
    Not { expr: Box<Expr> },
    And { all: Vec<Expr> },
    Or { any: Vec<Expr> },
    Compare { left: Operand, op: CmpOp, right: Operand },
    Truthy { operand: Operand },
    Has { item: String, count: u32 },
    Knows { proficiency: String },
    Visited { scene: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CmpOp {
    pub fn symbol(self) -> &'static str {
        match self {
            CmpOp::Eq => "==",
            CmpOp::Ne => "!=",
            CmpOp::Lt => "<",
            CmpOp::Le => "<=",
            CmpOp::Gt => ">",
            CmpOp::Ge => ">=",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operand", rename_all = "snake_case")]
pub enum Operand {
    Int { value: i64 },
    Str { value: String },
    Stat { stat: Stat },
    Var { name: String },
    Count { item: String },
    Visits { scene: String },
}

impl Story {
    /// How many skills a character picks, never more than the story lists.
    pub fn skill_picks(&self) -> usize {
        self.meta.picks.unwrap_or(crate::character::DEFAULT_SKILL_PICKS).min(self.proficiencies.len())
    }

    /// Every scene a node list can move to.
    pub fn targets(nodes: &[Node], out: &mut Vec<(String, u32)>) {
        for n in nodes {
            match n {
                Node::Flow { flow: Flow::Goto { scene } | Flow::Visit { scene }, line } => out.push((scene.clone(), *line)),
                Node::If { branches, otherwise, .. } => {
                    for (_, b) in branches {
                        Self::targets(b, out);
                    }
                    Self::targets(otherwise, out);
                }
                Node::Test { crit, success, partial, fail, .. } => {
                    for b in [crit, success, partial, fail] {
                        Self::targets(b, out);
                    }
                }
                _ => {}
            }
        }
    }

    /// Titles of every named ending, in the order they appear.
    pub fn endings(&self) -> Vec<String> {
        fn walk(nodes: &[Node], out: &mut Vec<String>) {
            for n in nodes {
                match n {
                    Node::Flow { flow: Flow::End { title: Some(t) }, .. } => {
                        if !out.contains(t) {
                            out.push(t.clone())
                        }
                    }
                    Node::If { branches, otherwise, .. } => {
                        for (_, b) in branches {
                            walk(b, out);
                        }
                        walk(otherwise, out);
                    }
                    Node::Test { crit, success, partial, fail, .. } => {
                        for b in [crit, success, partial, fail] {
                            walk(b, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        let mut scenes: Vec<&Scene> = self.scenes.values().collect();
        scenes.sort_by_key(|s| s.line);
        for s in scenes {
            walk(&s.body, &mut out);
            for c in &s.choices {
                walk(&c.body, &mut out);
            }
        }
        for c in &self.global_choices {
            walk(&c.body, &mut out);
        }
        out
    }
}
