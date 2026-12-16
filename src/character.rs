//! Player characters: stats, point-buy validation, pronouns and preset archetypes.

use serde::{Deserialize, Serialize};

pub const MIN_STAT: i32 = 8;
pub const MAX_STAT: i32 = 16;
/// Points available when buying stats.
pub const POINT_BUDGET: i32 = 20;
/// Cost of each stat value; 10 is free, lower values refund points.
const STAT_COST: [(i32, i32); 9] = [(8, -2), (9, -1), (10, 0), (11, 1), (12, 2), (13, 4), (14, 7), (15, 11), (16, 16)];
/// Skills a character picks when the story doesn't set `picks`.
pub const DEFAULT_SKILL_PICKS: usize = 2;
/// The most a story's `picks` setting allows.
pub const MAX_SKILL_PICKS: usize = 6;
pub const MAX_NAME_LEN: usize = 32;
/// The ready-made builds' keys, which a story can rename with `builds:`.
pub const BUILD_KEYS: [&str; 5] = ["bruiser", "sneak", "sage", "charmer", "wanderer"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stat {
    Might,
    Agility,
    Endurance,
    Wits,
    Nerve,
    Presence,
}

impl Stat {
    pub const ALL: [Stat; 6] = [Stat::Might, Stat::Agility, Stat::Endurance, Stat::Wits, Stat::Nerve, Stat::Presence];

    pub fn name(self) -> &'static str {
        match self {
            Stat::Might => "might",
            Stat::Agility => "agility",
            Stat::Endurance => "endurance",
            Stat::Wits => "wits",
            Stat::Nerve => "nerve",
            Stat::Presence => "presence",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Stat::Might => "Might",
            Stat::Agility => "Agility",
            Stat::Endurance => "Endurance",
            Stat::Wits => "Wits",
            Stat::Nerve => "Nerve",
            Stat::Presence => "Presence",
        }
    }

    pub fn parse(s: &str) -> Option<Stat> {
        Stat::ALL.into_iter().find(|st| st.name() == s.to_ascii_lowercase())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub might: i32,
    pub agility: i32,
    pub endurance: i32,
    pub wits: i32,
    pub nerve: i32,
    pub presence: i32,
}

impl Stats {
    pub fn get(&self, stat: Stat) -> i32 {
        match stat {
            Stat::Might => self.might,
            Stat::Agility => self.agility,
            Stat::Endurance => self.endurance,
            Stat::Wits => self.wits,
            Stat::Nerve => self.nerve,
            Stat::Presence => self.presence,
        }
    }

    pub fn get_mut(&mut self, stat: Stat) -> &mut i32 {
        match stat {
            Stat::Might => &mut self.might,
            Stat::Agility => &mut self.agility,
            Stat::Endurance => &mut self.endurance,
            Stat::Wits => &mut self.wits,
            Stat::Nerve => &mut self.nerve,
            Stat::Presence => &mut self.presence,
        }
    }

    pub fn cost(&self) -> i32 {
        Stat::ALL
            .iter()
            .map(|s| {
                let v = self.get(*s);
                STAT_COST.iter().find(|(val, _)| *val == v).map_or(0, |(_, c)| *c)
            })
            .sum()
    }

    pub fn validate(&self) -> Result<(), String> {
        for s in Stat::ALL {
            let v = self.get(s);
            if !(MIN_STAT..=MAX_STAT).contains(&v) {
                return Err(format!("{} must be between {MIN_STAT} and {MAX_STAT}", s.label()));
            }
        }
        let cost = self.cost();
        if cost > POINT_BUDGET {
            return Err(format!("Stats cost {cost} points, the budget is {POINT_BUDGET}"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pronouns {
    pub subject: String,
    pub object: String,
    pub possessive: String,
    pub reflexive: String,
    /// Plural pronouns take plural verbs ("they are").
    #[serde(default)]
    pub plural: bool,
}

impl Pronouns {
    fn new(s: &str, o: &str, p: &str, r: &str, plural: bool) -> Self {
        Pronouns { subject: s.into(), object: o.into(), possessive: p.into(), reflexive: r.into(), plural }
    }
    pub fn he() -> Self {
        Self::new("he", "him", "his", "himself", false)
    }
    pub fn she() -> Self {
        Self::new("she", "her", "her", "herself", false)
    }
    pub fn they() -> Self {
        Self::new("they", "them", "their", "themself", true)
    }
    pub fn it() -> Self {
        Self::new("it", "it", "its", "itself", false)
    }
    pub fn preset(key: &str) -> Option<Self> {
        match key {
            "he" => Some(Self::he()),
            "she" => Some(Self::she()),
            "they" => Some(Self::they()),
            "it" => Some(Self::it()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub name: String,
    pub pronouns: Pronouns,
    pub stats: Stats,
    pub proficiencies: Vec<String>,
}

impl Character {
    /// Checks the character against the point-buy rules, a story's skill list and how many
    /// of those skills it lets a character pick.
    pub fn validate(&self, allowed_proficiencies: &[String], picks: usize) -> Result<(), String> {
        self.stats.validate()?;
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
            return Err(format!("Name must be 1 to {MAX_NAME_LEN} characters"));
        }
        if self.proficiencies.len() > picks {
            return Err(match picks {
                0 => "This story doesn't let characters pick skills".to_string(),
                1 => "Pick at most 1 skill".to_string(),
                n => format!("Pick at most {n} skills"),
            });
        }
        for (i, p) in self.proficiencies.iter().enumerate() {
            if !allowed_proficiencies.iter().any(|a| a.eq_ignore_ascii_case(p)) {
                return Err(format!("This story has no skill called {p}"));
            }
            if self.proficiencies[..i].iter().any(|q| q.eq_ignore_ascii_case(p)) {
                return Err(format!("{p} is picked twice"));
            }
        }
        for field in [&self.pronouns.subject, &self.pronouns.object, &self.pronouns.possessive, &self.pronouns.reflexive] {
            if field.trim().is_empty() || field.len() > 16 {
                return Err("Pronouns must be 1 to 16 characters each".into());
            }
        }
        Ok(())
    }
}

/// The `n`th set of `picks` skills from a story's list, cycling through every combination,
/// so automated play-testing tries each one in turn.
pub fn proficiency_pick(all: &[String], picks: usize, n: usize) -> Vec<String> {
    if all.len() <= picks {
        return all.to_vec();
    }
    // Walk combinations in lexicographic order; lists are short, so this stays cheap.
    let mut idx: Vec<usize> = (0..picks).collect();
    let mut combos: Vec<Vec<usize>> = Vec::new();
    loop {
        combos.push(idx.clone());
        let Some(i) = (0..picks).rev().find(|&i| idx[i] != i + all.len() - picks) else { break };
        idx[i] += 1;
        for j in i + 1..picks {
            idx[j] = idx[j - 1] + 1;
        }
    }
    combos[n % combos.len()].iter().map(|&i| all[i].clone()).collect()
}

/// A ready-made build, for quick play and for picking a starting point.
#[derive(Clone, Debug, Serialize)]
pub struct Archetype {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub stats: Stats,
}

pub fn archetypes() -> Vec<Archetype> {
    let s = |might, agility, endurance, wits, nerve, presence| Stats { might, agility, endurance, wits, nerve, presence };
    vec![
        Archetype {
            key: "bruiser",
            name: "Bruiser",
            description: "Strong, sturdy, and not one for overthinking.",
            stats: s(16, 10, 13, 8, 12, 8),
        },
        Archetype { key: "sneak", name: "Sneak", description: "Quick hands, quiet feet, steady nerves.", stats: s(8, 16, 10, 12, 12, 10) },
        Archetype {
            key: "sage",
            name: "Sage",
            description: "Sharp-eyed and well-read. Prefers to think first.",
            stats: s(8, 10, 11, 16, 11, 12),
        },
        Archetype {
            key: "charmer",
            name: "Charmer",
            description: "Talks their way in, and usually out again.",
            stats: s(8, 10, 10, 12, 12, 16),
        },
        Archetype {
            key: "wanderer",
            name: "Wanderer",
            description: "A bit of everything. Ready for most things.",
            stats: s(13, 13, 12, 13, 11, 12),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archetypes_fit_the_budget() {
        for a in archetypes() {
            assert!(a.stats.validate().is_ok(), "{} is invalid: {:?}", a.key, a.stats.validate());
        }
    }

    #[test]
    fn rejects_overspent_and_out_of_range_stats() {
        let mut s = archetypes()[0].stats.clone();
        s.wits = 16;
        assert!(s.validate().is_err());
        s.wits = 7;
        assert!(s.validate().is_err());
    }

    #[test]
    fn rejects_unknown_proficiency() {
        let c = Character {
            name: "Gary".into(),
            pronouns: Pronouns::he(),
            stats: archetypes()[0].stats.clone(),
            proficiencies: vec!["Juggling".into()],
        };
        assert!(c.validate(&["Stealth".into()], 2).is_err());
        assert!(c.validate(&["juggling".into()], 2).is_ok());
        assert!(c.validate(&["juggling".into()], 0).is_err(), "picks: 0 allows no skills");
    }

    #[test]
    fn skill_picks_cover_every_combination() {
        let all: Vec<String> = ["A", "B", "C", "D"].iter().map(|s| s.to_string()).collect();
        let threes: std::collections::BTreeSet<Vec<String>> = (0..4).map(|n| proficiency_pick(&all, 3, n)).collect();
        assert_eq!(threes.len(), 4, "4 choose 3");
        assert_eq!(proficiency_pick(&all, 1, 2), ["C"]);
        assert_eq!(proficiency_pick(&all, 0, 5), Vec::<String>::new());
        assert_eq!(proficiency_pick(&all, 6, 0), all);
        let twos: std::collections::BTreeSet<Vec<String>> = (0..6).map(|n| proficiency_pick(&all, 2, n)).collect();
        assert_eq!(twos.len(), 6, "4 choose 2");
    }
}
