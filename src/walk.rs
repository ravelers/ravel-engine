//! Test runs: random games through a story, to see which endings players reach, which
//! scenes nobody sees and where a story gets stuck.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::character::{Character, Pronouns, archetypes, proficiency_pick};
use crate::engine::{EndingKind, Session};
use crate::story::Story;

/// A game that runs this many turns is reported as going in circles.
pub const MAX_TURNS: u32 = 500;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ending,
    DeadEnd,
    /// Still going after `MAX_TURNS` turns.
    Circling,
}

#[derive(Clone, Debug, Serialize)]
pub struct Run {
    pub archetype: String,
    pub skills: Vec<String>,
    pub outcome: Outcome,
    /// The ending's title, when it has one.
    pub ending: Option<String>,
    /// The scene the game stopped in.
    pub scene: Option<String>,
    pub turns: u32,
    pub rolls: u32,
    /// Scenes in the order the player saw them, repeats collapsed.
    pub path: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub runs: Vec<Run>,
    /// Ending titles and how many runs reached each.
    pub reached: BTreeMap<String, u32>,
    pub missed: Vec<String>,
    pub unvisited: Vec<String>,
    pub average_turns: f64,
}

/// A character of the `n`th archetype in turn, with the next pair of the story's skills.
pub fn test_character(story: &Story, n: usize) -> (String, Character) {
    let all = archetypes();
    let a = &all[n % all.len()];
    let character = Character {
        name: a.name.to_string(),
        pronouns: Pronouns::they(),
        stats: a.stats.clone(),
        proficiencies: proficiency_pick(&story.proficiencies, story.skill_picks(), n),
    };
    (a.name.to_string(), character)
}

/// Plays `runs` random games. `seed` varies the dice and the choices between calls.
pub fn walk(story: &Story, runs: u32, seed: u64) -> Result<Report, String> {
    let mut out = Vec::new();
    let mut reached: BTreeMap<String, u32> = BTreeMap::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for run in 0..runs {
        let (archetype, character) = test_character(story, run as usize);
        let skills = character.proficiencies.clone();
        let mut s = Session::start(story, character, seed.wrapping_add(run as u64).wrapping_mul(7919).wrapping_add(17));
        let mut picker = seed ^ (run as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut path: Vec<String> = Vec::new();
        let mut counted: BTreeMap<String, u32> = BTreeMap::new();
        loop {
            // Scenes passed through during the turn, then the one the turn stopped in.
            let current = s.current_scene().map(String::from);
            for (scene, &n) in &s.visits {
                if counted.get(scene) != Some(&n) && Some(scene) != current.as_ref() {
                    path.push(scene.clone());
                }
            }
            counted = s.visits.clone();
            if let Some(sc) = current
                && path.last() != Some(&sc)
            {
                path.push(sc);
            }
            if s.finished() || s.turn >= MAX_TURNS {
                break;
            }
            let v = s.view(story);
            picker = picker.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            // Players rarely take "every scene" choices like giving up; take them 1 time in 50.
            let local: Vec<_> = v.choices.iter().filter(|c| c.enabled && !c.global).collect();
            let open: Vec<_> = if !local.is_empty() && !(picker >> 20).is_multiple_of(50) {
                local
            } else {
                v.choices.iter().filter(|c| c.enabled).collect()
            };
            if open.is_empty() {
                break;
            }
            let c = open[(picker >> 33) as usize % open.len()];
            s.choose(story, v.turn, c.id).map_err(|e| e.to_string())?;
        }
        seen.extend(s.visits.keys().cloned());
        seen.extend(path.iter().cloned());
        let (outcome, ending) = match &s.ending {
            Some(e) if e.kind == EndingKind::Ending => (Outcome::Ending, e.title.clone()),
            Some(_) => (Outcome::DeadEnd, None),
            None => (Outcome::Circling, None),
        };
        if let Some(t) = &ending {
            *reached.entry(t.clone()).or_insert(0) += 1;
        }
        out.push(Run {
            archetype,
            skills,
            outcome,
            ending,
            scene: s.current_scene().map(String::from).or_else(|| path.last().cloned()),
            turns: s.turn,
            rolls: s.rolls as u32,
            path,
        });
    }
    let missed = story.endings().into_iter().filter(|e| !reached.contains_key(e)).collect();
    let unvisited = story.scenes.keys().filter(|k| !seen.contains(*k)).cloned().collect();
    let average_turns = if out.is_empty() { 0.0 } else { out.iter().map(|r| r.turns as f64).sum::<f64>() / out.len() as f64 };
    Ok(Report { runs: out, reached, missed, unvisited, average_turns })
}
