//! `ravel`: check, play and stress-test Ravel Script stories from the terminal.
//!
//!   ravel check <file>...           report errors and warnings
//!   ravel play <file> [archetype]   play in the terminal
//!   ravel walk <file> [runs]        play many random games and report endings and dead ends

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::process::ExitCode;

use ravel::character::{Character, Pronouns, archetypes, proficiency_pick};
use ravel::engine::{Block, EndingKind, Session};
use ravel::script::{Severity, compile};
use ravel::story::Story;

fn load(path: &str) -> Result<Story, String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let compiled = compile(&src);
    for d in &compiled.diagnostics {
        eprintln!("{path}:{d}");
    }
    compiled.story.ok_or_else(|| format!("{path}: has errors"))
}

/// A character of the given archetype with the `pick`th pair of the story's proficiencies.
fn character(story: &Story, archetype: &str, pick: usize) -> Result<Character, String> {
    let a = archetypes().into_iter().find(|a| a.key == archetype).ok_or_else(|| format!("Unknown archetype '{archetype}'"))?;
    Ok(Character {
        name: a.name.to_string(),
        pronouns: Pronouns::they(),
        stats: a.stats,
        proficiencies: proficiency_pick(&story.proficiencies, story.skill_picks(), pick),
    })
}

fn check(paths: &[String]) -> ExitCode {
    let mut ok = true;
    for path in paths {
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{path}: {e}");
                ok = false;
                continue;
            }
        };
        let c = compile(&src);
        for d in &c.diagnostics {
            println!("{path}:{d}");
        }
        match &c.story {
            Some(s) => {
                let words: usize = src.split_whitespace().count();
                println!("{path}: ok: \"{}\", {} scenes, {} endings, ~{words} words", s.meta.title, s.scenes.len(), s.endings().len());
            }
            None => {
                ok = false;
                println!("{path}: {} errors", c.errors().count());
            }
        }
        if c.diagnostics.iter().any(|d| d.severity == Severity::Warning) {
            println!("{path}: {} warnings", c.diagnostics.iter().filter(|d| d.severity == Severity::Warning).count());
        }
    }
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn print_page(session: &Session, story: &Story) {
    let view = session.view(story);
    println!();
    for b in &view.page {
        match b {
            Block::Paragraph { text } => println!("{text}\n"),
            Block::Roll { roll } => println!(
                "  [{} roll: d20 {} {:+} stat {:+} skill {:+} difficulty = {} → {:?}]\n",
                roll.stat.label(),
                roll.die,
                roll.stat_bonus,
                roll.proficiency_bonus,
                roll.modifier,
                roll.total,
                roll.outcome
            ),
        }
    }
    if let Some(e) = &view.ending {
        match e.kind {
            EndingKind::Ending => println!("— THE END{} —", e.title.as_ref().map(|t| format!(": {t}")).unwrap_or_default()),
            EndingKind::DeadEnd => println!("— The story can't go on from here. —"),
        }
        return;
    }
    for (n, c) in view.choices.iter().enumerate() {
        match &c.hint {
            Some(h) => println!("  {}. {} ({h})", n + 1, c.text),
            None => println!("  {}. {}", n + 1, c.text),
        }
    }
}

fn play(path: &str, archetype: &str) -> Result<(), String> {
    let story = load(path)?;
    let character = character(&story, archetype, rand::random::<u16>() as usize)?;
    println!("{}: playing as a {archetype}, skilled in {}", story.meta.title, character.proficiencies.join(" and "));
    let mut session = Session::start(&story, character, rand::random());
    let stdin = std::io::stdin();
    loop {
        print_page(&session, &story);
        if session.finished() {
            return Ok(());
        }
        let view = session.view(&story);
        print!("> ");
        std::io::stdout().flush().ok();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Ok(());
        }
        let picked = line.trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| view.choices.get(i));
        match picked {
            Some(c) if c.enabled => {
                if let Err(e) = session.choose(&story, view.turn, c.id) {
                    println!("({e})");
                }
            }
            Some(_) => println!("(That choice is locked.)"),
            None => println!("(Type the number of a choice.)"),
        }
    }
}

fn walk(path: &str, runs: u32) -> Result<(), String> {
    let story = load(path)?;
    let report = ravel::walk::walk(&story, runs, 0)?;
    let longest = report.runs.iter().map(|r| r.turns).max().unwrap_or(0);
    println!("{}: {runs} random runs, average {:.1} turns, longest {longest}", story.meta.title, report.average_turns);
    let mut tally: BTreeMap<String, u32> = BTreeMap::new();
    for r in &report.runs {
        let key = match r.outcome {
            ravel::walk::Outcome::Ending => r.ending.clone().unwrap_or_else(|| "(untitled ending)".into()),
            ravel::walk::Outcome::DeadEnd => format!("DEAD END in '{}'", r.scene.as_deref().unwrap_or("?")),
            ravel::walk::Outcome::Circling => format!("(still going after {} turns)", ravel::walk::MAX_TURNS),
        };
        *tally.entry(key).or_insert(0) += 1;
    }
    for (e, n) in &tally {
        println!("  {n:>5}  {e}");
    }
    if !report.missed.is_empty() {
        println!("  endings never reached: {:?}", report.missed);
    }
    if !report.unvisited.is_empty() {
        println!("  scenes never visited: {:?}", report.unvisited);
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") if args.len() > 1 => return check(&args[1..]),
        Some("play") if args.len() > 1 => play(&args[1], args.get(2).map_or("wanderer", String::as_str)),
        Some("walk") if args.len() > 1 => walk(&args[1], args.get(2).and_then(|n| n.parse().ok()).unwrap_or(2000)),
        _ => {
            eprintln!(
                "usage:\n  ravel check <file>...\n  ravel play <file> [bruiser|sneak|sage|charmer|wanderer]\n  ravel walk <file> [runs]"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
