# Ravel Engine

A story engine for choice-driven text adventures. Writers tell the story in **Ravel Script**, a plain-text format that reads like a manuscript: prose, a list of choices, and a little logic where the story needs to remember something or roll the dice.

Players build a character with six stats and a few skills, and every risky moment is a d20 roll against them. Items, flags, conditions and inline text variations let one story branch into many.

Ravel Engine runs [Crux](https://crux.ws), a site where people write, play and vote on these stories.

```text
title: The Lantern
skills: Stealth, Lore

item lantern: 🏮 Old Lantern
  Dented, but it still lights.

== porch
The night is moonless. A lantern hangs by the door.

* Take the lantern
  ~ give lantern
  It's warm from the last person who held it.
  -> path
* Go without it -> path

== path
{if has lantern: The lantern shows a narrow path through the trees.|You walk into the dark.}

* Find the way home
  ~ test wits + Lore
    success: You know these woods. -> END "Home Safe"
    fail: Every tree looks the same. -> END "Lost Till Morning"
```

## Writing stories

[The Ravel Script guide](docs/ravel-script.md) covers everything: scenes and choices, items and flags, rolls, conditions, endings, and the settings that make a story look and sound like its own world. [The Troll Bridge](examples/troll-bridge.ravel) is a complete story with skills, items, rolls and ten endings.

## The `ravel` command

```bash
cargo install --git https://github.com/ravelers/ravel-engine
```

```bash
ravel check story.ravel          # errors and warnings, with line numbers
ravel play story.ravel sage      # play it in the terminal as a ready-made build
ravel walk story.ravel 500       # play 500 random games: endings reached, dead ends, scenes never visited
```

## Using the engine from Rust

```rust
use ravel::character::{archetypes, Character, Pronouns};
use ravel::engine::Session;
use ravel::script::compile;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/troll-bridge.ravel"));
# /*
let source = std::fs::read_to_string("story.ravel")?;
# */
let compiled = compile(&source);
let story = compiled.story.expect("the script has errors");

let hero = Character {
    name: "Ada".into(),
    pronouns: Pronouns::they(),
    stats: archetypes()[2].stats.clone(),
    proficiencies: vec!["Lore".into()],
};
let mut session = Session::start(&story, hero, rand::random());
let view = session.view(&story); // the page so far and the choices on offer
session.choose(&story, view.turn, view.choices[0].id)?;
# Ok(())
# }
```

`compile` returns the story along with diagnostics (errors stop it from compiling, warnings point at things like unreachable scenes or items nobody uses). A `Session` serialises to JSON, so a game can be saved between turns.

## Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.
