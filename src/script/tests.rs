use crate::character::{Character, Pronouns, archetypes};
use crate::engine::{Block, EndingKind, Session};
use crate::script::{Severity, compile};
use crate::story::Story;

fn story(src: &str) -> Story {
    let c = compile(src);
    let errors: Vec<_> = c.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "unexpected errors: {errors:#?}");
    c.story.unwrap()
}

fn errors(src: &str) -> Vec<String> {
    compile(src).errors().map(|d| d.to_string()).collect()
}

fn warnings(src: &str) -> Vec<String> {
    compile(src).diagnostics.iter().filter(|d| d.severity == Severity::Warning).map(|d| d.to_string()).collect()
}

fn hero(pronouns: Pronouns, profs: &[&str]) -> Character {
    Character {
        name: "Ada".into(),
        pronouns,
        stats: archetypes()[2].stats.clone(),
        proficiencies: profs.iter().map(|s| s.to_string()).collect(),
    }
}

fn paragraphs(s: &Session) -> Vec<String> {
    s.page
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn pick(s: &mut Session, story: &Story, text: &str) {
    let v = s.view(story);
    let c = v.choices.iter().find(|c| c.text == text).unwrap_or_else(|| panic!("no choice '{text}' in {:?}", v.choices));
    s.choose(story, v.turn, c.id).unwrap();
}

const BASIC: &str = r#"
title: Test Story
proficiencies: Stealth

item key: Brass Key
  Small and cold.

== start
Hello, {name}. {They} {are} here.
Second line of the same paragraph.

A new paragraph.

* Take the key
  ~ give key
  You pocket it.
* (if has key) Open the door -> door
* [show] (if wits >= 18) Solve the riddle -> door

== door
~ if has key
  The key turns.
~ else
  Locked.
~ set opened = 1
Opened: {opened}.

* Leave -> END "Out"
"#;

#[test]
fn renders_text_pronouns_and_paragraphs() {
    let st = story(BASIC);
    let s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    assert_eq!(paragraphs(&s), vec!["Hello, Ada. They are here. Second line of the same paragraph.", "A new paragraph."]);
    let s = Session::start(&st, hero(Pronouns::she(), &[]), 1);
    assert!(paragraphs(&s)[0].starts_with("Hello, Ada. She is here."));
}

#[test]
fn choices_change_state_and_unlock() {
    let st = story(BASIC);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    let v = s.view(&st);
    assert_eq!(v.choices.len(), 2, "hidden locked choice should be absent: {:?}", v.choices);
    assert!(!v.choices[1].enabled);
    assert_eq!(v.choices[1].hint.as_deref(), Some("Needs Wits 18"));
    pick(&mut s, &st, "Take the key");
    assert_eq!(paragraphs(&s), vec!["You pocket it."]);
    pick(&mut s, &st, "Open the door");
    assert_eq!(paragraphs(&s), vec!["The key turns. Opened: 1."]);
    pick(&mut s, &st, "Leave");
    let e = s.ending.clone().unwrap();
    assert_eq!(e.kind, EndingKind::Ending);
    assert_eq!(e.title.as_deref(), Some("Out"));
}

#[test]
fn stale_turns_and_locked_choices_are_rejected() {
    let st = story(BASIC);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    let locked = s.view(&st).choices[1].id;
    assert!(s.choose(&st, 0, locked).is_err());
    assert!(s.choose(&st, 0, 99).is_err());
    s.choose(&st, 0, 0).unwrap();
    assert!(s.choose(&st, 0, 0).is_err(), "turn 0 is stale now");
}

#[test]
fn sessions_round_trip_through_json() {
    let st = story(BASIC);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    s.choose(&st, 0, 0).unwrap();
    let json = serde_json::to_string(&s).unwrap();
    let back: Session = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    let st_json = serde_json::to_string(&st).unwrap();
    let st_back: Story = serde_json::from_str(&st_json).unwrap();
    assert_eq!(st_back, st);
}

#[test]
fn tests_roll_and_branch() {
    let src = r#"
title: Rolls
proficiencies: Stealth
== start
* Sneak
  ~ test agility + Stealth
    crit, success: You slip by. -> win
    partial:
      Almost.
      -> start
    fail: -> lose
== win
* Done -> END "Win"
== lose
* Done -> END "Lose"
"#;
    let st = story(src);
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..200 {
        let mut s = Session::start(&st, hero(Pronouns::they(), &["Stealth"]), seed);
        s.choose(&st, 0, 0).unwrap();
        let roll = s.page.iter().find_map(|b| match b {
            Block::Roll { roll } => Some(roll.clone()),
            _ => None,
        });
        let roll = roll.expect("a roll block");
        assert_eq!(roll.proficiency_bonus, 2);
        match roll.outcome {
            crate::dice::Outcome::Crit | crate::dice::Outcome::Success => {
                assert_eq!(s.current_scene(), Some("win"));
                assert!(paragraphs(&s).contains(&"You slip by.".to_string()));
            }
            crate::dice::Outcome::Fail => assert_eq!(s.current_scene(), Some("lose")),
            crate::dice::Outcome::Partial => assert_eq!(paragraphs(&s), vec!["Almost."]),
        }
        outcomes.insert(format!("{:?}", roll.outcome));
        assert!((1..=20).contains(&roll.die));
    }
    assert_eq!(outcomes.len(), 4, "all outcomes should occur: {outcomes:?}");
}

#[test]
fn test_modifier_changes_the_total() {
    let src = r#"
title: Hard
proficiencies: Sleight of Hand, Level 2
== start
* Harder
  ~ test agility + Sleight of Hand - 3
    success: Yes. -> start
    fail: No. -> start
* Easier
  ~ test wits +2
    success: Yes. -> start
    fail: No. -> start
* Skill ending in a number
  ~ test wits + Level 2
    success: Yes. -> start
    fail: No. -> start
"#;
    let st = story(src);
    let first_roll = |choice: usize| {
        let mut s = Session::start(&st, hero(Pronouns::they(), &["Sleight of Hand"]), 9);
        s.choose(&st, 0, choice).unwrap();
        s.page.iter().find_map(|b| match b {
            Block::Roll { roll } => Some(roll.clone()),
            _ => None,
        }).expect("a roll block")
    };
    let hard = first_roll(0);
    assert_eq!(hard.proficiency.as_deref(), Some("Sleight of Hand"));
    assert_eq!(hard.modifier, -3);
    assert_eq!(hard.total, hard.die + hard.stat_bonus + hard.proficiency_bonus - 3);
    let easy = first_roll(1);
    assert_eq!((easy.proficiency.as_deref(), easy.modifier), (None, 2));
    let level = first_roll(2);
    assert_eq!((level.proficiency.as_deref(), level.modifier), (Some("Level 2"), 0));
}

#[test]
fn test_modifier_has_a_limit() {
    let src = "title: T\n== start\n* Go\n  ~ test might - 11\n    success: -> END\n    fail: -> END\n";
    let c = compile(src);
    assert!(c.errors().any(|d| d.message.contains("at most 10")), "{:?}", c.diagnostics);
}

#[test]
fn temporary_stat_changes_expire() {
    let src = r#"
title: Mods
== start
Wits {wits}.
* Drink -> potion
* Wait -> again
== potion
~ stat wits +2 for 2 turns
Wits {wits}.
* Wait -> start
"#;
    let st = story(src);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    let base = s.stat(crate::character::Stat::Wits);
    pick(&mut s, &st, "Drink");
    assert_eq!(s.stat(crate::character::Stat::Wits), base + 2);
    pick(&mut s, &st, "Wait");
    assert_eq!(s.stat(crate::character::Stat::Wits), base + 2, "still active for its second turn");
    pick(&mut s, &st, "Wait");
    assert_eq!(s.stat(crate::character::Stat::Wits), base, "expired after two choices");
}

#[test]
fn visit_and_return() {
    let src = r#"
title: Visits
== hub
Hub {visits(hub)}.
* Look at the map => map
* Leave -> END
== map
A map.
* Put it back
  <-
"#;
    let st = story(src);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    pick(&mut s, &st, "Look at the map");
    assert_eq!(s.stack, vec!["hub", "map"]);
    pick(&mut s, &st, "Put it back");
    assert_eq!(s.stack, vec!["hub"]);
    assert_eq!(paragraphs(&s), vec!["Hub 2."]);
}

#[test]
fn once_choices_disappear() {
    let src = r#"
title: Once
== start
* [once] Ask about the weather
  Sunny.
* Leave -> END
"#;
    let st = story(src);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    pick(&mut s, &st, "Ask about the weather");
    assert_eq!(s.view(&st).choices.len(), 1);
}

#[test]
fn dead_end_is_detected_at_runtime() {
    let src = r#"
title: Stuck
item key: Key
== start
* Go -> room
== room
* (if has key) Open -> END
"#;
    assert!(warnings(src).iter().any(|w| w.contains("gets stuck")));
    let st = story(src);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    pick(&mut s, &st, "Go");
    assert_eq!(s.ending.unwrap().kind, EndingKind::DeadEnd);
}

#[test]
fn infinite_redirects_stop() {
    let src = r#"
title: Loop
== a
-> b
== b
-> a
"#;
    let st = story(src);
    let s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    assert_eq!(s.ending.unwrap().kind, EndingKind::DeadEnd);
}

#[test]
fn reports_useful_errors_with_lines() {
    let e = errors("title: X\n== start\n* Go -> nowhere\n");
    assert!(e.iter().any(|m| m.contains("line 3") && m.contains("nowhere")), "{e:?}");

    let e = errors("title: X\n== start\nHi\n* Go\n  ~ give lamp\n  -> END\n");
    assert!(e.iter().any(|m| m.contains("line 5") && m.contains("Unknown item 'lamp'")), "{e:?}");

    let e = errors("title: X\n== start\n* Go\n  ~ test luck\n");
    assert!(e.iter().any(|m| m.contains("needs a stat")), "{e:?}");

    let e = errors("title: X\n== start\n* (if wits >=) Go -> END\n");
    assert!(e.iter().any(|m| m.contains("line 3")), "{e:?}");

    let e = errors("title: X\n== start\n* Go -> END\nstray text\n");
    assert!(e.iter().any(|m| m.contains("line 4") && m.contains("after the choices")), "{e:?}");

    let e = errors("== start\n* Go -> END\n");
    assert!(e.iter().any(|m| m.contains("title")), "{e:?}");

    let e = errors("title: X\n== start\n{if wits >= 10: unclosed\n* Go -> END\n");
    assert!(e.iter().any(|m| m.contains("line 3")), "{e:?}");

    let e = errors("title: X\nproficiencies: Stealth\n== start\n* Go\n  ~ test agility + Magic\n    success: -> END\n    fail: -> END\n");
    assert!(e.iter().any(|m| m.contains("Magic")), "{e:?}");
}

#[test]
fn warns_about_unreachable_scenes_and_unset_vars() {
    let w = warnings("title: X\n== start\n{if seen_it: yes}\n* Go -> END\n== orphan\n* Back -> start\n");
    assert!(w.iter().any(|m| m.contains("orphan")), "{w:?}");
    assert!(w.iter().any(|m| m.contains("seen_it")), "{w:?}");
}

#[test]
fn global_choices_appear_everywhere() {
    let src = "title: G\n== start\n* Stay -> again\n== *\n* Quit -> END \"Quit\"\n";
    let st = story(src);
    let s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    let v = s.view(&st);
    assert_eq!(v.choices.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), vec!["Stay", "Quit"]);
}

#[test]
fn author_guide_example_compiles_and_plays() {
    let doc = include_str!("../../docs/ravel-script.md");
    let start = doc.find("```\n").unwrap() + 4;
    let end = start + doc[start..].find("```").unwrap();
    let st = story(&doc[start..end]);
    assert_eq!(st.endings(), vec!["Home Safe", "Lost Till Morning"]);
    let mut s = Session::start(&st, hero(Pronouns::they(), &[]), 3);
    pick(&mut s, &st, "Take the lantern");
    assert_eq!(paragraphs(&s), vec!["It's warm from the last person who held it.", "The lantern shows a narrow path through the trees."]);
}

#[test]
fn readme_example_compiles_and_reaches_both_endings() {
    let doc = include_str!("../../README.md");
    let start = doc.find("```text\n").unwrap() + 8;
    let end = start + doc[start..].find("```").unwrap();
    let st = story(&doc[start..end]);
    assert_eq!(st.endings(), vec!["Home Safe", "Lost Till Morning"]);
}

fn all_story_files() -> Vec<std::path::PathBuf> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "ravel"))
        .collect();
    files.sort();
    files
}

#[test]
fn example_stories_compile_and_survive_random_play() {
    let files = all_story_files();
    assert!(!files.is_empty());
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let c = compile(&src);
        let errs: Vec<_> = c.errors().map(|d| d.to_string()).collect();
        assert!(errs.is_empty(), "{}: {errs:#?}", f.display());
        let st = c.story.unwrap();
        for run in 0..300u64 {
            let arch = &archetypes()[run as usize % archetypes().len()];
            let ch = Character {
                name: "Tester".into(),
                pronouns: Pronouns::they(),
                stats: arch.stats.clone(),
                proficiencies: crate::character::proficiency_pick(&st.proficiencies, st.skill_picks(), run as usize / archetypes().len()),
            };
            let mut s = Session::start(&st, ch, run);
            let mut r = run.wrapping_mul(2654435761).wrapping_add(1);
            while !s.finished() && s.turn < 400 {
                let v = s.view(&st);
                let open: Vec<_> = v.choices.iter().filter(|c| c.enabled).collect();
                assert!(!open.is_empty(), "{}: no open choices in {:?}", f.display(), s.current_scene());
                r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let c = open[(r >> 33) as usize % open.len()];
                s.choose(&st, v.turn, c.id).unwrap();
            }
            if let Some(e) = &s.ending {
                assert_eq!(e.kind, EndingKind::Ending, "{}: dead end at {:?} (run {run})", f.display(), s.current_scene());
            }
        }
    }
}

#[test]
fn nested_inline_if_glued_verbs_and_return_shorthand() {
    let st = story(
        r#"
title: Small Things
proficiencies: Music
== start
{if knows Music: You hum. | {if wits >= 20: You think. | You wait.}} {They} {have}n't moved.
* Look at the map => map
* Leave -> END

== map
The map is old.
* Fold it up <-
"#,
    );
    let mut s = Session::start(&st, hero(Pronouns::she(), &[]), 1);
    assert_eq!(paragraphs(&s), ["You wait. She hasn't moved."]);
    pick(&mut s, &st, "Look at the map");
    pick(&mut s, &st, "Fold it up");
    assert_eq!(s.current_scene(), Some("start"));
}

#[test]
fn items_take_an_emoji_icon() {
    let st = story(
        "title: Icons\nitem key: 🗝️ Brass Key\nitem map: Old Map\nitem rope: 🪢\n== start\n~ give key\n~ give map\n* (if has key and has map) Go -> END \"Out\"\n",
    );
    assert_eq!(st.items["key"].icon.as_deref(), Some("🗝️"));
    assert_eq!(st.items["key"].name, "Brass Key");
    assert_eq!(st.items["map"].icon, None);
    assert_eq!(st.items["rope"].name, "🪢", "an emoji alone is the name");
    assert_eq!(crate::story::split_icon("👩‍🚀 Astronaut"), (Some("👩‍🚀".to_string()), "Astronaut"));
    assert_eq!(crate::story::split_icon("Café Key"), (None, "Café Key"));
}

#[test]
fn things_list_every_use() {
    let src = "title: T\nskills: Lore\nitem key: 🗝️ Key\n== start\n~ give key\n~ set seen\n* (if has key and seen) Open\n  ~ test wits + Lore\n    success: -> END \"A\"\n    fail: -> END \"B\"\n";
    let st = story(src);
    let things = crate::script::things(&st, src);
    let key = things.iter().find(|t| t.id == "key").unwrap();
    assert_eq!(key.declared, Some(3));
    assert_eq!(key.icon.as_deref(), Some("🗝️"));
    let hows: Vec<_> = key.uses.iter().map(|u| (u.line, u.how)).collect();
    assert_eq!(hows, [(5, "gives"), (7, "checks")]);
    let lore = things.iter().find(|t| t.id == "Lore").unwrap();
    assert_eq!(lore.uses[0].how, "rolls");
    let seen = things.iter().find(|t| t.id == "seen").unwrap();
    assert_eq!(seen.uses.iter().map(|u| u.how).collect::<Vec<_>>(), ["sets", "reads"]);
}

#[test]
fn writers_set_how_many_skills_to_pick() {
    let src = |picks: &str| {
        format!(
            "title: P\nskills: Lore, Stealth, Charm\n{picks}\n== start\n~ test wits + Lore\n  success: -> END \"A\"\n  fail: -> END \"B\"\n"
        )
    };
    assert_eq!(story(&src("")).skill_picks(), 2, "two by default");
    assert_eq!(story(&src("picks: 1")).skill_picks(), 1);
    assert_eq!(story(&src("picks: 3")).skill_picks(), 3);
    assert!(errors(&src("picks: 4")).iter().any(|e| e.contains("lists 3")), "more picks than skills");
    assert!(errors(&src("picks: lots")).iter().any(|e| e.contains("a number from 0")));
    assert!(warnings(&src("picks: 0")).iter().any(|w| w.contains("nobody has a skill")));
}

#[test]
fn a_jump_can_end_a_line_of_text() {
    let s = story(
        "title: J\n== start\n* Whistle\n  Eight reindeer come. -> sky\n* Shrug\n  You stay put. Arrows like a -> b stay prose.\n* Give up\n  It's over. -> END \"Home\"\n== sky\nUp you go. -> END\n",
    );
    let mut game = Session::start(&s, hero(Pronouns::they(), &[]), 1);
    pick(&mut game, &s, "Whistle");
    assert_eq!(paragraphs(&game), vec!["Eight reindeer come.", "Up you go."], "the jump is taken, not printed");
    assert!(game.ending.is_some(), "the next scene's jump at the end of text ends the story");

    let mut stay = Session::start(&s, hero(Pronouns::they(), &[]), 1);
    pick(&mut stay, &s, "Shrug");
    assert_eq!(paragraphs(&stay), vec!["You stay put. Arrows like a -> b stay prose."], "an arrow followed by more words is prose");
    assert_eq!(stay.current_scene(), Some("start"));

    let mut quit = Session::start(&s, hero(Pronouns::they(), &[]), 1);
    pick(&mut quit, &s, "Give up");
    assert_eq!(quit.ending.as_ref().and_then(|e| e.title.as_deref()), Some("Home"));
}

#[test]
fn choice_tags_can_follow_the_condition() {
    let s = story("title: T\n== start\n* (if wits >= 1) [once] Drink some cocoa\n* Leave -> END\n");
    let c = &s.scenes["start"].choices[0];
    assert!(c.once, "[once] after the condition still counts");
    let mut game = Session::start(&s, hero(Pronouns::they(), &[]), 1);
    assert_eq!(game.view(&s).choices[0].text, "Drink some cocoa");
    pick(&mut game, &s, "Drink some cocoa");
    assert!(game.view(&s).choices.iter().all(|c| c.text != "Drink some cocoa"), "and it's gone once taken");
}

#[test]
fn skills_can_carry_a_line_of_description() {
    let src = |extra: &str| {
        format!(
            "title: P\n{extra}\nskills: Lore, Xenolinguistics\n== start\n~ test wits + Lore\n  success: -> END \"A\"\n  fail: -> END \"B\"\n"
        )
    };
    let s = story(&src("skill xenolinguistics: Talking to anything that isn't from Earth.\nskill picks: 1"));
    assert_eq!(s.skill_picks(), 1, "'skill picks:' is still the picks setting");
    assert_eq!(s.meta.skill_notes.get("Xenolinguistics").map(String::as_str), Some("Talking to anything that isn't from Earth."));
    assert_eq!(s.look().skills.len(), 1, "the description travels with the story's look");
    assert!(story(&src("")).meta.skill_notes.is_empty(), "descriptions are optional");
    assert!(errors(&src("skill Juggling: Three balls at once.")).iter().any(|e| e.contains("isn't in this story's skills list")));
    assert!(errors(&src("skill Lore: Old books.\nskill lore: Older books.")).iter().any(|e| e.contains("described twice")));
    assert!(errors(&src("skill Lore:")).iter().any(|e| e.contains("Write skill descriptions as")));
    assert!(errors(&src(&format!("skill Lore: {}", "x".repeat(91)))).iter().any(|e| e.contains("90 characters")));
}

#[test]
fn writers_choose_a_font() {
    let src = |font: &str| format!("title: F\n{font}\n== start\nHi. -> END \"A\"\n");
    assert_eq!(story(&src("")).meta.font, None, "book by default");
    assert_eq!(story(&src("font: Typewriter")).meta.font.as_deref(), Some("typewriter"));
    assert_eq!(story(&src("font: mono")).meta.font.as_deref(), Some("monospace"));
    assert!(errors(&src("font: comic sans")).iter().any(|e| e.contains("book, sans-serif, monospace")));
}

#[test]
fn writers_dress_their_story() {
    let src = |extra: &str| format!("title: F\n{extra}\n== start\n* [show] (if might >= 14) Lift it -> END \"A\"\n* Leave -> END \"B\"\n");
    let st = story(&src(
        "colour: Plum\npage: night\ncover: 🏮\nnote: For Gran.\nstats: might = Hull, wits = Sensors\nbuilds: sage = Engineer\noutcomes: crit = Clean hit",
    ));
    assert_eq!(st.meta.color.as_deref(), Some("plum"));
    assert_eq!(st.meta.page.as_deref(), Some("night"));
    assert_eq!(st.meta.cover.as_deref(), Some("🏮"));
    assert_eq!(st.meta.note, "For Gran.");
    assert_eq!(st.stat_label(crate::character::Stat::Might), "Hull");
    assert_eq!(st.meta.names.builds["sage"], "Engineer");
    assert_eq!(st.meta.names.outcomes["crit"], "Clean hit");
    // Choice hints use the writer's stat names.
    let v = Session::start(&st, hero(Pronouns::they(), &[]), 1).view(&st);
    assert!(v.choices.iter().any(|c| c.hint.as_deref() == Some("Needs Hull 14")), "{:?}", v.choices);
    assert_eq!(v.stats[0].label, "Hull");

    for (bad, says) in [
        ("color: beige", "one of: vermilion"),
        ("page: papyrus", "one of: paper"),
        ("cover: lantern", "an emoji"),
        ("stats: luck = Fate", "isn't one of the stats"),
        ("builds: sage", "as pairs"),
        ("outcomes: crit = A name far too long to fit", "1 to 18"),
        ("stats: wits = A, wits = B", "named twice"),
    ] {
        assert!(errors(&src(bad)).iter().any(|e| e.contains(says)), "{bad}: {:?}", errors(&src(bad)));
    }
}

#[test]
fn test_runs_record_scenes_passed_through() {
    let st = story(
        r#"
title: Corridor
== start
* Walk -> hall
== hall
You pass through.
-> door
== door
* Open it -> END "Out"
"#,
    );
    let r = crate::walk::walk(&st, 3, 1).unwrap();
    assert_eq!(r.runs.len(), 3);
    assert_eq!(r.runs[0].path, ["start", "hall", "door"]);
    assert_eq!(r.reached.get("Out"), Some(&3));
    assert!(r.unvisited.is_empty() && r.missed.is_empty());
}

#[test]
fn unused_items_and_skills_are_warned() {
    let w = warnings(
        r#"
title: Pockets
proficiencies: Lore, Stealth

item coin: Coin
item map: Map
item key: Key
item lamp: Lamp

== start
~ give coin
~ give key
* (if has map) Read the map -> END "Found"
* (if has key) Unlock -> END "Opened"
* Think hard
  ~ test wits + Lore
    success: You remember the way. -> END "Remembered"
    fail: Nothing comes. -> END "Lost"
"#,
    );
    assert!(w.iter().any(|m| m.contains("Players can get 'Coin', but nothing checks")), "{w:?}");
    assert!(w.iter().any(|m| m.contains("checks for 'Map', but nothing gives")), "{w:?}");
    assert!(w.iter().any(|m| m.contains("'Lamp' is never given or used")), "{w:?}");
    assert!(!w.iter().any(|m| m.contains("'Key'")), "{w:?}");
    assert!(w.iter().any(|m| m.contains("skill 'Stealth'")), "{w:?}");
    assert!(!w.iter().any(|m| m.contains("skill 'Lore'")), "{w:?}");
}

#[test]
fn or_hints_name_what_players_can_see() {
    let st = story(
        r#"
title: Hints
item lens: Brass Lens
== start
* [show] (if has lens or knows_code) Read the cipher -> END
* [show] (if knows_code) Recite the code -> END
* Leave -> END
"#,
    );
    let s = Session::start(&st, hero(Pronouns::they(), &[]), 1);
    let hints: Vec<_> = s.view(&st).choices.into_iter().map(|c| c.hint).collect();
    assert_eq!(hints[0].as_deref(), Some("Needs Brass Lens or another way"));
    assert_eq!(hints[1].as_deref(), Some("Locked"));
}
